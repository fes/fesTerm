mod automation;
mod confirmations;
#[cfg(feature = "local-host-settings")]
#[path = "desktop_remote_access.rs"]
pub(crate) mod desktop_remote_access;
#[cfg(test)]
pub(crate) mod experimental_gallery;
#[cfg(test)]
pub(crate) mod gallery;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "host_browser.rs"]
mod host_browser;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "host_files.rs"]
pub(crate) mod host_files;
#[cfg(test)]
mod inline_graphics_tests;
#[path = "sftp_recovery.rs"]
pub(crate) mod sftp_recovery;
#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) use host_browser::{Reauthentication, ReauthenticationOrigin, RequestFailure};
mod panes;
#[cfg(test)]
pub(crate) mod panes_tests;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "profile_hosting.rs"]
pub(crate) mod profile_hosting;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "running_tunnels.rs"]
mod running_tunnels;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "tunnel_account.rs"]
mod tunnel_account;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "tunnel_browser.rs"]
pub(crate) mod tunnel_browser;
#[cfg(feature = "experimental-dev-tunnels")]
#[path = "tunnel_workflow.rs"]
mod tunnel_workflow;

use festerm_ui_egui::controls::{action_button, action_button_sized, ActionButtonRole};

#[cfg(test)]
use std::cell::Cell;
use std::{
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

use crate::documents::SharedDocuments;
use eframe::egui;
use festerm_config::{
    Configuration, EmojiPresentationPreference, InterfaceSettings, PersistenceProviderKind,
    Profile, SerialDataBits, SerialFlowControl, SerialParity, SerialStopBits,
    SshPortForwardDirection as ConfigPortForwardDirection, TerminalFontPreference,
    UpdateCheckRecord,
};
use festerm_pty::LocalProfile;
#[cfg(test)]
use festerm_secret_store::MemorySecretStore;
use festerm_secret_store::{native_store, SecretStore, SecretStoreError};
use festerm_session::{
    HostKeyPrompt, SshPortForwardDirection, SshPortForwardRuntime, SshPortForwardSource,
    SshPortForwardState,
};
use festerm_ui_egui::chrome::{self, ChipId, ChipStatus, ChipViewModel, ChromeAction};
use festerm_ui_egui::overlay::{self, OverlayAction};
use festerm_ui_egui::palette::{self, PaletteItem, PaletteState};
use festerm_ui_egui::theme;
use festerm_ui_egui::{
    TerminalFontFamily, TerminalFontGeneration, TerminalFontSet, TerminalHistoryAction,
    TerminalImageExportAction, TerminalImageExportRequest,
};

use crate::configuration_startup::{
    ConfigurationReloader, ConfigurationStartupStatus, SecretCleanupNotice, StartupConfiguration,
};
use crate::inspector::{InspectorAction, InspectorContent, TransportFacts};
use crate::markdown_viewer::take_viewer_commands;
use crate::native_smoke::NativeWindowSmoke;
use crate::overlay_state::{
    LivePortForwardManager, OverlayState, PendingFileDropConfirmation, PendingPasswordStore,
    PendingPasteConfirmation, PendingSecret, PendingSettingsResetConfirmation,
    SessionNameNoticeKind, StoredCredentialLaunch,
};
use crate::screens;
use crate::sftp_file_manager::{
    self, local_home_directory, MarkdownFilePicker, MarkdownPickerOutcome,
};
use crate::tabs::{
    AppCommand, AppState, ApplicationSession, ExternalLinkTarget, HostKeyTrustDecision,
    InspectorTransport, TabContent, TabId,
};
use crate::updates::{UpdateController, UpdateStatus};

const APPLICATION_TITLE: &str = "fesTerm";
const AI_AUTHORSHIP_SUMMARY: &str = "Entirely AI-written with human guidance.";
const AI_AUTHORSHIP_DETAIL: &str =
    "GitHub Copilot produced the code, tests, documentation, and first-party assets; \
     the project owner directs and accepts the work.";
const LARGE_PASTE_CHARACTER_THRESHOLD: usize = 4_096;
const LARGE_PASTE_LINE_THRESHOLD: usize = 100;
const PASTE_PREVIEW_CHARACTER_LIMIT: usize = 800;
const PASTE_PREVIEW_LINE_LIMIT: usize = 8;

/// How still a window has to be before a move or resize is written to the
/// workspace, so one drag produces one write rather than one per frame.
const GEOMETRY_SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

fn save_terminal_image_file(
    image: &egui::ColorImage,
    path: &std::path::Path,
    destination: &crate::document_store::ConfirmedDestination,
) -> Result<std::path::PathBuf, String> {
    let png = festerm_ui_egui::encode_color_image_png(image)?;
    crate::document_store::save(
        path,
        &png,
        crate::document_store::SaveExpectation::Destination(destination),
    )
    .map(|_| path.to_path_buf())
    .map_err(|error| {
        format!(
            "Could not save terminal image. {} {}",
            error.headline(),
            error.detail()
        )
    })
}

#[derive(Clone, Copy)]
enum ApplicationShortcut {
    CommandPalette,
    NewSession,
    /// Opens one additional fesTerm window (ADR 0032). Window-scoped only in
    /// that the request originates from the focused window; the new window is
    /// created by the composition root.
    NewWindow,
    StartLocalShell,
    CloseActiveSurface,
    NextSession,
    PreviousSession,
    /// The macOS-only `Cmd+,` "Preferences" convention. Also bound as a
    /// native `fesTerm` app-menu accelerator
    /// (`festerm-macos-window`'s `install`), so this egui-level chord is a
    /// redundant safety net there; it has no non-mac equivalent (comma
    /// carries no such convention on Windows/Linux).
    Settings,
    /// A cross-platform, discoverable Settings shortcut that doesn't rely on
    /// finding the macOS-only app menu or knowing the `Cmd+,` convention -
    /// this is the one presented in Settings' own Keyboard card.
    SettingsHotkey,
    ZoomOut,
    ZoomReset,
    ClearTerminal,
    ResetTerminal,
    ToggleFocusMode,
    PortForwardManager,
    MarkdownFind,
    MarkdownReload,
    MarkdownPreviewSource,
    MarkdownOutline,
    /// Opens the "Open File…" picker (`Ctrl+O`/`Cmd+O`), the
    /// near-universal "open a document" chord. Markdown opens in editor
    /// Preview; other bounded text opens in Edit.
    ///
    /// On Windows/Linux this deliberately yields to a focused terminal
    /// session, because there the chord *is* `^O` (0x0F): nano binds it to
    /// "Write Out", so claiming it would silently swallow a save and cost the
    /// user their edits, and readline binds it to `operate-and-get-next`.
    /// That matches the rule the rest of this table follows - a plain
    /// `Ctrl+<letter>` belongs to the program inside the terminal. From a
    /// terminal the picker is still one click away under "More actions".
    /// macOS is unaffected: `Cmd+O` never reaches the terminal (see
    /// `festerm_ui_egui::input::control_key`, which ignores `mac_cmd`), so
    /// there the chord stays available on every surface.
    OpenMarkdownFile,
    /// Terminal-content search (`docs/gui-design.md` "Terminal-content
    /// search"). `Ctrl+Shift+F` on Windows/Linux; macOS uses plain `Cmd+F`
    /// since `Cmd+Shift+F` is already `ToggleFocusMode` there.
    Find,
}
#[derive(Clone, Copy)]
enum ZoomCommand {
    In,
    Out,
    Reset,
}

impl ApplicationShortcut {
    fn action(self) -> festerm_config::KeyboardAction {
        use festerm_config::KeyboardAction as A;
        match self {
            Self::CommandPalette => A::CommandPalette,
            Self::NewSession => A::NewSession,
            Self::NewWindow => A::NewWindow,
            Self::StartLocalShell => A::StartLocalShell,
            Self::CloseActiveSurface => A::CloseActiveSurface,
            Self::NextSession => A::NextSession,
            Self::PreviousSession => A::PreviousSession,
            Self::Settings => A::Settings,
            Self::SettingsHotkey => A::SettingsHotkey,
            Self::ZoomOut => A::ZoomOut,
            Self::ZoomReset => A::ZoomReset,
            Self::ClearTerminal => A::ClearTerminal,
            Self::ResetTerminal => A::ResetTerminal,
            Self::ToggleFocusMode => A::ToggleFocusMode,
            Self::PortForwardManager => A::PortForwardManager,
            Self::MarkdownFind => A::MarkdownFind,
            Self::MarkdownReload => A::MarkdownReload,
            Self::MarkdownPreviewSource => A::MarkdownPreviewSource,
            Self::MarkdownOutline => A::MarkdownOutline,
            Self::OpenMarkdownFile => A::OpenMarkdownFile,
            Self::Find => A::Find,
        }
    }
    #[cfg(test)]
    fn chord(self) -> Option<(egui::Modifiers, egui::Key)> {
        match self {
            Self::CommandPalette => Some((
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::P,
            )),
            Self::NewSession => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
                },
                egui::Key::T,
            )),
            Self::NewWindow if cfg!(target_os = "macos") => Some((
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::N,
            )),
            Self::NewWindow => None,
            Self::StartLocalShell => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                egui::Key::N,
            )),
            Self::CloseActiveSurface => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
                },
                egui::Key::W,
            )),
            // Ctrl+Tab remains fesTerm session navigation on every platform;
            // Cmd+Tab belongs to the macOS application switcher.
            Self::NextSession => Some((egui::Modifiers::CTRL, egui::Key::Tab)),
            Self::PreviousSession => Some((
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                egui::Key::Tab,
            )),
            Self::Settings if cfg!(target_os = "macos") => {
                Some((egui::Modifiers::COMMAND, egui::Key::Comma))
            }
            Self::Settings => None,
            Self::SettingsHotkey => Some((
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::S,
            )),
            Self::ZoomOut => Some((egui::Modifiers::COMMAND, egui::Key::Minus)),
            Self::ZoomReset => Some((egui::Modifiers::COMMAND, egui::Key::Num0)),
            Self::ClearTerminal => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                egui::Key::K,
            )),
            Self::ResetTerminal => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND | egui::Modifiers::ALT
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                egui::Key::R,
            )),
            Self::ToggleFocusMode => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                if cfg!(target_os = "macos") {
                    egui::Key::F
                } else {
                    egui::Key::F11
                },
            )),
            Self::PortForwardManager => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                egui::Key::M,
            )),
            Self::MarkdownFind => Some((egui::Modifiers::COMMAND, egui::Key::F)),
            Self::MarkdownReload => Some((egui::Modifiers::COMMAND, egui::Key::R)),
            Self::MarkdownPreviewSource => Some((
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::V,
            )),
            Self::MarkdownOutline => Some((
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::O,
            )),
            Self::OpenMarkdownFile => Some((egui::Modifiers::COMMAND, egui::Key::O)),
            Self::Find => Some((
                if cfg!(target_os = "macos") {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
                },
                egui::Key::F,
            )),
        }
    }

    #[cfg(test)]
    const fn label(self) -> Option<&'static str> {
        match self {
            Self::CommandPalette if cfg!(target_os = "macos") => Some("\u{2318}+Shift+P"),
            Self::CommandPalette => Some("Ctrl+Shift+P"),
            Self::NewSession if cfg!(target_os = "macos") => Some("\u{2318}+T"),
            Self::NewSession => Some("Ctrl+Shift+T"),
            Self::NewWindow if cfg!(target_os = "macos") => Some("\u{2318}+Shift+N"),
            Self::NewWindow => None,
            Self::StartLocalShell if cfg!(target_os = "macos") => Some("\u{2318}+N"),
            Self::StartLocalShell => Some("Ctrl+Shift+N"),
            Self::CloseActiveSurface if cfg!(target_os = "macos") => Some("\u{2318}+W"),
            Self::CloseActiveSurface => Some("Ctrl+Shift+W"),
            Self::NextSession => Some("Ctrl+Tab"),
            Self::PreviousSession => Some("Ctrl+Shift+Tab"),
            Self::Settings if cfg!(target_os = "macos") => Some("\u{2318}+,"),
            Self::Settings => None,
            Self::SettingsHotkey if cfg!(target_os = "macos") => Some("\u{2318}+Shift+S"),
            Self::SettingsHotkey => Some("Ctrl+Shift+S"),
            Self::ZoomOut if cfg!(target_os = "macos") => Some("\u{2318}+-"),
            Self::ZoomOut => Some("Ctrl+-"),
            Self::ZoomReset if cfg!(target_os = "macos") => Some("\u{2318}+0"),
            Self::ZoomReset => Some("Ctrl+0"),
            Self::ClearTerminal if cfg!(target_os = "macos") => Some("\u{2318}+K"),
            Self::ClearTerminal => Some("Ctrl+Shift+K"),
            Self::ResetTerminal if cfg!(target_os = "macos") => Some("Option+\u{2318}+R"),
            Self::ResetTerminal => Some("Ctrl+Shift+R"),
            Self::ToggleFocusMode if cfg!(target_os = "macos") => Some("\u{2318}+Shift+F"),
            Self::ToggleFocusMode => Some("Ctrl+Shift+F11"),
            Self::PortForwardManager if cfg!(target_os = "macos") => Some("\u{2318}+Shift+M"),
            Self::PortForwardManager => Some("Ctrl+Shift+M"),
            Self::MarkdownFind if cfg!(target_os = "macos") => Some("\u{2318}+F"),
            Self::MarkdownFind => Some("Ctrl+F"),
            Self::MarkdownReload if cfg!(target_os = "macos") => Some("\u{2318}+R"),
            Self::MarkdownReload => Some("Ctrl+R"),
            Self::MarkdownPreviewSource if cfg!(target_os = "macos") => Some("\u{2318}+Shift+V"),
            Self::MarkdownPreviewSource => Some("Ctrl+Shift+V"),
            Self::MarkdownOutline if cfg!(target_os = "macos") => Some("\u{2318}+Shift+O"),
            Self::MarkdownOutline => Some("Ctrl+Shift+O"),
            Self::OpenMarkdownFile if cfg!(target_os = "macos") => Some("\u{2318}+O"),
            Self::OpenMarkdownFile => Some("Ctrl+O"),
            Self::Find if cfg!(target_os = "macos") => Some("\u{2318}+F"),
            Self::Find => Some("Ctrl+Shift+F"),
        }
    }

    fn consume(self, context: &egui::Context, scope: crate::keyboard::ShortcutContext) -> bool {
        let bindings = context.data(|data| {
            data.get_temp::<festerm_config::KeyboardBindings>(egui::Id::new(
                "effective-keyboard-bindings",
            ))
            .unwrap_or_default()
        });
        scope.consume(context, &bindings, self.action())
    }
}

/// The first several presentation chips, in tab-bar order, get a quick-switch
/// keystroke (`Cmd+1`..`Cmd+9` on macOS, `Ctrl+1`..`Ctrl+9` elsewhere) that
/// jumps directly to the chip's focused view, mirroring the browser/terminal
/// convention of numbering only the first nine positions.
const MAX_QUICK_SWITCH_TABS: usize = 9;

/// Pre-formatted display text for the Nth (0-based) quick-switch slot (e.g.
/// `"\u{2318} 1"`), or `None` past `MAX_QUICK_SWITCH_TABS`.
#[cfg(test)]
fn quick_switch_label(index: usize) -> Option<String> {
    crate::keyboard::QUICK_ACTIONS
        .get(index)
        .and_then(|action| crate::keyboard::label(&Default::default(), *action))
}

const fn terminal_font_family(preference: TerminalFontPreference) -> TerminalFontFamily {
    match preference {
        TerminalFontPreference::JetBrainsMono => TerminalFontFamily::JetBrainsMono,
        TerminalFontPreference::IosevkaTerm => TerminalFontFamily::IosevkaTerm,
        TerminalFontPreference::JuliaMono => TerminalFontFamily::JuliaMono,
        TerminalFontPreference::MapleMono => TerminalFontFamily::MapleMono,
    }
}

#[derive(Clone, Copy)]
struct ClipboardPasteOrigin {
    token: u64,
    tab: TabId,
    generation: u64,
    ownership_epoch: u64,
}

#[derive(Default)]
struct NativeMenuShortcutCache {
    bindings: Option<festerm_config::KeyboardBindings>,
    overlays_block_terminal_input: bool,
    palette_open: bool,
    terminal_command_scope: bool,
    shortcuts: Vec<festerm_macos_window::NativeShortcut>,
}

impl NativeMenuShortcutCache {
    fn needs_rebuild(
        &self,
        bindings: &festerm_config::KeyboardBindings,
        overlays_block_terminal_input: bool,
        palette_open: bool,
        terminal_command_scope: bool,
    ) -> bool {
        self.bindings.as_ref() != Some(bindings)
            || self.overlays_block_terminal_input != overlays_block_terminal_input
            || self.palette_open != palette_open
            || self.terminal_command_scope != terminal_command_scope
    }

    fn store(
        &mut self,
        bindings: &festerm_config::KeyboardBindings,
        overlays_block_terminal_input: bool,
        palette_open: bool,
        terminal_command_scope: bool,
        shortcuts: Vec<festerm_macos_window::NativeShortcut>,
    ) {
        self.bindings = Some(bindings.clone());
        self.overlays_block_terminal_input = overlays_block_terminal_input;
        self.palette_open = palette_open;
        self.terminal_command_scope = terminal_command_scope;
        self.shortcuts = shortcuts;
    }
}

/// Composition root.
///
/// `AppState` owns the always-nonempty tab collection and session/command
/// policy (`docs/application-command-model.md`); this struct wires it to the
/// `eframe` event loop, the top-of-window chrome
/// (`crates/festerm-ui-egui/src/chrome.rs`), and the native-window smoke
/// driver.
pub struct FesTermApp {
    state: AppState,
    safe_mode: bool,
    open_automation_settings: bool,
    last_session_pump: Option<TabId>,
    recording_view: crate::application::recording::WindowView,
    recording_request: Option<crate::application::recording::Request>,
    recording_preference_unsaved: bool,
    pane_rects: Vec<(TabId, egui::Rect)>,
    pane_layout_menu: Option<TabId>,
    pane_controls: panes::PaneControls,
    pane_details_open: bool,
    pane_close: Option<(
        crate::tabs::PaneClosePlan,
        Vec<festerm_document::DocumentId>,
    )>,
    automation_window: crate::application::WindowId,
    automation_settings: crate::automation::SettingsSnapshot,
    automation_commands: Vec<crate::automation::NativeCommand>,
    automation_command_overflow: bool,
    image_budget: crate::markdown_images::ImageMemoryBudget,
    local_persistence_provider: PersistenceProviderKind,
    /// The deterministic local tab created only for native-window smoke. The
    /// ordinary no-workspace product path starts at Launcher instead.
    primary_tab: Option<TabId>,
    window_title: String,
    native_smoke: Option<NativeWindowSmoke>,
    palette: PaletteState,
    configuration_status: ConfigurationStartupStatus,
    configuration_reloader: ConfigurationReloader,
    /// Composition-owned native-store factory result. Failure is retained as a
    /// content-free status so local sessions and the rest of the app stay
    /// available.
    secret_store: Result<Arc<dyn SecretStore>, SecretStoreError>,
    secure_storage_feedback: Option<&'static str>,
    host_recipe_outcome: Option<festerm_config::host_recipes::MetadataOutcome>,
    #[cfg(feature = "experimental-dev-tunnels")]
    native_tunnel: Option<tunnel_workflow::Workflow>,
    #[cfg(feature = "experimental-dev-tunnels")]
    tunnel_browser: Option<tunnel_browser::Browser>,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_browser: Option<host_browser::Browser>,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_discovery: Vec<host_browser::Discovery>,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_discovery_queue: std::collections::VecDeque<host_browser::QueuedDiscovery>,
    #[cfg(feature = "experimental-dev-tunnels")]
    running_tunnels: running_tunnels::RunningTunnels,
    #[cfg(feature = "experimental-dev-tunnels")]
    local_hosting: profile_hosting::Controller,
    #[cfg(feature = "local-host-settings")]
    local_remote_access: desktop_remote_access::Controller,
    /// Widget that owned focus immediately before Inspector opened, when it
    /// remains a meaningful restoration target.
    inspector_restore_focus: Option<egui::Id>,
    rename_restore_focus: Option<egui::Id>,
    rename_restore_tab: Option<TabId>,
    clipboard_paste: Option<ClipboardPasteOrigin>,
    /// Confirmation prompts, in-flight secure-storage lookup, and transient
    /// status banner (see `overlay_state`); grouped into one type so the
    /// several call sites that need "is anything blocking terminal input"
    /// have one shared answer.
    overlays: OverlayState,
    pending_terminal_image_save: Option<festerm_core::kitty::KittyImage>,
    terminal_image_copy_result: Option<mpsc::Receiver<Result<egui::ColorImage, String>>>,
    terminal_image_save_result: Option<mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    native_menu: festerm_macos_window::NativeMenu,
    native_menu_shortcut_cache: NativeMenuShortcutCache,
    /// Resume-from-sleep notifier (see `install_wake_monitor`). `None` until
    /// installed by the real composition root; headless tests never call
    /// `install_wake_monitor`, so they simply never receive wake signals.
    wake_monitor: Option<PlatformWakeMonitor>,
    /// Set from the wake-monitor's OS-thread callback, and drained on the
    /// main thread once per frame (`logic`). A plain flag, not a channel:
    /// coalescing repeated wake signals into a single liveness pass is
    /// correct and avoids unbounded queuing while the app is backgrounded.
    wake_requested: Arc<AtomicBool>,
    focus_mode: bool,
    terminal_fonts_installed: bool,
    /// Whether this window had focus last frame, so regaining it can be told
    /// from merely having it.
    window_was_focused: bool,
    effective_terminal_font: TerminalFontFamily,
    terminal_font_generation: TerminalFontGeneration,
    font_downloads: crate::font_downloads::FontDownloads,
    about_icon: Option<egui::TextureHandle>,
    updates: UpdateController,
    /// A verified updater install has handed replacement and relaunch off to
    /// cargo-packager. Request the normal application close exactly once so
    /// the updater can replace the running bundle.
    update_exit_requested: bool,
    /// The user has consented to ending every live session after a verified
    /// update is installed. Kept separate from `quit_confirmed` so an install
    /// failure cannot disable ordinary quit protection.
    update_restart_authorized: bool,
    /// A post-install restart preflight is driven automatically only once;
    /// later progress comes from its explicit confirmation chain.
    update_restart_declined: bool,
    /// Set once the aggregate quit confirmation has been deliberately
    /// confirmed, so the follow-up OS close request that actually tears
    /// down the window is let through instead of being intercepted again
    /// (`docs/gui-action-graph.md` `QUIT-03`).
    quit_confirmed: bool,
    safe_restart_requested: bool,
    normal_restart_requested: bool,
    powershell_shutdown_started: Option<Instant>,
    #[cfg(feature = "javascript-program-dev")]
    javascript_shutdown_settled: bool,
    /// Which window this is (ADR 0032). The primary window owns the native
    /// menu bar, the wake monitor, native window chrome, workspace
    /// persistence, and the application quit path; a secondary window owns
    /// only its own tabs.
    role: WindowRole,
    /// Application-wide session counts supplied by the multi-window
    /// composition root. Primary-window quit and updater flows use these
    /// rather than silently ignoring sessions in secondary windows.
    application_live_session_counts: Option<crate::tabs::LiveSessionCounts>,
    /// A configuration document this window has just committed to disk, held
    /// for the composition root to broadcast to sibling windows (ADR 0032).
    /// Set only after a successful save, so a sibling can never adopt a
    /// document that is not on disk.
    pending_configuration_broadcast: Option<Configuration>,
    /// A secondary window's close request that survived confirmation. The
    /// composition root drains this and drops the window; the primary
    /// window's close is the ordinary application quit instead.
    window_close_accepted: bool,
    /// This window's tab list changed and the workspace needs saving. The
    /// save itself spans every window, so the composition root performs it
    /// (ADR 0033).
    workspace_save_requested: bool,
    /// When a geometry change that has not been saved yet becomes due,
    /// debouncing the stream of sizes a live drag-resize produces into one
    /// workspace write.
    pending_geometry_save: Option<std::time::Instant>,
    /// Where the platform last reported this window, saved with the
    /// workspace so restore can reopen it in place (ADR 0033).
    window_geometry: Option<festerm_config::WorkspaceWindowGeometry>,
    /// Additional windows a restored workspace asks for, drained once by the
    /// composition root at startup because only it can create windows.
    pending_restored_windows: Vec<festerm_config::WorkspaceWindow>,
    #[cfg(test)]
    palette_build_count: Cell<usize>,
    #[cfg(test)]
    native_menu_shortcut_build_count: Cell<usize>,
}

impl FesTermApp {
    pub(crate) fn set_safe_mode(&mut self, safe_mode: bool) {
        self.safe_mode = safe_mode;
    }

    pub(crate) const fn safe_mode(&self) -> bool {
        self.safe_mode
    }

    pub(crate) fn take_safe_restart_request(&mut self) -> bool {
        std::mem::take(&mut self.safe_restart_requested)
    }

    pub(crate) fn take_normal_restart_request(&mut self) -> bool {
        std::mem::take(&mut self.normal_restart_requested)
    }
}

#[cfg(feature = "experimental-dev-tunnels")]
impl FesTermApp {
    pub(crate) fn install_experimental_tunnel(
        &mut self,
        launch: crate::tunnel_activation::Launch,
        context: &egui::Context,
    ) {
        self.state
            .dispatch(AppCommand::ConnectDevTunnel(launch), context);
    }
}

/// Distinguishes the one window that owns application-scoped host
/// integration from the additional windows that do not (ADR 0032).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WindowRole {
    Primary,
    Secondary,
}

#[cfg(target_os = "macos")]
type PlatformWakeMonitor = festerm_macos_window::WakeMonitor;
#[cfg(target_os = "windows")]
type PlatformWakeMonitor = festerm_windows_power::WakeMonitor;
#[cfg(target_os = "linux")]
type PlatformWakeMonitor = festerm_linux_power::WakeMonitor;

/// Platforms with no wake-notification hook yet still work correctly: they
/// simply rely on ordinary transport-error detection and probe cadence, per
/// ADR 0018 ("wake/network events optimize detection, they do not gate
/// correctness").
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
struct PlatformWakeMonitor;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
impl PlatformWakeMonitor {
    fn install(_wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self
    }
}

fn native_secret_store() -> Result<Arc<dyn SecretStore>, SecretStoreError> {
    native_store().map(Arc::<dyn SecretStore>::from)
}

/// The default durable-session provider offered to a newly created Local
/// profile, detected once per frame from what's actually installed on the
/// local `PATH`.
///
/// This is the composition-root call site for
/// [`PersistenceProviderKind::default_for_local_session`]: production code
/// performs the real `PATH` scan here so `screens::show_profiles` and its
/// drafts stay pure/parameterized and deterministically testable.
fn detect_default_local_persistence_provider() -> PersistenceProviderKind {
    PersistenceProviderKind::default_for_local_session(
        festerm_pty::is_executable_on_path("tmux"),
        festerm_pty::is_executable_on_path("screen"),
    )
}

fn load_application_icon(context: &egui::Context) -> egui::TextureHandle {
    let icon = crate::application_icon_data();
    context.load_texture(
        "fesTerm application icon",
        egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        ),
        egui::TextureOptions::LINEAR,
    )
}

fn secret_store_message(error: SecretStoreError) -> &'static str {
    match error {
        SecretStoreError::LockedOrUnavailable | SecretStoreError::Unsupported => {
            "Native secure storage is unavailable or locked. Unlock or enable it to use saved credentials."
        }
        SecretStoreError::BackendFailure | SecretStoreError::TooLarge => {
            "Native secure storage failed. Saved credentials are unavailable; try again after checking the platform service."
        }
        SecretStoreError::Missing | SecretStoreError::InvalidReference => {
            "Native secure storage could not use the requested saved credential."
        }
    }
}

/// Where a file picked in the Open File sheet should land.
///
/// Markdown starts in the editor's Preview mode. Other text starts in Edit.
fn picked_file_command(path: std::path::PathBuf, replacing: Option<TabId>) -> AppCommand {
    if is_markdown_path(&path) {
        AppCommand::OpenLocalMarkdownFile { path, replacing }
    } else {
        AppCommand::OpenTextEditor { path }
    }
}

/// Whether a picked path is Markdown, and so starts in editor Preview.
fn is_markdown_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(extension.to_ascii_lowercase().as_str(), "md" | "markdown")
        })
}

fn normalize_paste_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn paste_line_count(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count() + 1
}

fn confirmation_width(viewport_width: f32, preferred: f32) -> f32 {
    (viewport_width - 32.0).clamp(240.0, preferred)
}

const fn serial_data_bits_label(value: SerialDataBits) -> &'static str {
    match value {
        SerialDataBits::Five => "5",
        SerialDataBits::Six => "6",
        SerialDataBits::Seven => "7",
        SerialDataBits::Eight => "8",
    }
}

const fn serial_parity_label(value: SerialParity) -> &'static str {
    match value {
        SerialParity::None => "None",
        SerialParity::Odd => "Odd",
        SerialParity::Even => "Even",
    }
}

const fn serial_stop_bits_label(value: SerialStopBits) -> &'static str {
    match value {
        SerialStopBits::One => "1",
        SerialStopBits::Two => "2",
    }
}

const fn serial_flow_control_label(value: SerialFlowControl) -> &'static str {
    match value {
        SerialFlowControl::None => "None",
        SerialFlowControl::Software => "Software (XON/XOFF)",
        SerialFlowControl::Hardware => "Hardware (RTS/CTS)",
    }
}

fn bounded_paste_preview(text: &str) -> (String, usize, usize) {
    let mut preview = String::new();
    let mut shown_characters = 0;
    let mut shown_lines = 1;
    for character in text.chars() {
        if shown_characters == PASTE_PREVIEW_CHARACTER_LIMIT {
            break;
        }
        if character == '\n' && shown_lines == PASTE_PREVIEW_LINE_LIMIT {
            break;
        }
        match character {
            '\n' => {
                preview.push('\n');
                shown_lines += 1;
            }
            '\t' => preview.push('\t'),
            control if control.is_control() => {
                preview.push_str(&format!("\\u{{{:04x}}}", control as u32));
            }
            visible => preview.push(visible),
        }
        shown_characters += 1;
    }
    (preview, shown_lines, shown_characters)
}

impl FesTermApp {
    /// Builds the application around explicitly supplied, already-validated
    /// profile and optional workspace metadata.
    pub fn with_configuration(context: &egui::Context, configuration: Configuration) -> Self {
        Self::with_configuration_status(context, configuration, ConfigurationStartupStatus::Missing)
    }

    pub(crate) fn with_startup_configuration(
        context: &egui::Context,
        startup_configuration: StartupConfiguration,
        safe_mode: bool,
    ) -> Self {
        let (configuration, status, configuration_reloader) = startup_configuration.into_parts();
        let mut app = Self::with_configuration(context, configuration);
        app.configuration_status = status;
        app.configuration_reloader = configuration_reloader;
        app.safe_mode = safe_mode;
        app
    }

    /// Builds one additional window (ADR 0032), sharing the application's
    /// secret-store handle and configuration source with the window it was
    /// opened from and starting on the Launcher with the current
    /// configuration.
    ///
    /// A new window deliberately does not clone the originating window's
    /// tabs: a live PTY, SSH transport, or SFTP client has exactly one owner,
    /// so a session cannot be duplicated into a second window.
    pub(crate) fn secondary_window(
        context: &egui::Context,
        configuration: Configuration,
        configuration_status: ConfigurationStartupStatus,
        configuration_reloader: ConfigurationReloader,
        secret_store: Result<Arc<dyn SecretStore>, SecretStoreError>,
        documents: SharedDocuments,
    ) -> Self {
        let configuration = if configuration.interface_settings().restore_workspace() {
            configuration
        } else {
            configuration.without_workspace()
        };
        let mut window = Self::with_configuration_status_and_secret_store_and_native_smoke(
            context,
            // Choose the Launcher without restoring the primary window's
            // tabs. Retain the document after applying the restore preference.
            configuration.without_workspace(),
            configuration_status,
            secret_store,
            None,
        );
        window.state.replace_configuration(configuration);
        window.configuration_reloader = configuration_reloader;
        if let Some(message) = window.configuration_reloader.save_gate_warning() {
            window.report_configuration_notice(message);
        }
        // The registry is application-scoped: a second window joins the one
        // that already exists rather than starting its own.
        window.state.adopt_documents(documents);
        window.safe_mode = false;
        window.role = WindowRole::Secondary;
        // The native menu bar, the wake monitor, and native-window smoke stay
        // with the primary window; a secondary window shares the process and
        // therefore already benefits from the primary window's liveness pass.
        window.native_smoke = None;
        window.primary_tab = None;
        window
    }

    /// Fills a freshly created window with the tabs a saved workspace
    /// recorded for it (ADR 0033), in place of the Launcher it started on.
    pub(crate) fn restore_window_tabs(
        &mut self,
        context: &egui::Context,
        window: &festerm_config::WorkspaceWindow,
    ) {
        self.state = AppState::with_restored_window(
            context,
            self.state.configuration().clone(),
            window.tabs(),
            window.focused_tab_id(),
        );
        self.state.restore_pane_groups(window.pane_groups());
        self.window_geometry = window.geometry().copied();
    }

    /// Fills a freshly created window with the tab dragged out to create it.
    pub(crate) fn adopt_detached_tab(&mut self, tab: crate::tabs::Tab) {
        self.state.adopt_detached_tab(tab);
    }

    /// Additional windows a restored workspace asked for, drained once.
    pub(crate) fn take_restored_windows(&mut self) -> Vec<festerm_config::WorkspaceWindow> {
        std::mem::take(&mut self.pending_restored_windows)
    }

    fn with_configuration_status(
        context: &egui::Context,
        configuration: Configuration,
        configuration_status: ConfigurationStartupStatus,
    ) -> Self {
        // Pruning is opportunistic housekeeping over a user-writable
        // directory, so it must never delay the first frame.
        std::thread::spawn(|| {
            if let Err(error) = festerm_sessiond::cleanup_superseded_package_helpers() {
                tracing::warn!(%error, "could not clean up superseded session daemon helpers");
            }
        });
        Self::with_configuration_status_and_secret_store(
            context,
            configuration,
            configuration_status,
            native_secret_store(),
        )
    }

    fn with_configuration_status_and_secret_store(
        context: &egui::Context,
        configuration: Configuration,
        configuration_status: ConfigurationStartupStatus,
        secret_store: Result<Arc<dyn SecretStore>, SecretStoreError>,
    ) -> Self {
        Self::with_configuration_status_and_secret_store_and_native_smoke(
            context,
            configuration,
            configuration_status,
            secret_store,
            NativeWindowSmoke::from_environment(),
        )
    }

    fn with_configuration_status_and_secret_store_and_native_smoke(
        context: &egui::Context,
        configuration: Configuration,
        configuration_status: ConfigurationStartupStatus,
        secret_store: Result<Arc<dyn SecretStore>, SecretStoreError>,
        native_smoke: Option<NativeWindowSmoke>,
    ) -> Self {
        // Workspace restoration follows the current user preference. When it
        // is off, any saved tab list is ignored - and dropped from the
        // in-memory configuration outright, so it cannot resurface later
        // through an unrelated settings save.
        let configuration = if configuration.interface_settings().restore_workspace() {
            configuration
        } else {
            configuration.without_workspace()
        };
        // fesTerm only ships a single dark theme. Pin egui's active theme
        // explicitly rather than trusting `ThemePreference::System`: on
        // Windows the OS frequently reports a light system theme, which
        // would otherwise make `set_visuals` below write into the *inactive*
        // dark style slot while egui keeps rendering with the untouched
        // (light-on-light-background text) default light style.
        context.set_theme(egui::ThemePreference::Dark);
        // One semantic blue-graphite default for application surfaces and
        // widgets. Terminal ANSI and explicit RGB colors remain independent.
        context.set_visuals(theme::default_visuals());
        crate::markdown_viewer::install_clipboard(context);
        let desired_terminal_font =
            terminal_font_family(configuration.interface_settings().terminal_font());
        festerm_ui_egui::reconcile_terminal_font_preference(context, desired_terminal_font);
        let (effective_terminal_font, terminal_font_generation) =
            festerm_ui_egui::terminal_font_installation(context)
                .expect("font preference reconciliation installs a family");
        // fesTerm owns the standard zoom chords as per-session terminal
        // commands. Letting egui also process them at end-of-frame would scale
        // application chrome and violate the documented zoom boundary.
        context.options_mut(|options| options.zoom_with_keyboard = false);
        let image_budget = crate::markdown_images::ImageMemoryBudget::for_context(
            context,
            configuration.interface_settings().image_memory_budget(),
        );
        let about_icon = load_application_icon(context);
        let smoke_profile = native_smoke.as_ref().map(|smoke| {
            LocalProfile::new(smoke.test_child_path()).with_arguments(smoke.test_child_arguments())
        });
        let mut pending_restored_windows = Vec::new();
        let mut restored_geometry = None;
        // Read before `configuration` moves into the state: restarting
        // fesTerm must not restart the poll interval.
        let mut updates = UpdateController::from_build();
        updates.restore_schedule(
            configuration.interface_settings().automatic_update_checks(),
            configuration
                .update_check()
                .map(UpdateCheckRecord::last_checked_unix_seconds),
            configuration
                .update_check()
                .and_then(|record| record.acknowledged_version().map(str::to_owned)),
        );
        let (state, primary_tab) = if let Some(smoke_profile) = smoke_profile {
            // Native smoke is an explicit opt-in deterministic startup mode.
            // It always drives the repository-owned child instead of letting
            // any previously saved workspace replace that fixture, and it
            // deliberately suppresses restored secondary windows so smoke
            // runs stay isolated from the user's real workspace.
            let (state, primary_tab) =
                AppState::with_primary_session(context, Some(smoke_profile), configuration);
            (state, Some(primary_tab))
        } else if let Some(workspace) = configuration.workspace().cloned() {
            // The saved workspace's own tabs are this, the primary, window;
            // its additional windows are opened by the composition root once
            // this one exists (ADR 0033).
            pending_restored_windows = workspace.windows().to_vec();
            // Carried forward so a run that never resizes the window still
            // saves the geometry it was restored at.
            restored_geometry = workspace.geometry().copied();
            (
                AppState::with_restored_workspace(context, configuration, &workspace),
                None,
            )
        } else {
            (AppState::with_launcher(configuration), None)
        };
        Self {
            state,
            last_session_pump: None,
            recording_view: Default::default(),
            recording_request: None,
            recording_preference_unsaved: false,
            pane_rects: Vec::new(),
            pane_layout_menu: None,
            pane_controls: panes::PaneControls::default(),
            pane_details_open: false,
            pane_close: None,
            image_budget,
            local_persistence_provider: detect_default_local_persistence_provider(),
            primary_tab,
            window_was_focused: true,
            window_title: APPLICATION_TITLE.to_owned(),
            native_smoke,
            palette: PaletteState::default(),
            configuration_status,
            configuration_reloader: ConfigurationReloader::unavailable(),
            secret_store,
            secure_storage_feedback: None,
            host_recipe_outcome: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            native_tunnel: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            tunnel_browser: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_browser: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_discovery: Vec::new(),
            #[cfg(feature = "experimental-dev-tunnels")]
            host_discovery_queue: std::collections::VecDeque::new(),
            #[cfg(feature = "experimental-dev-tunnels")]
            running_tunnels: Default::default(),
            #[cfg(feature = "experimental-dev-tunnels")]
            local_hosting: profile_hosting::Controller::native(),
            #[cfg(feature = "local-host-settings")]
            local_remote_access: desktop_remote_access::Controller::native(),
            inspector_restore_focus: None,
            rename_restore_focus: None,
            rename_restore_tab: None,
            clipboard_paste: None,
            overlays: OverlayState::default(),
            pending_terminal_image_save: None,
            terminal_image_copy_result: None,
            terminal_image_save_result: None,
            native_menu: festerm_macos_window::NativeMenu::unavailable(),
            native_menu_shortcut_cache: NativeMenuShortcutCache::default(),
            wake_monitor: None,
            wake_requested: Arc::new(AtomicBool::new(false)),
            automation_window: crate::application::WindowId::PRIMARY,
            automation_settings: Default::default(),
            automation_commands: Vec::new(),
            automation_command_overflow: false,
            safe_mode: false,
            open_automation_settings: false,
            focus_mode: false,
            terminal_fonts_installed: true,
            effective_terminal_font,
            terminal_font_generation,
            font_downloads: crate::font_downloads::FontDownloads::native(),
            about_icon: Some(about_icon),
            updates,
            update_exit_requested: false,
            update_restart_authorized: false,
            update_restart_declined: false,
            quit_confirmed: false,
            safe_restart_requested: false,
            normal_restart_requested: false,
            powershell_shutdown_started: None,
            #[cfg(feature = "javascript-program-dev")]
            javascript_shutdown_settled: false,
            role: WindowRole::Primary,
            application_live_session_counts: None,
            pending_configuration_broadcast: None,
            window_close_accepted: false,
            workspace_save_requested: false,
            window_geometry: restored_geometry,
            pending_geometry_save: None,
            pending_restored_windows,
            #[cfg(test)]
            palette_build_count: Cell::new(0),
            #[cfg(test)]
            native_menu_shortcut_build_count: Cell::new(0),
        }
    }

    pub(crate) fn install_native_menu(&mut self, context: &egui::Context) {
        let context = context.clone();
        self.native_menu =
            festerm_macos_window::install_application_menu(std::sync::Arc::new(move || {
                context.request_repaint()
            }));
        self.update_native_menu();
    }

    /// Starts the platform wake-notification hook (resume-from-sleep on
    /// macOS/Windows, `PrepareForSleep` over D-Bus on Linux; a no-op on any
    /// other platform). The callback only sets a flag and asks for a
    /// repaint; the actual liveness probe runs later on the main thread from
    /// `logic`, since `AppState`'s tabs are not safe to touch from the
    /// monitor's own OS thread.
    pub(crate) fn install_wake_monitor(&mut self, context: &egui::Context) {
        let context = context.clone();
        let wake_requested = Arc::clone(&self.wake_requested);
        self.wake_monitor = Some(PlatformWakeMonitor::install(Arc::new(move || {
            wake_requested.store(true, Ordering::Release);
            context.request_repaint();
        })));
    }

    /// Keeps the native macOS traffic lights vertically centered against the
    /// chip row. Re-applied every frame from the current chrome geometry
    /// (`festerm_ui_egui::chrome::chrome_band_center_from_top`) rather than
    /// assumed once at window creation, so it stays correct across a future
    /// runtime chip-height change with no further wiring.
    #[cfg(target_os = "macos")]
    fn sync_native_window_chrome(&self, context: &egui::Context, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

        let Ok(window_handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(appkit_handle) = window_handle.as_raw() else {
            return;
        };
        // Every window the process owns is swept, not just the one this
        // handle addresses: only eframe's root viewport exposes a
        // `raw-window-handle`, and the additional windows fesTerm opens
        // (ADR 0033) need the very same chrome - without it AppKit drags
        // *them* whenever one of their chips is dragged, so tabs could
        // never be moved out of any window but the first.
        festerm_macos_window::sync_window_chrome(f64::from(
            festerm_ui_egui::chrome::chrome_band_center_from_top(self.state.show_session_details()),
        ));

        // AppKit doesn't reliably hand first-responder status back to
        // winit's content view just because the window became key again -
        // see `reclaim_first_responder`'s doc comment for why a plain click
        // on the blank native title-bar strip can regain window focus
        // without ever restoring real keyboard delivery. Re-assert it on
        // every regained-focus event regardless of where the activating
        // click landed.
        let window_just_focused = context.input(|i| {
            i.events
                .iter()
                .any(|event| matches!(event, egui::Event::WindowFocused(true)))
        });
        if window_just_focused {
            festerm_macos_window::reclaim_first_responder(appkit_handle.ns_view);
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn sync_native_window_chrome(&self, _context: &egui::Context, _frame: &eframe::Frame) {}

    fn handle_native_menu_commands(&mut self, context: &egui::Context) {
        while let Some(command) = self.native_menu.try_recv() {
            self.dispatch_native_menu_command(command, context);
            self.cancel_invalid_clipboard_paste(context);
        }
    }

    fn dispatch_native_menu_command(
        &mut self,
        command: festerm_macos_window::NativeMenuCommand,
        context: &egui::Context,
    ) {
        if self.overlays.blocks_terminal_input()
            && command != festerm_macos_window::NativeMenuCommand::Paste
        {
            return;
        }
        use festerm_config::KeyboardAction as A;
        use festerm_macos_window::NativeMenuCommand;
        let action = match command {
            NativeMenuCommand::Paste => None,
            NativeMenuCommand::NewTextDocument => None,
            NativeMenuCommand::NewSession => Some(A::NewSession),
            NativeMenuCommand::NewWindow => Some(A::NewWindow),
            NativeMenuCommand::StartLocalShell => Some(A::StartLocalShell),
            NativeMenuCommand::OpenSettings => Some(A::Settings),
            NativeMenuCommand::CloseActiveSurface => Some(A::CloseActiveSurface),
            NativeMenuCommand::ToggleCommandPalette => Some(A::CommandPalette),
            NativeMenuCommand::ClearTerminal => Some(A::ClearTerminal),
            NativeMenuCommand::ResetTerminal => Some(A::ResetTerminal),
            NativeMenuCommand::ToggleFocusMode => Some(A::ToggleFocusMode),
            NativeMenuCommand::ToggleSessionInspector => None,
        };
        if let Some(action) = action {
            let bindings = self.state.keyboard_bindings();
            // Some native integrations also surface the accelerator key.
            // Remove that counterpart before egui dispatch, not by frame time.
            crate::keyboard::consume(context, bindings, action);
            if let TabContent::Session(session) = &self.state.active_tab().content {
                let mut recorder = session
                    .controller
                    .input_recorder
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                recorder.set_target(
                    self.state.active().chip_id(),
                    session.controller.lifecycle_generation(),
                );
                recorder.record(
                    "native-menu",
                    festerm_ui_egui::routing_trace::Metadata {
                        class: action.title(),
                        modifiers: 0,
                    },
                    "menu-command-dispatched-key-provenance-unknown",
                    "no-delivery",
                    0,
                );
            }
        }
        match command {
            NativeMenuCommand::Paste => {
                if self.terminal_owns_input() {
                    self.paste_into_active_session(context);
                } else if self.terminal_surface_owns_input()
                    && matches!(&self.state.active_tab().content,
                        TabContent::Session(session) if session.view.rectangle_copy_active())
                {
                    tracing::debug!(target: "festerm::input", "native paste ignored during rectangle copy");
                } else {
                    context.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            }
            NativeMenuCommand::NewTextDocument => {
                self.state.dispatch(AppCommand::NewTextDocument, context)
            }
            NativeMenuCommand::NewSession => self.state.dispatch(AppCommand::OpenLauncher, context),
            NativeMenuCommand::NewWindow => self.state.dispatch(AppCommand::OpenWindow, context),
            NativeMenuCommand::StartLocalShell => {
                self.state.dispatch(AppCommand::StartLocalSession, context)
            }
            NativeMenuCommand::OpenSettings => {
                self.state.dispatch(AppCommand::OpenSettings, context)
            }
            NativeMenuCommand::CloseActiveSurface => {
                let active = self.state.active();
                self.request_close_tab(active, context);
            }
            NativeMenuCommand::ToggleCommandPalette => self.palette.toggle(),
            NativeMenuCommand::ToggleSessionInspector => {
                self.toggle_inspector_from_current_focus(context)
            }
            NativeMenuCommand::ClearTerminal => self.clear_active_terminal(context),
            NativeMenuCommand::ResetTerminal => self.reset_active_terminal(context),
            NativeMenuCommand::ToggleFocusMode => self.toggle_focus_mode(context),
        }
    }

    fn update_native_menu(&mut self) {
        let close_label = match self.state.active_tab().content {
            TabContent::Launcher => "Close Launcher",
            TabContent::Settings => "Close Settings",
            TabContent::Profiles => "Close Profiles",
            TabContent::Enterprise(_) => "Close Enterprise",
            TabContent::RemoteSessions(_) => "Close Remote Sessions",
            TabContent::MarkdownViewer(_) => "Close Markdown Viewer",
            TabContent::TextEditor(_) => "Close Editor",
            TabContent::SshAuthenticationRequired(_)
            | TabContent::SftpAuthenticationRequired(_)
            | TabContent::SftpFileManagerAuthenticationRequired(_)
            | TabContent::SftpFileManager(_)
            | TabContent::PowerShell(_)
            | TabContent::Session(_) => "Close Session",
        };
        self.native_menu.update(
            close_label,
            matches!(self.state.active_tab().content, TabContent::Session(_)),
            self.state.inspector_open(),
        );
        let overlays_block_terminal_input = self.overlays.blocks_terminal_input();
        let palette_open = self.palette.is_open();
        let terminal_command_scope = self.terminal_surface_owns_input();
        let bindings = self.state.keyboard_bindings();
        let rebuild_shortcuts = self.native_menu_shortcut_cache.needs_rebuild(
            bindings,
            overlays_block_terminal_input,
            palette_open,
            terminal_command_scope,
        );
        if rebuild_shortcuts {
            let shortcuts = self.build_native_menu_shortcuts(
                overlays_block_terminal_input,
                palette_open,
                terminal_command_scope,
            );
            self.native_menu_shortcut_cache.store(
                bindings,
                overlays_block_terminal_input,
                palette_open,
                terminal_command_scope,
                shortcuts,
            );
        }
        if rebuild_shortcuts || self.native_menu.shortcuts_need_update() {
            self.native_menu
                .update_shortcuts(&self.native_menu_shortcut_cache.shortcuts);
        }
    }

    fn build_native_menu_shortcuts(
        &self,
        overlays_block_terminal_input: bool,
        palette_open: bool,
        terminal_command_scope: bool,
    ) -> Vec<festerm_macos_window::NativeShortcut> {
        #[cfg(test)]
        self.native_menu_shortcut_build_count
            .set(self.native_menu_shortcut_build_count.get() + 1);
        use festerm_config::KeyboardAction as A;
        use festerm_macos_window::NativeMenuCommand as N;
        let bindings = self.state.keyboard_bindings();
        let shortcuts = [
            (N::NewSession, A::NewSession),
            (N::NewWindow, A::NewWindow),
            (N::StartLocalShell, A::StartLocalShell),
            (N::OpenSettings, A::Settings),
            (N::CloseActiveSurface, A::CloseActiveSurface),
            (N::ToggleCommandPalette, A::CommandPalette),
            (N::ClearTerminal, A::ClearTerminal),
            (N::ResetTerminal, A::ResetTerminal),
            (N::ToggleFocusMode, A::ToggleFocusMode),
        ]
        .into_iter()
        .filter_map(|(command, action)| {
            if overlays_block_terminal_input || (palette_open && action != A::CommandPalette) {
                return None;
            }
            if action.scope() == festerm_config::KeyboardScope::Terminal && !terminal_command_scope
            {
                return None;
            }
            let parsed = festerm_config::Chord::parse(
                bindings.effective(action, cfg!(target_os = "macos")),
                cfg!(target_os = "macos"),
            )
            .ok()??;
            let key = match parsed.key {
                "Comma" => ",".into(),
                "Period" => ".".into(),
                "Tab" => "\t".into(),
                "Minus" => "-".into(),
                "Plus" => "+".into(),
                "Equals" => "=".into(),
                key if key.starts_with('F') && key.len() > 1 => {
                    char::from_u32(0xf704 + key[1..].parse::<u32>().ok()? - 1)?.to_string()
                }
                key => key.to_lowercase(),
            };
            Some(festerm_macos_window::NativeShortcut {
                command,
                key,
                control: parsed.ctrl,
                command_modifier: parsed.command,
                option: parsed.alt,
                shift: parsed.shift,
            })
        })
        .collect();
        shortcuts
    }

    fn handle_paste_request(
        &mut self,
        tab: TabId,
        text: String,
        clipboard_token: Option<u64>,
        context: &egui::Context,
    ) {
        let input_ownership_epoch = self.state.input_ownership_epoch();
        let text = normalize_paste_line_endings(&text);
        let Some(session) = self.state.session_tab_mut(tab) else {
            return;
        };
        if !session.accepts_input() {
            if let Some(token) = clipboard_token {
                session
                    .controller
                    .cancel_clipboard_input(token, "discarded-clipboard-cancelled");
            }
            self.show_clipboard_discard_notice(tab);
            return;
        }
        let bracketed_paste = session.terminal.modes().bracketed_paste();
        // Deferred output may still disable bracketed paste, so the cached
        // mode cannot exempt multiline text from confirmation.
        let deferred_output = session.output_ingest_deferred;
        let line_count = paste_line_count(&text);
        let character_count = text.chars().count();
        let requires_confirmation = character_count >= LARGE_PASTE_CHARACTER_THRESHOLD
            || line_count >= LARGE_PASTE_LINE_THRESHOLD
            || ((!bracketed_paste || deferred_output) && line_count > 1);
        if !requires_confirmation {
            self.deliver_ordered_paste(tab, text, clipboard_token, context);
            return;
        }
        self.overlays.pending_paste = Some(PendingPasteConfirmation {
            _human_input_intent: session.controller.begin_pending_human_input(),
            clipboard_token,
            opened_frame: context.cumulative_frame_nr(),
            tab,
            identity: session.label.clone(),
            text,
            transport_state: session.status_bar_label(),
            lifecycle_generation: session.controller.lifecycle_generation(),
            input_ownership_epoch,
            bracketed_paste,
            deferred_output,
            cancel_focus_requested: false,
        });
    }

    /// Inspects this frame's OS file drops (`docs/gui-design.md`
    /// "Drag-and-drop input") and, for a local live session that still
    /// accepts input, stages a bounded insertion preview instead of ever
    /// silently guessing shell-specific quoting. Drops onto anything else
    /// (SSH/serial sessions, Launcher/Settings, an already-blocked overlay,
    /// or a session that no longer accepts input) are rejected with a
    /// factual transient notice rather than a misleading client-local path
    /// insertion.
    fn handle_dropped_files(&mut self, context: &egui::Context) {
        let dropped = context.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        if self.overlays.blocks_terminal_input() {
            return;
        }
        let active = self.state.active();
        if self.state.sftp_file_manager_tab_mut(active).is_some() {
            self.handle_dropped_files_on_sftp_tab(context, active, &dropped);
            return;
        }
        let Some(session) = self.state.session_tab_mut(active) else {
            self.reject_file_drop(context, "File drop needs an active session.");
            return;
        };
        if !matches!(
            session.inspector_transport,
            InspectorTransport::Local { .. }
        ) {
            self.reject_file_drop(
                context,
                "File drop only inserts paths into a local session, never a remote or serial one.",
            );
            return;
        }
        if !session.accepts_input() {
            self.reject_file_drop(context, "File drop needs a running session.");
            return;
        }
        let paths: Vec<String> = dropped
            .iter()
            .map(|file| file.path().to_string_lossy().into_owned())
            .collect();
        if paths.is_empty() {
            return;
        }
        let identity = session.label.clone();
        let lifecycle_generation = session.controller.lifecycle_generation();
        let path_count = paths.len();
        let human_input_intent = session.controller.begin_pending_human_input();
        self.overlays.pending_file_drop = Some(PendingFileDropConfirmation {
            _human_input_intent: human_input_intent,
            tab: active,
            identity,
            text: paths.join(" "),
            path_count,
            lifecycle_generation,
            cancel_focus_requested: false,
        });
    }

    /// The SFTP-file-manager half of `handle_dropped_files` (issue #137):
    /// external OS drops onto the *remote* pane upload into its current
    /// directory; drops onto the local pane (or anywhere else in the tab,
    /// e.g. the transfer rail) are explicitly unsupported, matching the
    /// terminal-session path's "never silently guess" stance. This tab's
    /// body hasn't rendered yet this frame, so the target pane is resolved
    /// from wherever `show_pane` last drew each pane, cached on the tab.
    fn handle_dropped_files_on_sftp_tab(
        &mut self,
        context: &egui::Context,
        active: crate::tabs::TabId,
        dropped: &[egui::DroppedFileHandle],
    ) {
        let Some(tab) = self.state.sftp_file_manager_tab_mut(active) else {
            return;
        };
        let drop_pos = context.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let over_remote_pane = drop_pos.is_some_and(|pos| {
            tab.last_remote_pane_rect
                .is_some_and(|rect| rect.contains(pos))
        });
        if !over_remote_pane {
            self.reject_file_drop(
                context,
                "Drop files onto the remote pane to upload them; the local pane doesn't accept file drops.",
            );
            return;
        }
        let paths: Vec<std::path::PathBuf> = dropped
            .iter()
            .map(|file| file.path().to_path_buf())
            .collect();
        if paths.is_empty() {
            return;
        }
        match tab.enqueue_external_drop_upload(paths) {
            Ok(0) => {}
            Ok(_) => {
                context.request_repaint();
            }
            Err(message) => self.reject_file_drop(context, &message),
        }
    }

    fn reject_file_drop(&mut self, context: &egui::Context, message: &str) {
        self.overlays.transient_notice = Some((
            message.to_owned(),
            Instant::now() + Duration::from_millis(2_500),
        ));
        context.request_repaint();
    }

    /// Shared automatic-save orchestration for the "workspace/configuration"
    /// candidate seam (#53): every write-through path here computes a
    /// validated replacement `Configuration`, asks the reloader to persist
    /// it, and only commits that replacement into `self.state` if the write
    /// actually succeeded (`ConfigurationStartupStatus::was_saved`) -
    /// otherwise the in-memory configuration is left untouched and the
    /// caller only learns about the failure via `self.configuration_status`.
    /// The shared automation preference pair is a narrow exception: it reflects
    /// the desired in-process state even after a failed save, with separate
    /// sticky uncertainty feedback and live admission stopped.
    ///
    /// Centralizing this removes seven independently hand-written copies of
    /// the same "commit only on success" check (previously each a
    /// `matches!(status, ...)` written against a different specific success
    /// variant) into one place, so a future ninth call site can't
    /// accidentally omit the guard and commit an unsaved change. This is a
    /// data/control-flow extraction only, scoped to the three fields it
    /// already reads (`self.state`, `self.configuration_reloader`,
    /// `self.configuration_status`); it does not become a new "manager"
    /// type, matching the constraint in #53's issue body.
    fn apply_configuration_save(
        &mut self,
        replacement: Result<festerm_config::Configuration, festerm_config::ConfigError>,
        on_invalid: impl FnOnce(
            crate::configuration_startup::ConfigurationLoadFailure,
        ) -> ConfigurationStartupStatus,
        save: impl FnOnce(
            &crate::configuration_startup::ConfigurationReloader,
            &festerm_config::Configuration,
        ) -> (ConfigurationStartupStatus, Option<Configuration>),
    ) -> bool {
        let replacement = match replacement {
            Ok(replacement) => replacement,
            Err(_) => {
                self.configuration_status =
                    on_invalid(crate::configuration_startup::ConfigurationLoadFailure::Invalid);
                return false;
            }
        };
        let replacement = match self
            .configuration_reloader
            .automation_configuration(&replacement)
        {
            Ok(replacement) => replacement,
            Err(_) => {
                self.configuration_status =
                    on_invalid(crate::configuration_startup::ConfigurationLoadFailure::Invalid);
                return false;
            }
        };
        #[cfg(feature = "experimental-dev-tunnels")]
        if let Err(message) = self
            .local_hosting
            .fence_changes(self.state.configuration(), &replacement)
        {
            self.secure_storage_feedback = Some(message);
            self.configuration_status =
                on_invalid(crate::configuration_startup::ConfigurationLoadFailure::Invalid);
            return false;
        }
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        if self
            .state
            .configuration()
            .profiles()
            .iter()
            .filter_map(|profile| profile.as_local().and_then(|local| local.tunnel_hosting()))
            .any(|old| {
                !replacement
                    .profiles()
                    .iter()
                    .filter_map(|profile| {
                        profile.as_local().and_then(|local| local.tunnel_hosting())
                    })
                    .any(|new| new == old)
            })
        {
            self.secure_storage_feedback = Some("Use a Dev Tunnel hosting-capable build to revoke this profile's exposure before changing or deleting its binding.");
            self.configuration_status =
                on_invalid(crate::configuration_startup::ConfigurationLoadFailure::Invalid);
            return false;
        }
        let (status, persisted) = save(&self.configuration_reloader, &replacement);
        let was_saved = status.was_saved();
        if was_saved {
            let persisted = persisted.expect("successful configuration save returns its document");
            // Broadcast only this successfully persisted replacement.
            // Other save paths and sibling-window ordering are not fenced.
            self.pending_configuration_broadcast = Some(persisted.clone());
            self.state.replace_configuration(persisted);
        } else if status.save_reconciliation_required() {
            if status.save_outcome_unknown() {
                self.report_unknown_configuration_save(false);
            } else {
                self.report_blocked_configuration_save();
            }
        } else if status.save_was_busy() {
            self.report_configuration_notice(crate::configuration_startup::SAVE_BUSY_MESSAGE);
        }
        self.configuration_status = status;
        was_saved
    }

    pub(crate) fn report_unknown_configuration_save(&mut self, resources_retained: bool) {
        let notice = if resources_retained {
            SecretCleanupNotice::ConfigurationResourceUnknown
        } else {
            SecretCleanupNotice::ConfigurationUnknown
        };
        self.publish_shared_notice(notice);
    }

    fn report_blocked_configuration_save(&mut self) {
        self.publish_shared_notice(SecretCleanupNotice::ConfigurationBlocked);
    }

    fn publish_shared_notice(&mut self, notice: SecretCleanupNotice) {
        self.report_configuration_notice(notice.message());
        self.configuration_reloader
            .secret_cleanup_failure()
            .fetch_or(notice.bit(), Ordering::Release);
    }

    pub(crate) fn report_configuration_notice(&mut self, message: &'static str) {
        self.report_configuration_notice_at(message, Instant::now());
    }

    fn report_configuration_notice_at(&mut self, message: &'static str, now: Instant) {
        self.secure_storage_feedback = Some(message);
        let notice = &mut self.overlays.configuration_notice;
        if let Some((text, deadline)) = notice {
            if (!self.overlays.configuration_notice_rendered || *deadline > now)
                && !text.contains(message)
            {
                if text.len() + message.len() < 4096 {
                    text.push(' ');
                    text.push_str(message);
                    *deadline = now + Duration::from_secs(12);
                    self.overlays.configuration_notice_rendered = false;
                    return;
                }
            } else if !self.overlays.configuration_notice_rendered || *deadline > now {
                *deadline = now + Duration::from_secs(12);
                self.overlays.configuration_notice_rendered = false;
                return;
            }
        }
        *notice = Some((message.to_owned(), now + Duration::from_secs(12)));
        self.overlays.configuration_notice_rendered = false;
    }

    fn report_secret_cleanup_failure(
        &mut self,
        notice: SecretCleanupNotice,
        context: &egui::Context,
    ) {
        self.publish_shared_notice(notice);
        context.request_repaint_of(egui::ViewportId::ROOT);
    }

    pub(crate) fn report_shared_cleanup_failures(&mut self, notices: u16) {
        for notice in SecretCleanupNotice::ALL {
            if notices & notice.bit() != 0 {
                self.report_configuration_notice(notice.message());
            }
        }
    }

    pub(crate) fn take_shared_cleanup_failures(&self) -> u16 {
        self.configuration_reloader
            .secret_cleanup_failure()
            .swap(0, Ordering::AcqRel)
    }

    /// The configuration source, secret-store handle and last configuration
    /// status a newly opened window should inherit (ADR 0032): these are
    /// application-scoped services, so a second window shares them rather
    /// than opening its own (which would contend for the sessiond registry
    /// lock and re-prompt the OS keychain).
    pub(crate) fn shared_application_services(
        &self,
    ) -> (
        Configuration,
        ConfigurationStartupStatus,
        ConfigurationReloader,
        Result<Arc<dyn SecretStore>, SecretStoreError>,
        SharedDocuments,
    ) {
        (
            self.state.configuration().clone(),
            self.configuration_status,
            self.configuration_reloader.clone(),
            self.secret_store.clone(),
            Rc::clone(self.state.documents()),
        )
    }

    /// Hands the composition root any configuration this window has just
    /// committed, so it can be applied to every sibling window (ADR 0032).
    pub(crate) fn take_configuration_broadcast(&mut self) -> Option<Configuration> {
        self.pending_configuration_broadcast.take()
    }

    pub(crate) fn live_session_counts(&self) -> crate::tabs::LiveSessionCounts {
        self.state.live_session_counts()
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn javascript_program_coordinator(
        &self,
    ) -> crate::javascript_program_lifecycle::JavaScriptProgramCoordinator {
        self.state.javascript_program_coordinator()
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn set_javascript_program_coordinator(
        &mut self,
        coordinator: crate::javascript_program_lifecycle::JavaScriptProgramCoordinator,
    ) {
        self.state.set_javascript_program_coordinator(coordinator);
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn force_javascript_program_shutdown(&self) {
        self.state.force_javascript_program_shutdown();
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn report_javascript_program_cleanup_failure(&mut self, programs: usize) {
        self.state
            .report_javascript_program_cleanup_failure(programs);
    }

    pub(crate) fn set_application_live_session_counts(
        &mut self,
        counts: crate::tabs::LiveSessionCounts,
    ) {
        self.application_live_session_counts = Some(counts);
    }

    /// Adopts a configuration a sibling window committed. Deliberately narrow:
    /// it swaps the immutable document consulted for preference reads and
    /// future Launcher choices and refreshes the derived interface state, and
    /// touches no tab, focus, scroll offset, selection, or in-progress text
    /// entry (ADR 0032).
    pub(crate) fn adopt_broadcast_configuration(&mut self, configuration: Configuration) {
        let Ok(configuration) = self
            .configuration_reloader
            .automation_configuration(&configuration)
            .and_then(|configuration| {
                self.configuration_reloader
                    .recording_configuration(&configuration)
            })
        else {
            self.queue_automation_command(crate::automation::NativeCommand::SafetyStop);
            return;
        };
        if !configuration.interface_settings().mcp_enabled() {
            self.automation_settings.disable();
        }
        if !configuration.interface_settings().javascript_enabled() {
            self.automation_settings.workflow.disable();
        }
        if configuration.interface_settings().image_memory_budget()
            != self
                .state
                .configuration()
                .interface_settings()
                .image_memory_budget()
        {
            self.image_budget
                .set_preference(configuration.interface_settings().image_memory_budget());
        }
        self.state.adopt_configuration(configuration);
    }

    /// True when this window's close request has been accepted and the
    /// composition root should drop it. Meaningful only for secondary
    /// windows; the primary window's close is the application quit path.
    pub(crate) fn window_close_accepted(&self) -> bool {
        (self.window_close_accepted || self.quit_confirmed)
            && (self.state.background_worker_count() == 0
                || {
                    #[cfg(feature = "javascript-program-dev")]
                    {
                        self.javascript_shutdown_settled
                            && self.state.background_worker_count()
                                == self.state.javascript_program_worker_count()
                    }
                    #[cfg(not(feature = "javascript-program-dev"))]
                    {
                        false
                    }
                }
                || self
                    .powershell_shutdown_started
                    .is_some_and(|started| started.elapsed() >= Duration::from_secs(45)))
    }

    pub(crate) fn window_close_requested(&self) -> bool {
        self.window_close_accepted || self.quit_confirmed
    }

    pub(crate) fn clear_profile_screen_state(&self, context: &egui::Context) {
        for tab in self.state.tabs() {
            if matches!(tab.content, TabContent::Profiles) {
                crate::screens::clear_profiles_screen_state(context, tab.id);
            }
        }
    }

    /// The existing window-exit gate also owns enterprise and remote discovery cleanup.
    pub(crate) fn prepare_powershell_shutdown(&mut self, context: &egui::Context) -> bool {
        let started = *self
            .powershell_shutdown_started
            .get_or_insert_with(Instant::now);
        self.state.request_background_shutdown();
        self.state.drain_background_tabs(context);
        #[cfg(feature = "javascript-program-dev")]
        {
            let programs = self.state.javascript_program_worker_count();
            if programs == 0 {
                self.javascript_shutdown_settled = true;
            } else if started.elapsed() >= Duration::from_millis(500) {
                self.state.force_javascript_program_shutdown();
                if started.elapsed() >= Duration::from_millis(2_500) {
                    self.state
                        .report_javascript_program_cleanup_failure(programs);
                    self.javascript_shutdown_settled = true;
                }
            }
            if self.javascript_shutdown_settled && self.state.background_worker_count() == programs
            {
                return true;
            }
        }
        if self.state.background_worker_count() == 0 {
            return true;
        }
        if started.elapsed() >= Duration::from_secs(45) {
            tracing::error!("Background session cleanup deadline expired during application shutdown; remote state is unconfirmed");
            return true;
        }
        context.request_repaint_after(Duration::from_millis(50));
        false
    }

    /// One-shot consumption of this window's request for another window.
    pub(crate) fn take_window_open_request(&mut self) -> bool {
        self.state.take_window_open_request()
    }

    /// Captures a metadata-only workspace snapshot and saves it immediately
    /// (`docs/gui-design.md` "Configuration": open/closed tabs, their order,
    /// and the active tab autosave on every change - there is no manual
    /// Save action). The current configuration changes only after the
    /// atomic file replacement has succeeded.
    ///
    /// Called only on the primary window and only by the composition root,
    /// which alone can see every window's tabs; `additional_windows` carries
    /// the siblings' already-captured state (ADR 0033).
    pub(crate) fn save_workspace(
        &mut self,
        additional_windows: Vec<festerm_config::WorkspaceWindow>,
        next_identifier: &mut usize,
    ) {
        if self.role == WindowRole::Secondary || self.native_smoke.is_some() {
            // Every window contributes its tabs, but exactly one write
            // happens, through the same choke point as every other
            // configuration write (ADR 0015).
            return;
        }
        self.apply_configuration_save(
            self.state.capture_workspace_configuration(
                additional_windows,
                next_identifier,
                self.window_geometry,
            ),
            ConfigurationStartupStatus::WorkspaceSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_workspace,
        );
    }

    /// Captures this window's restorable tabs, focus, and geometry as one
    /// additional-window entry, or `None` when it has nothing restorable.
    pub(crate) fn capture_additional_window(
        &self,
        next_identifier: &mut usize,
    ) -> Option<festerm_config::WorkspaceWindow> {
        let (tabs, focused_tab_id) = self
            .state
            .capture_window_workspace_tabs(next_identifier)
            .ok()?;
        if tabs.is_empty() {
            return None;
        }
        let pane_groups = self.state.saved_pane_groups(&tabs);
        Some(
            festerm_config::WorkspaceWindow::new(tabs, focused_tab_id, self.window_geometry)
                .with_pane_groups(pane_groups)
                .expect("captured groups contain only this window's saved views"),
        )
    }

    /// One-shot consumption of this window's "my tab list changed" flag, so
    /// the composition root can save one workspace covering every window.
    pub(crate) fn take_workspace_save_request(&mut self) -> bool {
        std::mem::take(&mut self.workspace_save_requested)
    }

    pub(crate) fn take_session_name_changes(&mut self) -> crate::tabs::SessionNameChanges {
        self.state.take_session_name_changes()
    }

    pub(crate) fn settle_session_name_save(&mut self, saved: bool, configuration: &Configuration) {
        self.state.settle_session_name_save(saved, configuration);
    }

    /// One complete replacement covers all windows' aliases and, when
    /// enabled, their workspace. No per-window writer can overwrite a
    /// sibling's committed naming metadata.
    pub(crate) fn save_session_names(
        &mut self,
        changes: Vec<(
            festerm_config::DurableSessionIdentity,
            Option<festerm_config::SessionAlias>,
            u64,
        )>,
        additional_windows: Vec<festerm_config::WorkspaceWindow>,
        next_identifier: &mut usize,
        include_workspace: bool,
    ) -> bool {
        if self.role == WindowRole::Secondary || self.native_smoke.is_some() {
            return false;
        }
        let mut replacement = if include_workspace {
            self.state.capture_workspace_configuration(
                additional_windows,
                next_identifier,
                self.window_geometry,
            )
        } else {
            Ok(self.state.configuration().clone())
        };
        // Latest explicit edit wins only for the seed, not another live view.
        let mut changes = changes;
        changes.sort_unstable_by_key(|(_, _, revision)| *revision);
        for (identity, alias, _) in changes {
            replacement = replacement.and_then(|configuration| {
                configuration.with_durable_session_alias(identity, alias)
            });
        }
        self.apply_configuration_save(
            replacement,
            ConfigurationStartupStatus::SessionNamesSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_session_names,
        )
    }

    pub(crate) fn show_session_name_persistence_notice(
        &mut self,
        context: &egui::Context,
        persistence_unavailable: bool,
        failure: Option<crate::configuration_startup::ConfigurationLoadFailure>,
    ) {
        use crate::configuration_startup::ConfigurationLoadFailure;
        let kind = if failure == Some(ConfigurationLoadFailure::OutcomeUnknown) {
            SessionNameNoticeKind::OutcomeUnknown
        } else if failure == Some(ConfigurationLoadFailure::ReconciliationRequired) {
            SessionNameNoticeKind::ReconciliationRequired
        } else if failure == Some(ConfigurationLoadFailure::SaveBusy) {
            SessionNameNoticeKind::SaveBusy
        } else if persistence_unavailable {
            SessionNameNoticeKind::LiveOnly
        } else {
            SessionNameNoticeKind::SaveFailed
        };
        self.show_session_name_notice(context, kind);
    }

    pub(crate) fn show_session_name_validation_notice(
        &mut self,
        context: &egui::Context,
        failure: festerm_config::ConfigError,
    ) {
        let kind = match failure.kind() {
            festerm_config::ConfigErrorKind::ForbiddenSecretValue => {
                SessionNameNoticeKind::SecretLike
            }
            _ => SessionNameNoticeKind::Invalid,
        };
        self.show_session_name_notice(context, kind);
    }

    fn show_session_name_notice(&mut self, context: &egui::Context, kind: SessionNameNoticeKind) {
        self.overlays.queue_session_name_notice(kind);
        context.request_repaint();
    }

    /// Whether workspace restore is enabled, which is a configuration
    /// preference and therefore identical in every window.
    pub(crate) const fn restores_workspace(&self) -> bool {
        self.state.restore_workspace()
    }

    /// Records where the platform says this window currently is and how large
    /// it is, so a saved workspace can reopen it that way (ADR 0033).
    /// Platforms that refuse to report a window's own position (Wayland)
    /// leave this `None`, and the window restores at the default size
    /// wherever the platform puts it.
    fn record_window_geometry(&mut self, context: &egui::Context) {
        let (position, size) = context.input(|input| {
            let viewport = input.viewport();
            (
                viewport.outer_rect.or(viewport.inner_rect).map(|r| r.min),
                viewport.inner_rect.map(|rect| rect.size()),
            )
        });
        let (Some(position), Some(size)) = (position, size) else {
            return;
        };
        let geometry =
            festerm_config::WorkspaceWindowGeometry::new(position.x, position.y, size.x, size.y);
        if self.window_geometry != Some(geometry) {
            self.window_geometry = Some(geometry);
            // Geometry is saved with the workspace rather than on its own,
            // and a live drag-resize reports a new size on nearly every
            // frame, so the write waits until the window has been still for
            // a moment instead of rewriting the file throughout the drag.
            self.pending_geometry_save = Some(std::time::Instant::now() + GEOMETRY_SAVE_DEBOUNCE);
            // Nothing else is animating once the drag ends, so the deadline
            // needs a frame of its own to be noticed.
            context.request_repaint_after(GEOMETRY_SAVE_DEBOUNCE);
        }
        if self
            .pending_geometry_save
            .is_some_and(|due| std::time::Instant::now() >= due)
        {
            self.save_pending_geometry();
        }
    }

    /// Folds an outstanding geometry change into the next workspace write.
    ///
    /// The composition root performs the single write covering every window
    /// and ignores the request when workspace restore is off, exactly as it
    /// does for a tab change.
    fn save_pending_geometry(&mut self) {
        if self.pending_geometry_save.take().is_some() && self.workspace_autosave_enabled() {
            self.workspace_save_requested = true;
        }
    }

    fn workspace_autosave_enabled(&self) -> bool {
        self.native_smoke.is_none() && self.state.restore_workspace()
    }

    /// This window's last reported size, used to size a window detached from
    /// it like the one the tab left.
    pub(crate) fn window_size(&self) -> Option<egui::Vec2> {
        self.window_geometry.map(|geometry| {
            let (width, height) = geometry.size();
            egui::vec2(width, height)
        })
    }

    /// Moves one of this window's tabs out, with its live session intact.
    pub(crate) fn detach_tab(&mut self, id: crate::tabs::TabId) -> Option<crate::tabs::Tab> {
        self.state.detach_tab(id)
    }

    /// Takes ownership of a tab dropped onto this window.
    pub(crate) fn adopt_tab(&mut self, tab: crate::tabs::Tab, before: Option<crate::tabs::TabId>) {
        self.state.adopt_tab(tab, before);
    }

    pub(crate) fn tab_count(&self) -> usize {
        self.state.tabs().len()
    }

    pub(crate) fn has_no_tabs(&self) -> bool {
        self.state.is_empty()
    }

    pub(crate) fn open_launcher_if_empty(&mut self, context: &egui::Context) {
        self.state.open_launcher_if_empty(context);
    }

    /// One-shot consumption of a pending cross-window tab move (ADR 0033).
    pub(crate) fn take_tab_move_request(&mut self) -> Option<crate::tabs::TabMoveRequest> {
        self.state.take_tab_move_request()
    }

    /// Stamps a saved profile's last-used time and writes it through, so the
    /// launcher's "Last Used" column and its recently-used ordering survive a
    /// restart.
    ///
    /// Routine failures are silent, but unknown or blocked saves require a
    /// reconciliation notice. This runs after notice rendering in the frame.
    fn record_profile_launch(&mut self, profile_id: &str, context: &egui::Context) {
        let Some(now) = crate::screens::unix_now_seconds() else {
            return;
        };
        let Ok(replacement) = self
            .state
            .configuration()
            .with_profile_last_used(profile_id, now)
        else {
            return;
        };
        match self.configuration_reloader.save_configuration(&replacement) {
            Ok(configuration) => self.state.replace_configuration(configuration),
            Err(crate::configuration_startup::ConfigurationLoadFailure::OutcomeUnknown) => {
                self.report_unknown_configuration_save(false);
                context.request_repaint();
            }
            Err(crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired) => {
                self.report_blocked_configuration_save();
                context.request_repaint();
            }
            Err(crate::configuration_startup::ConfigurationLoadFailure::SaveBusy) => {
                self.report_configuration_notice(crate::configuration_startup::SAVE_BUSY_MESSAGE);
                context.request_repaint();
            }
            Err(_) => {}
        }
    }

    /// Starts the occasional background update check when one is due
    /// (`docs/gui-design.md` "Automatic update checks").
    fn poll_automatic_update_check(&mut self) {
        let Some(now) = crate::screens::unix_now_seconds() else {
            return;
        };
        self.updates.poll_schedule(now);
    }

    /// Writes the update-check bookkeeping through to disk.
    ///
    /// Silent in both directions for the same reason as
    /// [`Self::record_profile_launch`]: the user did not ask for the check,
    /// so neither its success nor a failed write belongs in the status line.
    /// A lost write costs at most one extra check after the next restart.
    fn persist_update_check(&mut self) {
        let Some(outcome) = self.updates.take_unsaved_outcome() else {
            return;
        };
        let Ok(replacement) = self.state.configuration().with_update_check(
            outcome.last_checked_unix_seconds,
            outcome.acknowledged_version,
        ) else {
            return;
        };
        match self.configuration_reloader.save_configuration(&replacement) {
            Ok(configuration) => self.state.replace_configuration(configuration),
            Err(crate::configuration_startup::ConfigurationLoadFailure::OutcomeUnknown) => {
                self.report_unknown_configuration_save(false);
            }
            Err(crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired) => {
                self.report_blocked_configuration_save();
            }
            Err(crate::configuration_startup::ConfigurationLoadFailure::SaveBusy) => {
                self.report_configuration_notice(crate::configuration_startup::SAVE_BUSY_MESSAGE);
            }
            Err(_) => {}
        }
    }

    /// Scrubs any previously saved workspace snapshot from disk after the
    /// "Workspace restore" preference is turned off (`docs/gui-design.md`
    /// "Workspace restore"). Infallible on the in-memory side - clearing a
    /// workspace can never fail validation - so this only reports a status
    /// if the write-through itself fails.
    fn clear_saved_workspace(&mut self) {
        self.apply_configuration_save(
            Ok(self.state.configuration().without_workspace()),
            ConfigurationStartupStatus::WorkspaceSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_workspace,
        );
    }

    /// Writes through the current chip-layout/status-bar preferences
    /// immediately after a toggle or reset. The in-memory `AppState` change
    /// applies regardless of whether the write succeeds
    /// (`docs/gui-design.md` "apply immediately"); a failed write only means
    /// the change will not survive a restart.
    fn persist_interface_settings(&mut self) -> bool {
        self.apply_configuration_save(
            self.state
                .configuration()
                .with_interface_settings(self.current_interface_settings()),
            ConfigurationStartupStatus::InterfaceSettingsSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_interface_settings,
        )
    }

    #[cfg(feature = "javascript-program-dev")]
    fn javascript_program_storage_views(
        &self,
    ) -> Vec<crate::screens::JavaScriptProgramStorageView> {
        let root = crate::javascript_program_storage::application_data_root();
        self.state
            .javascript_program_storage()
            .iter()
            .map(|setting| crate::screens::JavaScriptProgramStorageView {
                setting: setting.clone(),
                bytes: root.as_deref().map_or(0, |root| {
                    crate::javascript_program_storage::program_storage_bytes(root, setting.digest())
                        .unwrap_or(0)
                }),
            })
            .collect()
    }

    #[cfg(not(feature = "javascript-program-dev"))]
    fn javascript_program_storage_views(
        &self,
    ) -> Vec<crate::screens::JavaScriptProgramStorageView> {
        Vec::new()
    }

    fn current_interface_settings(&self) -> InterfaceSettings {
        self.state
            .interface_settings()
            .with_image_memory_budget(self.image_budget.preference())
    }

    fn set_image_memory_budget(
        &mut self,
        budget: festerm_config::ImageMemoryBudgetPreference,
        context: &egui::Context,
    ) {
        self.state
            .dispatch(AppCommand::SetImageMemoryBudget(budget), context);
        self.image_budget.set_preference(budget);
        self.persist_interface_settings();
        crate::markdown_images::wake_image_viewports(context);
    }

    /// Persists the host key currently displayed for `tab` as trusted (ADR
    /// 0020), reading the pending prompt before any dispatch can clear it.
    /// The current in-memory configuration is only replaced after the
    /// atomic file write succeeds, matching [`Self::save_workspace`]'s
    /// commit-only-on-success rule; the SSH-level accept proceeds
    /// regardless, since a save failure only means this host will prompt
    /// again on a future connection rather than being remembered.
    fn persist_known_host_trust(&mut self, tab: TabId) {
        let prompt = if let Some(session) = self.state.session_tab_mut(tab) {
            session.host_key_prompt().cloned()
        } else if let Some(file_manager) = self.state.sftp_file_manager_tab_mut(tab) {
            file_manager.host_key_prompt().cloned()
        } else {
            None
        };
        let Some(prompt) = prompt else {
            return;
        };
        let host = prompt.host().to_owned();
        let port = prompt.port();
        let fingerprint = prompt.sha256_fingerprint().to_owned();
        self.apply_configuration_save(
            self.state
                .configuration()
                .with_known_host_trust(&host, port, &fingerprint),
            ConfigurationStartupStatus::KnownHostTrustSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_known_host_trust,
        );
    }

    /// Creates or edits a profile from the Profiles surface (both are the
    /// same upsert-by-identifier write, `docs/gui-design.md` "Profile
    /// editing"). The in-memory configuration only changes after the atomic
    /// file write succeeds, matching every other automatic-save path here.
    fn save_dev_tunnel_profile(
        &mut self,
        tab_id: crate::tabs::TabId,
        request: egui::Id,
        profile: festerm_config::Profile,
        context: &egui::Context,
    ) -> bool {
        let saved = self.save_profile(profile);
        let outcome = if saved {
            Ok(())
        } else {
            Err(self.configuration_status.settings_message().to_owned())
        };
        screens::report_dev_tunnel_save_outcome(context, tab_id, request, outcome);
        saved
    }

    fn save_profile(&mut self, profile: festerm_config::Profile) -> bool {
        #[cfg(feature = "experimental-dev-tunnels")]
        let previous = self
            .state
            .configuration()
            .profile(profile.identifier())
            .cloned();
        let saved = self.apply_configuration_save(
            self.state.configuration().with_profile(profile),
            ConfigurationStartupStatus::ProfileSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_profile,
        );
        #[cfg(feature = "experimental-dev-tunnels")]
        if saved {
            self.retire_native_tunnel_credentials(previous.as_ref());
        }
        saved
    }

    fn apply_host_recipe_command(
        &mut self,
        command: festerm_config::host_recipes::MetadataCommand,
    ) {
        use festerm_config::host_recipes::{MetadataOutcome, RecipeError};
        self.host_recipe_outcome = None;
        self.secure_storage_feedback = None;
        let (candidate, outcome) =
            match self.state.configuration().with_host_recipe_command(command) {
                Ok(result) => result,
                Err(error) => {
                    let error = match error.kind() {
                        festerm_config::ConfigErrorKind::HostRecipe(error) => error,
                        _ => RecipeError::Invalid,
                    };
                    self.configuration_status =
                        ConfigurationStartupStatus::HostRecipeCommandFailure(error);
                    return;
                }
            };
        if matches!(outcome, MetadataOutcome::Exported(_)) {
            self.configuration_status = ConfigurationStartupStatus::HostRecipeExported;
            self.host_recipe_outcome = Some(outcome);
            return;
        }
        if self.apply_configuration_save(
            Ok(candidate),
            ConfigurationStartupStatus::HostRecipeSaveFailure,
            crate::configuration_startup::ConfigurationReloader::save_host_recipes,
        ) {
            self.host_recipe_outcome = Some(outcome);
        }
        if matches!(
            self.host_recipe_outcome,
            Some(MetadataOutcome::Saved(_) | MetadataOutcome::Deleted(_))
        ) {
            self.secure_storage_feedback = Some(
                "Public recipe metadata saved locally. No connection or remote session was changed.",
            );
        }
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn apply_host_recipe_editor_command(
        &mut self,
        tab_id: TabId,
        request: egui::Id,
        command: festerm_config::host_recipes::MetadataCommand,
        context: &egui::Context,
    ) {
        if !screens::host_recipe_request_is_current(context, tab_id, request) {
            return;
        }
        self.apply_host_recipe_command(command);
        let outcome = self
            .host_recipe_outcome
            .clone()
            .ok_or(self.configuration_status.settings_message());
        screens::report_host_recipe_outcome(context, tab_id, request, outcome);
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    pub(crate) fn import_public_tunnel_profile(
        &mut self,
        import: crate::tunnel_profile_import::PublicProfileImport,
    ) {
        let mut persisted = None;
        let result = self
            .configuration_reloader
            .tunnel_import_directory()
            .map_err(|_| {
                crate::tunnel_profile_import::ImportSaveError::Failed(
                    "The imported profile could not be saved. Configuration location unavailable.",
                )
            })
            .and_then(|directory| {
                import.save(self.state.configuration(), &directory, |replacement| {
                    self.configuration_reloader
                        .save_configuration(replacement)
                        .map(|configuration| persisted = Some(configuration))
                })
            })
            .map(|_| persisted.expect("successful import persisted its configuration"));
        self.finish_public_tunnel_import(result);
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    pub(crate) fn finish_public_tunnel_import(
        &mut self,
        result: Result<Configuration, crate::tunnel_profile_import::ImportSaveError>,
    ) {
        match result {
            Ok(configuration) => {
                self.state.replace_configuration(configuration);
                self.configuration_status = ConfigurationStartupStatus::ProfileSaved;
                self.secure_storage_feedback = Some("Public profile saved. Authenticate separately in Advanced with a scoped connect token; import did not connect or sign in.");
            }
            Err(crate::tunnel_profile_import::ImportSaveError::OutcomeUnknown) => {
                self.configuration_status = ConfigurationStartupStatus::ProfileSaveFailure(
                    crate::configuration_startup::ConfigurationLoadFailure::OutcomeUnknown,
                );
                self.report_unknown_configuration_save(true);
            }
            Err(crate::tunnel_profile_import::ImportSaveError::Blocked(failure)) => {
                self.configuration_status = ConfigurationStartupStatus::ProfileSaveFailure(failure);
                if failure == crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired {
                    self.report_blocked_configuration_save();
                }
                self.publish_shared_notice(SecretCleanupNotice::ImportRetained);
            }
            Err(crate::tunnel_profile_import::ImportSaveError::CleanupFailed) => {
                self.publish_shared_notice(SecretCleanupNotice::ImportCleanupFailed);
            }
            Err(crate::tunnel_profile_import::ImportSaveError::Failed(message)) => {
                self.secure_storage_feedback = Some(message);
            }
        }
    }

    /// Deletes a profile the user has already confirmed in the Profiles
    /// surface. `Configuration::without_profile` itself rejects deletion of
    /// a profile still referenced by a saved workspace tab, surfacing that
    /// as an ordinary save failure rather than silently orphaning the tab.
    fn delete_profile(&mut self, identifier: &str, _context: &egui::Context) {
        #[cfg(feature = "experimental-dev-tunnels")]
        if self.handle_pending_profile_deletion(identifier, _context) {
            return;
        }
        self.delete_profile_now(identifier);
    }

    fn delete_profile_now(&mut self, identifier: &str) {
        #[cfg(feature = "experimental-dev-tunnels")]
        let previous = self.state.configuration().profile(identifier).cloned();
        let deleted = self.apply_configuration_save(
            self.state.configuration().without_profile(identifier),
            ConfigurationStartupStatus::ProfileDeleteFailure,
            crate::configuration_startup::ConfigurationReloader::delete_profile,
        );
        #[cfg(feature = "experimental-dev-tunnels")]
        if deleted {
            self.retire_native_tunnel_credentials(previous.as_ref());
        }
        let _ = deleted;
    }

    /// Reorders a saved profile after a drag-to-reorder gesture on the
    /// Profiles surface (`Configuration::with_reordered_profiles`); the
    /// Launcher's own profile ordering reflects this immediately since both
    /// surfaces read the same persisted `Configuration::profiles` order.
    fn reorder_profiles(&mut self, moved: &str, before: Option<&str>) {
        self.apply_configuration_save(
            self.state
                .configuration()
                .with_reordered_profiles(moved, before),
            ConfigurationStartupStatus::ProfilesReorderFailure,
            crate::configuration_startup::ConfigurationReloader::reorder_profiles,
        );
    }

    /// Applies the reset-all-settings policy shared by every invocation surface
    /// (today the Settings Reset card): nothing to confirm when settings
    /// already equal defaults, otherwise a destructive-adjacent confirmation
    /// (`docs/gui-action-graph.md` SET-02).
    fn request_reset_all_settings(&mut self, context: &egui::Context) {
        if self.current_interface_settings() == InterfaceSettings::DEFAULT {
            self.state.dispatch(AppCommand::ResetAllSettings, context);
            let before = self.reset_automation_preferences(context);
            if before.mcp || before.javascript || self.automation_preference_retry_available() {
                self.persist_reset_automation_preferences(before);
            }
            self.image_budget
                .set_preference(InterfaceSettings::DEFAULT.image_memory_budget());
            return;
        }
        self.palette.close();
        self.overlays.pending_settings_reset = Some(PendingSettingsResetConfirmation {
            cancel_focus_requested: false,
        });
    }

    fn reinstall_terminal_font(&mut self, context: &egui::Context) {
        if let Some(ready) = self
            .font_downloads
            .update(self.state.terminal_font(), context)
        {
            match ready {
                crate::font_downloads::ReadyFont::Default => {
                    festerm_ui_egui::reconcile_terminal_font_preference(
                        context,
                        terminal_font_family(self.state.terminal_font()),
                    );
                }
                crate::font_downloads::ReadyFont::Optional(family, faces) => {
                    let family = terminal_font_family(family);
                    if festerm_ui_egui::terminal_font_family_is_desired(context, family) {
                        if let Err(error) =
                            festerm_ui_egui::install_terminal_font_faces(context, family, faces)
                        {
                            self.font_downloads.installation_failed(error);
                        }
                    } else {
                        self.font_downloads.installation_superseded();
                    }
                }
            }
            context.request_repaint();
        }
        if let Some((family, generation)) = festerm_ui_egui::terminal_font_installation(context) {
            if self.effective_terminal_font != family || self.terminal_font_generation != generation
            {
                self.effective_terminal_font = family;
                self.terminal_font_generation = generation;
                self.apply_terminal_font_policy();
            }
        }
    }

    fn terminal_font_set(&self) -> TerminalFontSet {
        TerminalFontSet::new(
            self.effective_terminal_font,
            self.state.terminal_ligatures(),
            self.terminal_font_generation,
        )
        .with_color_emoji(
            self.state.emoji_presentation() == EmojiPresentationPreference::Color
                || self
                    .native_smoke
                    .as_ref()
                    .is_some_and(NativeWindowSmoke::requires_color_emoji),
        )
    }

    fn terminal_font_download_status(&self) -> Option<String> {
        let desired = self.state.terminal_font();
        if desired != TerminalFontPreference::JetBrainsMono
            && self.effective_terminal_font == terminal_font_family(desired)
        {
            Some(format!(
                "{} is downloaded and verified; available offline.",
                crate::font_downloads::family_label(desired)
            ))
        } else {
            self.font_downloads.status()
        }
    }

    fn terminal_font_download_failed(&self) -> bool {
        self.effective_terminal_font != terminal_font_family(self.state.terminal_font())
            && self.font_downloads.failed()
    }

    fn save_profile_with_credential(
        &mut self,
        profile: festerm_config::Profile,
        credential: crate::tabs::ProfileCredentialToStore,
        context: &egui::Context,
    ) {
        let profile_id = profile.identifier().to_owned();
        if !self.save_profile(profile) {
            return;
        }
        match credential {
            crate::tabs::ProfileCredentialToStore::Password(password) => self
                .store_password_for_profile(
                    profile_id,
                    password,
                    festerm_ssh::SshSessionOptions::new(),
                    None,
                    context,
                ),
            crate::tabs::ProfileCredentialToStore::PrivateKey(private_key) => self
                .store_private_key_for_profile(
                    profile_id,
                    private_key,
                    festerm_ssh::SshSessionOptions::new(),
                    None,
                    context,
                ),
        }
    }

    fn apply_terminal_font_policy(&mut self) {
        let font_set = self.terminal_font_set();
        self.state.apply_terminal_font_set(font_set);
    }

    fn native_store_available(&self) -> bool {
        self.secret_store.is_ok()
    }

    fn secure_storage_status_message(&self) -> Option<&'static str> {
        self.secure_storage_feedback.or_else(|| {
            self.secret_store
                .as_ref()
                .err()
                .copied()
                .map(secret_store_message)
        })
    }

    fn start_stored_password_profile(&mut self, profile_id: String, context: &egui::Context) {
        // Derive a manual-recovery strategy from the saved profile's
        // durable-session configuration (ADR 0018), so clicking a saved
        // profile's "use stored password" action attaches/creates its
        // configured tmux/screen session instead of always opening a plain
        // shell.
        let strategy = self
            .state
            .configuration()
            .profile(&profile_id)
            .and_then(Profile::as_ssh)
            .and_then(|profile| profile.session_strategy().ok())
            .unwrap_or(festerm_ssh::SessionStrategy::PlainShell);
        let options = festerm_ssh::SshSessionOptions::manual_recovery(strategy);
        let options = self
            .state
            .configuration()
            .profile(&profile_id)
            .and_then(Profile::as_ssh)
            .map(|profile| options.with_profile_port_forwards(profile.port_forwards().iter()));
        let options = match options {
            Some(Ok(options)) => options,
            Some(Err(festerm_ssh::SshPortForwardConfigurationError::InventoryLimit)) => {
                self.secure_storage_feedback =
                    Some(crate::tabs::SAVED_SSH_PROFILE_FORWARD_LIMIT_MESSAGE);
                return;
            }
            Some(Err(_)) | None => {
                self.secure_storage_feedback =
                    Some("This saved SSH profile has invalid port-forward settings.");
                return;
            }
        };
        self.start_stored_password_profile_with_options(profile_id, options, None, context);
    }

    /// Resolves whether a saved SSH profile has a stored native-secret
    /// credential and starts it accordingly: with one, exactly like
    /// `StartStoredPasswordSshProfile` (needs the composition root's secret
    /// store); without one, `AppState::start_configured_ssh_profile_interactive`
    /// handles the whole launch itself (openssh-style in-terminal prompt),
    /// no composition-root resource required.
    fn start_configured_ssh_profile(&mut self, profile_id: String, context: &egui::Context) {
        let has_credential = self
            .state
            .configuration()
            .profile(&profile_id)
            .and_then(Profile::as_ssh)
            .is_some_and(|profile| profile.credential_reference().is_some());
        let asks_for_source = self
            .state
            .configuration()
            .profile(&profile_id)
            .and_then(Profile::as_ssh)
            .is_some_and(|profile| {
                profile.local_bind_policy() == festerm_config::LocalBindPolicy::Ask
            });
        if asks_for_source {
            self.state
                .open_ssh_profile_authentication(&profile_id, context);
            return;
        }
        if has_credential {
            self.start_stored_password_profile(profile_id, context);
        } else {
            if let Err(error) = self
                .state
                .start_configured_ssh_profile_interactive(&profile_id, context)
            {
                self.overlays.transient_notice =
                    Some((error.to_string(), Instant::now() + Duration::from_secs(5)));
                context.request_repaint();
            }
        }
    }

    fn start_configured_sftp_profile(&mut self, profile_id: String, context: &egui::Context) {
        let Some(profile) = self
            .state
            .configuration()
            .profile(&profile_id)
            .and_then(Profile::as_ssh)
        else {
            return;
        };
        if profile.local_bind_policy() == festerm_config::LocalBindPolicy::Ask {
            if profile.sftp_gui_mode() {
                self.state.dispatch(
                    AppCommand::OpenConfiguredSftpFileManagerProfile { profile_id },
                    context,
                );
            } else {
                self.state
                    .open_sftp_profile_authentication(&profile_id, context);
            }
            return;
        }
        if profile.sftp_gui_mode() {
            self.state.dispatch(
                AppCommand::OpenConfiguredSftpFileManagerProfile { profile_id },
                context,
            );
            return;
        }
        let has_credential = profile.credential_reference().is_some();
        if has_credential {
            self.start_stored_sftp_profile(profile_id, None, context);
        } else {
            self.state
                .start_configured_sftp_profile_interactive(&profile_id, context);
        }
    }

    fn start_stored_password_profile_with_options(
        &mut self,
        profile_id: String,
        options: festerm_ssh::SshSessionOptions,
        local_bind: Option<crate::local_bind::ResolvedLocalBind>,
        context: &egui::Context,
    ) {
        let Ok(store) = self.secret_store.as_ref() else {
            self.secure_storage_feedback = self
                .secret_store
                .as_ref()
                .err()
                .copied()
                .map(secret_store_message);
            return;
        };
        if !self.state.start_stored_password_ssh_profile(
            &profile_id,
            Arc::clone(store),
            options,
            local_bind,
            context,
        ) {
            self.secure_storage_feedback =
                Some("This saved SSH profile has no stored password. Enter and remember a password first.");
        }
    }

    fn start_stored_sftp_profile(
        &mut self,
        profile_id: String,
        local_bind: Option<crate::local_bind::ResolvedLocalBind>,
        context: &egui::Context,
    ) {
        let Ok(store) = self.secret_store.as_ref() else {
            self.secure_storage_feedback = self
                .secret_store
                .as_ref()
                .err()
                .copied()
                .map(secret_store_message);
            return;
        };
        if !self.state.start_stored_password_sftp_profile(
            &profile_id,
            Arc::clone(store),
            local_bind,
            context,
        ) {
            self.secure_storage_feedback =
                Some("This saved SFTP destination has no stored password. Enter and remember a password first.");
        }
    }

    fn dispatch_powershell_action(
        &mut self,
        tab_id: TabId,
        action: crate::powershell::PowerShellAction,
        context: &egui::Context,
    ) {
        if self.powershell_shutdown_started.is_some() {
            self.overlays.transient_notice = Some((
                "PowerShell actions are disabled while the window is shutting down.".to_owned(),
                Instant::now() + Duration::from_secs(3),
            ));
            return;
        }
        if matches!(action, crate::powershell::PowerShellAction::Connect)
            && self.state.background_worker_count() >= 32
        {
            self.overlays.transient_notice = Some((
                "PowerShell worker limit reached. Wait for closing sessions to finish.".to_owned(),
                Instant::now() + Duration::from_secs(3),
            ));
            return;
        }
        if self.state.active() != tab_id {
            self.overlays.transient_notice = Some((
                "PowerShell action cancelled because its active tab changed.".to_owned(),
                Instant::now() + Duration::from_secs(3),
            ));
            return;
        }
        let current_profile = if matches!(action, crate::powershell::PowerShellAction::Connect) {
            let TabContent::PowerShell(tab) = &self.state.active_tab().content else {
                self.overlays.transient_notice = Some((
                    "PowerShell action cancelled because its session is no longer available."
                        .to_owned(),
                    Instant::now() + Duration::from_secs(3),
                ));
                return;
            };
            let profile = self
                .state
                .configuration()
                .profiles()
                .iter()
                .find(|profile| profile.identifier() == tab.profile_identifier())
                .and_then(festerm_config::Profile::as_powershell)
                .cloned();
            if profile.is_none() {
                self.overlays.transient_notice = Some((
                    "PowerShell profile was removed or changed type. Open an existing profile to connect.".to_owned(),
                    Instant::now() + Duration::from_secs(3),
                ));
                return;
            }
            profile
        } else {
            None
        };
        if let TabContent::PowerShell(tab) = &mut self.state.active_tab_mut().content {
            if let Some(profile) = current_profile {
                tab.refresh_profile(&profile);
            }
            tab.dispatch(
                action,
                self.secret_store.as_ref().map_err(|error| *error),
                context,
            );
        } else {
            self.overlays.transient_notice = Some((
                "PowerShell action cancelled because its session is no longer available."
                    .to_owned(),
                Instant::now() + Duration::from_secs(3),
            ));
        }
    }

    fn auxiliary_action_allowed(&mut self, tab_id: TabId, starts_worker: bool) -> bool {
        let rejection = if self.powershell_shutdown_started.is_some() {
            Some("Connection actions are disabled while this window is shutting down.")
        } else if self.state.active() != tab_id {
            Some("Connection action cancelled because its active tab changed.")
        } else if starts_worker && self.state.background_worker_count() >= 32 {
            Some("Background worker limit reached. Wait for closing operations to finish.")
        } else {
            None
        };
        if let Some(message) = rejection {
            self.overlays.transient_notice =
                Some((message.to_owned(), Instant::now() + Duration::from_secs(3)));
            false
        } else {
            true
        }
    }

    fn start_stored_sftp_file_manager_target(
        &mut self,
        target: crate::sftp_file_manager::SftpFileManagerLaunchTarget,
        context: &egui::Context,
    ) {
        let Ok(store) = self.secret_store.as_ref() else {
            self.secure_storage_feedback = self
                .secret_store
                .as_ref()
                .err()
                .copied()
                .map(secret_store_message);
            return;
        };
        if !self
            .state
            .start_stored_sftp_file_manager_target(target, Arc::clone(store), context)
        {
            self.secure_storage_feedback =
                Some("The stored SFTP credential is unavailable or its destination changed. Review the profile and try again.");
        }
    }

    fn store_password_for_profile(
        &mut self,
        profile_id: String,
        password: crate::tabs::PasswordToStore,
        _options: festerm_ssh::SshSessionOptions,
        launch_after_store: Option<StoredCredentialLaunch>,
        context: &egui::Context,
    ) {
        self.store_credential_for_profile(
            profile_id,
            festerm_config::CredentialKind::Password,
            move || password.into_secret_bytes(),
            launch_after_store,
            context,
        );
    }

    fn store_private_key_for_profile(
        &mut self,
        profile_id: String,
        private_key: crate::tabs::PrivateKeyToStore,
        _options: festerm_ssh::SshSessionOptions,
        launch_after_store: Option<StoredCredentialLaunch>,
        context: &egui::Context,
    ) {
        self.store_credential_for_profile(
            profile_id,
            festerm_config::CredentialKind::PrivateKey,
            move || private_key.into_secret_bytes(),
            launch_after_store,
            context,
        );
    }

    /// Shared background-worker storage path for profile passwords,
    /// private keys, and Dev Tunnel connect tokens: the secret is converted to
    /// [`SecretBytes`] only inside the spawned worker thread and never
    /// touches the UI thread, mirroring the existing password-only
    /// implementation this replaces.
    fn store_credential_for_profile(
        &mut self,
        profile_id: String,
        credential_kind: festerm_config::CredentialKind,
        make_secret: impl FnOnce() -> festerm_secret_store::SecretBytes + Send + 'static,
        launch_after_store: Option<StoredCredentialLaunch>,
        context: &egui::Context,
    ) {
        let Some(expected_profile) = self.state.configuration().profile(&profile_id).cloned()
        else {
            return;
        };
        let Ok(store) = self.secret_store.as_ref() else {
            self.secure_storage_feedback = self
                .secret_store
                .as_ref()
                .err()
                .copied()
                .map(secret_store_message);
            return;
        };
        if self.overlays.pending_password_store.is_some() {
            self.secure_storage_feedback =
                Some("A saved profile credential update is already in progress. Please wait.");
            return;
        }
        if expected_profile.as_ssh().is_none()
            && ((expected_profile.as_powershell().is_none()
                && expected_profile.as_dev_tunnel().is_none())
                || credential_kind != festerm_config::CredentialKind::Password)
        {
            self.secure_storage_feedback =
                Some("This profile does not support that stored credential type.");
            return;
        }
        let store = Arc::clone(store);
        let worker_store = Arc::clone(&store);
        let cleanup_failure = self.configuration_reloader.secret_cleanup_failure();
        let worker_context = context.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        match thread::Builder::new()
            .name("festerm-store-profile-credential".to_owned())
            .spawn(move || {
                let secret = make_secret();
                let result = worker_store.put(&secret).map(|reference| {
                    PendingSecret::new(
                        reference,
                        worker_store,
                        cleanup_failure,
                        SecretCleanupNotice::ProfilePending,
                        worker_context.clone(),
                    )
                });
                let _ = sender.send(result);
                worker_context.request_repaint_of(egui::ViewportId::ROOT);
            }) {
            Ok(_) => {
                self.overlays.pending_password_store = Some(PendingPasswordStore {
                    expected_profile,
                    receiver,
                    profile_id,
                    store,
                    launch_after_store,
                    credential_kind,
                    launch_tab: self.state.active(),
                    launch_epoch: self.state.input_ownership_epoch(),
                });
                self.secure_storage_feedback =
                    Some("Saving profile credential in native secure storage…");
                context.request_repaint();
            }
            Err(_) => {
                self.secure_storage_feedback = Some(
                    "Native secure storage could not start a credential-save worker. Try again.",
                );
            }
        }
    }

    fn process_pending_password_store(&mut self, context: &egui::Context) {
        let Some(pending) = self.overlays.pending_password_store.take() else {
            return;
        };
        match pending.receiver.try_recv() {
            Ok(Ok(secret)) => {
                let reference = secret.release();
                if self.state.configuration().profile(&pending.profile_id)
                    != Some(&pending.expected_profile)
                {
                    match pending.store.delete(&reference) {
                        Ok(_) => self.secure_storage_feedback = Some("Profile changed while its credential was being saved. No binding was changed; retry explicitly."),
                        Err(_) => self.report_secret_cleanup_failure(SecretCleanupNotice::ProfileChanged, context),
                    }
                    return;
                }
                let launch_still_current = self.state.active() == pending.launch_tab
                    && self.state.input_ownership_epoch() == pending.launch_epoch
                    && match &self.state.active_tab().content {
                        TabContent::Launcher => true,
                        TabContent::SshAuthenticationRequired(tab) => {
                            tab.profile.identifier() == pending.profile_id
                        }
                        TabContent::SftpAuthenticationRequired(tab) => {
                            tab.profile.identifier() == pending.profile_id
                        }
                        _ => false,
                    };
                let previous_reference = self
                    .state
                    .configuration()
                    .profile(&pending.profile_id)
                    .and_then(festerm_config::Profile::credential_reference)
                    .map(festerm_secret_store::SecretReference::duplicate_for_transport);
                let replacement = if pending.expected_profile.as_dev_tunnel().is_some() {
                    self.state.configuration().with_tunnel_connect_credential(
                        &pending.profile_id,
                        reference.duplicate_for_transport(),
                    )
                } else if pending.expected_profile.as_powershell().is_some() {
                    self.state.configuration().with_powershell_credential(
                        &pending.profile_id,
                        reference.duplicate_for_transport(),
                    )
                } else {
                    self.state.configuration().with_ssh_credential(
                        &pending.profile_id,
                        reference.duplicate_for_transport(),
                        pending.credential_kind,
                    )
                };
                let saved = replacement
                    .map_err(|_| crate::configuration_startup::ConfigurationLoadFailure::Invalid)
                    .and_then(|configuration| {
                        self.configuration_reloader
                            .save_configuration(&configuration)
                    });
                if let Ok(configuration) = saved {
                    self.pending_configuration_broadcast = Some(configuration.clone());
                    self.state.replace_configuration(configuration);
                    self.configuration_status = ConfigurationStartupStatus::PasswordCredentialSaved;
                    self.secure_storage_feedback = match previous_reference {
                        Some(previous) => match pending.store.delete(&previous) {
                            Ok(_) => Some("Profile credential saved in native secure storage."),
                            Err(_) => {
                                self.report_secret_cleanup_failure(
                                    SecretCleanupNotice::ProfilePrevious,
                                    context,
                                );
                                Some(SecretCleanupNotice::ProfilePrevious.message())
                            }
                        },
                        None => Some("Profile credential saved in native secure storage."),
                    };
                    if let Some(launch) = pending.launch_after_store {
                        if !launch_still_current {
                            self.secure_storage_feedback = Some(
                                "Credential saved. The pending connection was cancelled because its setup context changed.",
                            );
                            return;
                        }
                        match launch {
                            StoredCredentialLaunch::Ssh {
                                options,
                                local_bind,
                            } => {
                                self.start_stored_password_profile_with_options(
                                    pending.profile_id,
                                    options,
                                    Some(local_bind),
                                    context,
                                );
                            }
                            StoredCredentialLaunch::Sftp { local_bind } => {
                                self.start_stored_sftp_profile(
                                    pending.profile_id,
                                    Some(local_bind),
                                    context,
                                );
                            }
                        }
                    }
                } else if let Err(failure) = saved {
                    self.configuration_status =
                        ConfigurationStartupStatus::PasswordCredentialSaveFailure(failure);
                    self.secure_storage_feedback = if failure
                        == crate::configuration_startup::ConfigurationLoadFailure::OutcomeUnknown
                    {
                        self.report_unknown_configuration_save(true);
                        Some(crate::configuration_startup::UNKNOWN_RESOURCE_SAVE_MESSAGE)
                    } else if matches!(
                        failure,
                        crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired
                            | crate::configuration_startup::ConfigurationLoadFailure::SaveBusy
                    ) {
                        if failure == crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired {
                            self.report_blocked_configuration_save();
                        }
                        self.publish_shared_notice(SecretCleanupNotice::ProfileRetained);
                        Some(SecretCleanupNotice::ProfileRetained.message())
                    } else {
                        let cleanup = pending.store.delete(&reference);
                        match cleanup {
                                Ok(_) => Some(
                                    "Profile credential was not linked because configuration could not be saved; the new native secret was removed.",
                                ),
                                Err(_) => {
                                    self.report_secret_cleanup_failure(SecretCleanupNotice::ProfileSaveFailed, context);
                                    Some(SecretCleanupNotice::ProfileSaveFailed.message())
                                }
                        }
                    };
                }
            }
            Ok(Err(error)) => {
                self.secure_storage_feedback = Some(secret_store_message(error));
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.overlays.pending_password_store = Some(pending);
                context.request_repaint_after(Duration::from_millis(20));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.secure_storage_feedback =
                    Some("Native secure storage did not complete the profile credential save. Try again.");
            }
        }
    }

    fn update_window_title(&mut self, context: &egui::Context) {
        let title = if self.safe_mode {
            format!("{} — Safe Mode", Self::window_title())
        } else {
            Self::window_title()
        };
        if self.window_title != title {
            context.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    fn window_title() -> String {
        APPLICATION_TITLE.to_owned()
    }

    /// Reduces a terminal-provided OSC title to just its final path
    /// component for the chip row's secondary text, so a chip shows
    /// `cmd.exe` rather than `C:\WINDOWS\system32\cmd.exe`
    /// (`docs/gui-design.md` "Identity precedence": the stable label leads,
    /// and secondary terminal metadata should stay compact rather than
    /// forcing the chip to grow to fit a full path). Falls back to the
    /// original string when it has no path-like structure to extract a
    /// final component from.
    fn display_secondary(terminal_title: &str) -> String {
        std::path::Path::new(terminal_title)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| terminal_title.to_owned())
    }

    /// Runs a liveness probe across every open SSH session once, if the wake
    /// monitor's OS thread signaled a resume since the previous frame. Runs
    /// on the main thread deliberately: `AppState`'s tabs are not safe to
    /// reach from the monitor's own background thread.
    fn check_wake_monitor_signal(&mut self) {
        if self.wake_requested.swap(false, Ordering::AcqRel) {
            self.state.request_liveness_check_on_all_sessions();
        }
    }

    /// Drains every open session's bounded backend queues, independent of
    /// which tab is active: each session chip represents "a persistent
    /// object with its own identity and state" (`docs/gui-design.md`) that
    /// must keep making progress while another tab is focused.
    fn pump_all_sessions(&mut self, context: &egui::Context) {
        self.pump_all_sessions_with_clock(
            context,
            crate::session_controller::GLOBAL_INGEST_TIME_BUDGET,
            Instant::now,
        );
    }

    fn pump_all_sessions_with_clock(
        &mut self,
        context: &egui::Context,
        time_budget: Duration,
        mut now: impl FnMut() -> Instant,
    ) {
        let mut needs_repaint = false;
        let active = self.state.active();
        let scrollback_limit = self.state.scrollback_limit();
        self.state.drain_background_tabs(context);
        let session_ids: Vec<_> = self
            .state
            .session_tabs_with_id_mut()
            .map(|(id, _)| id)
            .collect();
        for id in session_ids.iter().copied() {
            let Some(session) = self.state.session_tab_mut(id) else {
                continue;
            };
            session.output_ingest_deferred = true;
            if session.adopt_recovered_terminal() {
                session.controller.record_local_observation_change();
                session.apply_frontend_terminal_configuration(scrollback_limit);
                session.complete_recording_auto_enrollment();
                needs_repaint = true;
            }
        }

        if !session_ids.is_empty() {
            let started = now();
            let deadline = started + time_budget;
            let mut next_index = self
                .last_session_pump
                .and_then(|last| session_ids.iter().position(|id| *id == last))
                .map_or(0, |last_index| (last_index + 1) % session_ids.len());
            let mut pending = session_ids.clone();
            pending.rotate_left(next_index);
            let mut ingested_bytes = 0usize;
            while !pending.is_empty()
                && ingested_bytes < crate::session_controller::MAX_INGEST_BYTES_PER_UPDATE
            {
                let mut next_pending = Vec::new();
                let mut deadline_reached = false;
                for id in pending {
                    let remaining_time = deadline.saturating_duration_since(now());
                    if remaining_time.is_zero() {
                        deadline_reached = true;
                        needs_repaint = true;
                        break;
                    }
                    let Some(session) = self.state.session_tab_mut(id) else {
                        continue;
                    };
                    let result = session.pump_session_events_with_slice();
                    session.output_ingest_deferred = result.hit_limit;
                    ingested_bytes = ingested_bytes.saturating_add(result.ingested_bytes);
                    self.last_session_pump = Some(id);
                    if result.hit_limit {
                        next_pending.push(id);
                        needs_repaint = true;
                    }
                    if result.output_received && id != active {
                        session.has_new_output_since_active = true;
                    }
                    if ingested_bytes >= crate::session_controller::MAX_INGEST_BYTES_PER_UPDATE {
                        deadline_reached = true;
                        needs_repaint = true;
                        break;
                    }
                }
                if deadline_reached || next_pending.is_empty() {
                    break;
                }
                next_index = self
                    .last_session_pump
                    .and_then(|last| session_ids.iter().position(|id| *id == last))
                    .map_or(0, |last_index| (last_index + 1) % session_ids.len());
                pending = session_ids
                    .iter()
                    .cycle()
                    .skip(next_index)
                    .take(session_ids.len())
                    .copied()
                    .filter(|id| next_pending.contains(id))
                    .collect();
            }
        }

        for (_, session) in self.state.session_tabs_with_id_mut() {
            session
                .controller
                .forward_terminal_replies(&mut session.terminal);
            session.controller.flush_pending_writes();
            session.controller.flush_pending_resize();
            if let Some(delay) = session.controller.next_resize_repaint_delay() {
                context.request_repaint_after(delay);
            }
            if let Some(delay) = session.controller.next_output_backlog_repaint_delay() {
                context.request_repaint_after(delay);
            }
        }
        if needs_repaint {
            context.request_repaint();
        }
        self.show_active_eviction_notice_if_needed(context);
    }

    /// M9 eviction notice: the first time the *active* tab's retained
    /// scrollback discards a logical line to stay within its memory bound,
    /// surface a one-shot transient notice so the user learns why history
    /// they scroll back to may stop short, instead of silently truncating
    /// with no visible signal. Latched per tab (`eviction_notice_shown`) so
    /// a sustained-output workload that keeps evicting doesn't repaint a
    /// notice every frame. Deliberately scoped to the active tab only:
    /// background tabs evicting quietly should not steal the single shared
    /// transient-notice slot from whatever the user is looking at.
    fn show_active_eviction_notice_if_needed(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        if session.eviction_notice_shown {
            return;
        }
        if session.terminal.scrollback_stats().evicted_lines() == 0 {
            return;
        }
        session.eviction_notice_shown = true;
        self.overlays.transient_notice = Some((
            "Scrollback limit reached — oldest history discarded".to_owned(),
            Instant::now() + Duration::from_millis(2_500),
        ));
        context.request_repaint();
    }

    fn tab_id_for_chip(&self, chip_id: ChipId) -> Option<TabId> {
        self.state.pane_view_for_chip(chip_id.0).or_else(|| {
            self.state
                .tabs()
                .iter()
                .find(|tab| tab.id.chip_id() == chip_id.0)
                .map(|tab| tab.id)
        })
    }

    /// Translates chrome gestures into `AppCommand`s and dispatches them
    /// through the single command-handling path
    /// (`docs/application-command-model.md`).
    fn dispatch_chrome_actions(&mut self, actions: Vec<ChromeAction>, context: &egui::Context) {
        for action in actions {
            match action {
                ChromeAction::FocusPane(chip_id) => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        self.state.dispatch(AppCommand::ActivateTab(id), context);
                        if let Some(session) = self.state.session_tab_mut(id) {
                            session.view.request_focus_on_next_frame();
                        }
                    }
                }
                ChromeAction::PaneLayout(chip_id) => {
                    self.pane_layout_menu = self.tab_id_for_chip(chip_id);
                }
                ChromeAction::NewTab => self.state.dispatch(AppCommand::OpenLauncher, context),
                ChromeAction::NewTextDocument => {
                    self.state.dispatch(AppCommand::NewTextDocument, context)
                }
                ChromeAction::NewJavaScriptWorkflowDraft => self
                    .state
                    .dispatch(AppCommand::NewJavaScriptWorkflowDraft, context),
                ChromeAction::OpenMarkdownFile => self.open_markdown_file_picker(context),
                ChromeAction::OpenJavaScriptWorkflowEditorPicker => self
                    .dispatch_authoring_command(
                        AppCommand::OpenJavaScriptWorkflowEditorPicker,
                        context,
                    ),
                ChromeAction::OpenSettings => {
                    self.state.dispatch(AppCommand::OpenSettings, context)
                }
                ChromeAction::OpenRecording => {
                    self.dispatch_recording_command(AppCommand::OpenRecording);
                }
                ChromeAction::OpenProfiles => {
                    self.state.dispatch(AppCommand::OpenProfiles, context)
                }
                ChromeAction::ToggleInspector => self.toggle_inspector_from_current_focus(context),
                ChromeAction::OpenAbout => {
                    // Opening About is the user seeing the news; the badge
                    // has done its job and must not nag about this version
                    // again.
                    self.updates.acknowledge_available_version();
                    self.overlays.about_open = true;
                    self.overlays.about_licenses_open = false;
                    context.request_repaint();
                }
                ChromeAction::TogglePalette => self.palette.toggle(),
                ChromeAction::Activate(chip_id) => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        let id = self.state.grouped_view_for_chip(id);
                        self.state.dispatch(AppCommand::ActivateTab(id), context);
                        if self.state.inspector_open() {
                            self.inspector_restore_focus = None;
                        }
                        // Re-claim keyboard focus for the now-active
                        // session's terminal (`TerminalView::
                        // request_focus_on_next_frame`): selecting a chip
                        // otherwise left focus on the chrome row until the
                        // user clicked inside the terminal themselves.
                        if let Some(tab) = self.state.session_tab_mut(id) {
                            tab.view.request_focus_on_next_frame();
                        }
                    }
                }
                ChromeAction::Close(chip_id) => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        if let Some(plan) = self.state.pane_close_plan(id) {
                            self.pane_close = Some((plan, Vec::new()));
                        } else {
                            self.request_close_tab(id, context);
                        }
                    }
                }
                ChromeAction::Reorder { moved, before } => {
                    let Some(moved) = self.tab_id_for_chip(moved) else {
                        continue;
                    };
                    let before = before.and_then(|chip_id| self.tab_id_for_chip(chip_id));
                    self.state
                        .dispatch(AppCommand::ReorderTab { moved, before }, context);
                }
                ChromeAction::MoveToWindow {
                    moved,
                    target,
                    before,
                    screen_position,
                } => {
                    let Some(moved) = self.tab_id_for_chip(moved) else {
                        continue;
                    };
                    // `before` names a chip in the *destination* window, which
                    // this window cannot look up; identifiers are
                    // process-wide unique, so it is carried across and
                    // resolved where it means something (ADR 0033).
                    let before = before.map(|chip_id| TabId::from_chip_id(chip_id.0));
                    self.state.dispatch(
                        AppCommand::MoveTabToWindow {
                            moved,
                            target,
                            before,
                            screen_position,
                        },
                        context,
                    );
                }
                ChromeAction::MoveLeft(chip_id) => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        self.state.dispatch(AppCommand::MoveTabLeft(id), context);
                    }
                }
                ChromeAction::MoveRight(chip_id) => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        self.state.dispatch(AppCommand::MoveTabRight(id), context);
                    }
                }
                ChromeAction::RenameStarted { restore_focus } => {
                    self.rename_restore_focus = restore_focus;
                    self.rename_restore_tab = Some(self.state.active());
                }
                ChromeAction::RenameFinished => {
                    let restore_tab = self.rename_restore_tab.take();
                    if let Some(tab) = restore_tab.and_then(|id| self.state.session_tab_mut(id)) {
                        tab.view.request_focus_on_next_frame();
                        self.rename_restore_focus = None;
                    } else if let Some(target) = self.rename_restore_focus.take() {
                        context.memory_mut(|memory| memory.request_focus(target));
                    }
                }
                ChromeAction::Rename { id: chip_id, name } => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        let command = if self.state.pane_group(id).is_some() {
                            AppCommand::RenamePaneGroup {
                                view: id,
                                label: name,
                            }
                        } else {
                            AppCommand::RenameTab(id, name)
                        };
                        self.state.dispatch(command, context);
                    }
                }
                ChromeAction::UseDefaultName {
                    id: chip_id,
                    restore_focus,
                } => {
                    if let Some(id) = self.tab_id_for_chip(chip_id) {
                        self.state
                            .dispatch(AppCommand::UseDefaultSessionName(id), context);
                        let active = self.state.active();
                        if let Some(session) = self.state.session_tab_mut(active) {
                            session.view.request_focus_on_next_frame();
                        } else if let Some(target) = restore_focus {
                            context.memory_mut(|memory| memory.request_focus(target));
                        }
                    }
                }
            }
            self.cancel_invalid_clipboard_paste(context);
        }
    }

    fn dispatch_authoring_command(&mut self, command: AppCommand, context: &egui::Context) {
        match command {
            AppCommand::OpenJavaScriptWorkflowEditorPicker => {
                self.open_workflow_editor_file_picker(context)
            }
            command => self.state.dispatch(command, context),
        }
    }

    fn toggle_inspector_from_current_focus(&mut self, context: &egui::Context) {
        if !self.state.inspector_open() {
            self.inspector_restore_focus = context.memory(|memory| memory.focused());
        }
        self.state
            .dispatch(AppCommand::ToggleSessionInspector, context);
    }

    /// Builds the current frame's command-palette items: every dispatchable
    /// application action, plus one "Activate" entry per open tab so the
    /// palette also serves as the searchable session switcher required by
    /// `docs/gui-design.md` ("a searchable session switcher keyed primarily
    /// by stable identity").
    fn palette_items(&self) -> Vec<PaletteItem> {
        use festerm_ui_egui::palette::PaletteCategory as C;
        #[cfg(test)]
        self.palette_build_count
            .set(self.palette_build_count.get() + 1);
        use festerm_config::KeyboardAction as A;
        let bindings = self.state.keyboard_bindings();
        let binding_label = |action| crate::keyboard::label(bindings, action);
        const NEW_LAUNCHER_TAB: u64 = 1;
        const START_LOCAL_SESSION: u64 = 3;
        const NEW_WINDOW: u64 = 23;
        const CLOSE_ACTIVE_TAB: u64 = 5;
        const TOGGLE_FOCUS_MODE: u64 = 6;
        const ZOOM_IN: u64 = 7;
        const ZOOM_OUT: u64 = 8;
        const RESET_ZOOM: u64 = 9;
        const RESET_TERMINAL: u64 = 11;
        const CLEAR_TERMINAL_HISTORY: u64 = 12;
        const COPY: u64 = 13;
        const PASTE: u64 = 14;
        const FIND_IN_TERMINAL: u64 = 15;
        const PORT_FORWARD_MANAGER: u64 = 16;
        const OPEN_TERMINAL_HISTORY_IN_EDITOR: u64 = 17;
        const RELOAD_MARKDOWN: u64 = 18;
        const TOGGLE_MARKDOWN_MODE: u64 = 19;
        const FIND_IN_MARKDOWN: u64 = 20;
        const TOGGLE_MARKDOWN_OUTLINE: u64 = 21;
        const OPEN_SFTP_FILE_MANAGER: u64 = 22;
        const SAVE_TERMINAL_HISTORY_AS: u64 = 24;
        const REDRAW_TERMINAL: u64 = 25;
        const SET_UP_HOST: u64 = 30;
        // Tab-scoped palette ids are offset well past the fixed action ids so
        // they never collide with a real `TabId::chip_id()` value.
        const TAB_ACTIVATE_OFFSET: u64 = 1 << 32;

        let mut items = vec![
            PaletteItem {
                id: 60,
                category: C::Files,
                label: "Review interrupted uploads".into(),
                hint: None,
                is_tab: false,
                shortcut_label: None,
            },
            PaletteItem {
                id: NEW_LAUNCHER_TAB,
                category: C::Sessions,
                label: "New Session…".to_owned(),
                hint: binding_label(A::NewSession),
                is_tab: false,
                shortcut_label: None,
            },
            PaletteItem {
                id: START_LOCAL_SESSION,
                category: C::Sessions,
                label: "Start Local Shell".to_owned(),
                hint: binding_label(A::StartLocalShell),
                is_tab: false,
                shortcut_label: None,
            },
            PaletteItem {
                id: SET_UP_HOST,
                category: C::Sessions,
                label: "Dev Tunnel: Set up a host…".to_owned(),
                hint: None,
                is_tab: false,
                shortcut_label: None,
            },
            PaletteItem {
                id: NEW_WINDOW,
                category: C::Application,
                label: "New Window".to_owned(),
                hint: binding_label(A::NewWindow),
                is_tab: false,
                shortcut_label: None,
            },
        ];
        #[cfg(feature = "javascript-program-dev")]
        if !self.safe_mode {
            items.extend([
                PaletteItem {
                    id: 4,
                    category: C::Sessions,
                    label: "Start JavaScript Save Fixture (developer)".to_owned(),
                    hint: None,
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: 48,
                    category: C::Sessions,
                    label: "Resume JavaScript Save Fixture (developer)".to_owned(),
                    hint: None,
                    is_tab: false,
                    shortcut_label: None,
                },
            ]);
            if std::env::var_os("FESTERM_TW2K2_SNAPSHOT").is_some() {
                items.extend([
                    PaletteItem {
                        id: 49,
                        category: C::Sessions,
                        label: "Start tw2k2-js (developer)".to_owned(),
                        hint: None,
                        is_tab: false,
                        shortcut_label: None,
                    },
                    PaletteItem {
                        id: 50,
                        category: C::Sessions,
                        label: "Resume tw2k2-js (developer)".to_owned(),
                        hint: None,
                        is_tab: false,
                        shortcut_label: None,
                    },
                ]);
            }
        }
        if matches!(self.state.active_tab().content, TabContent::Session(_)) {
            items.extend([
                PaletteItem {
                    id: TOGGLE_FOCUS_MODE,
                    category: C::Terminal,
                    label: if self.focus_mode {
                        "Exit Focus Mode".to_owned()
                    } else {
                        "Enter Focus Mode".to_owned()
                    },
                    hint: binding_label(A::ToggleFocusMode),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: ZOOM_IN,
                    category: C::Terminal,
                    label: "Zoom In".to_owned(),
                    hint: binding_label(A::ZoomIn),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: ZOOM_OUT,
                    category: C::Terminal,
                    label: "Zoom Out".to_owned(),
                    hint: binding_label(A::ZoomOut),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: RESET_ZOOM,
                    category: C::Terminal,
                    label: "Reset Zoom".to_owned(),
                    hint: binding_label(A::ZoomReset),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: COPY,
                    category: C::Terminal,
                    label: "Copy".to_owned(),
                    hint: binding_label(A::Copy),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: 26,
                    category: C::Terminal,
                    label: "Bounded rectangle copy".to_owned(),
                    hint: binding_label(A::RectangleCopy),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: 27,
                    category: C::Terminal,
                    label: "Smart Select Sentence".to_owned(),
                    hint: Some(
                        "Select around the cursor or selection end; Copy is separate".to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: 28,
                    category: C::Terminal,
                    label: "Smart Select Paragraph".to_owned(),
                    hint: Some(
                        "Select around the cursor or selection end; Copy is separate".to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: 29,
                    category: C::Terminal,
                    label: "Smart Select Block".to_owned(),
                    hint: Some(
                        "Select around the cursor or selection end; Copy is separate".to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: PASTE,
                    category: C::Terminal,
                    label: "Paste".to_owned(),
                    hint: binding_label(A::Paste),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: FIND_IN_TERMINAL,
                    category: C::Terminal,
                    label: "Find in Terminal…".to_owned(),
                    hint: binding_label(A::Find),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: OPEN_TERMINAL_HISTORY_IN_EDITOR,
                    category: C::Files,
                    label: "Open Terminal History in Editor".to_owned(),
                    hint: Some(
                        "Freeze retained terminal text into a new untitled editor snapshot"
                            .to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: SAVE_TERMINAL_HISTORY_AS,
                    category: C::Files,
                    label: "Save Terminal History As…".to_owned(),
                    hint: Some(
                        "Freeze retained terminal text and choose where to save a snapshot"
                            .to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: PORT_FORWARD_MANAGER,
                    category: C::Sessions,
                    label: if self.port_forward_manager_open_for_active_tab() {
                        "Hide Port Forward Manager".to_owned()
                    } else {
                        "Manage Port Forwards…".to_owned()
                    },
                    hint: binding_label(A::PortForwardManager),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: RESET_TERMINAL,
                    category: C::Terminal,
                    label: "Reset Terminal".to_owned(),
                    hint: binding_label(A::ResetTerminal),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: REDRAW_TERMINAL,
                    category: C::Terminal,
                    label: "Redraw Terminal".to_owned(),
                    hint: Some(
                        "Repaint every visible region locally without sending input".to_owned(),
                    ),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: CLEAR_TERMINAL_HISTORY,
                    category: C::Terminal,
                    label: "Clear Terminal".to_owned(),
                    hint: binding_label(A::ClearTerminal),
                    is_tab: false,
                    shortcut_label: None,
                },
            ]);
            if let TabContent::Session(session) = &self.state.active_tab().content {
                if !session.live_port_forwarding_available() {
                    items.retain(|item| item.id != PORT_FORWARD_MANAGER);
                }
                if matches!(session.inspector_transport, InspectorTransport::Ssh { .. }) {
                    items.push(PaletteItem {
                        id: OPEN_SFTP_FILE_MANAGER,
                        category: C::Files,
                        label: "Open SFTP".to_owned(),
                        hint: Some(
                            "Open the GUI SFTP file manager for this SSH session".to_owned(),
                        ),
                        is_tab: false,
                        shortcut_label: None,
                    });
                }
            }
        }
        if matches!(
            self.state.active_tab().content,
            TabContent::MarkdownViewer(_)
        ) {
            items.extend([
                PaletteItem {
                    id: RELOAD_MARKDOWN,
                    category: C::Files,
                    label: "Reload Markdown".to_owned(),
                    hint: binding_label(A::MarkdownReload),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: TOGGLE_MARKDOWN_MODE,
                    category: C::Files,
                    label: "Toggle Preview/Source".to_owned(),
                    hint: binding_label(A::MarkdownPreviewSource),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: FIND_IN_MARKDOWN,
                    category: C::Files,
                    label: "Find in Markdown…".to_owned(),
                    hint: binding_label(A::MarkdownFind),
                    is_tab: false,
                    shortcut_label: None,
                },
                PaletteItem {
                    id: TOGGLE_MARKDOWN_OUTLINE,
                    category: C::Files,
                    label: "Toggle Markdown Outline".to_owned(),
                    hint: binding_label(A::MarkdownOutline),
                    is_tab: false,
                    shortcut_label: None,
                },
            ]);
        }
        if self.state.composable(self.state.active()) {
            let grouped = self.state.pane_group(self.state.active()).is_some();
            let arranging = self.pane_controls.is_arranging();
            for (id, label) in [
                (31, "Pane Layout…"),
                (32, "Focus Next Pane"),
                (33, "Focus Previous Pane"),
                (34, "Zoom / Restore Pane"),
                (35, "Move Pane to Own Tab"),
                (36, "Separate All Panes"),
                (37, "Equalize Panes"),
                (38, "Focus Pane Left"),
                (39, "Focus Pane Right"),
                (40, "Focus Pane Above"),
                (41, "Focus Pane Below"),
                (42, "Make Pane Wider"),
                (43, "Make Pane Narrower"),
                (44, "Make Pane Taller"),
                (45, "Make Pane Shorter"),
                (46, "Rearrange panes"),
                (47, "Finish rearranging panes"),
            ] {
                if (id != 31 && !grouped && !(id == 47 && arranging))
                    || (id == 46 && arranging)
                    || (id == 47 && !arranging)
                {
                    continue;
                }
                items.push(PaletteItem {
                    id,
                    category: C::Panes,
                    label: label.into(),
                    hint: None,
                    is_tab: false,
                    shortcut_label: None,
                });
            }
        }
        items.push(PaletteItem {
            id: CLOSE_ACTIVE_TAB,
            category: match &self.state.active_tab().content {
                TabContent::Session(_)
                | TabContent::SshAuthenticationRequired(_)
                | TabContent::SftpAuthenticationRequired(_) => C::Sessions,
                TabContent::TextEditor(_)
                | TabContent::MarkdownViewer(_)
                | TabContent::SftpFileManager(_)
                | TabContent::SftpFileManagerAuthenticationRequired(_) => C::Files,
                _ => C::Application,
            },
            label: match &self.state.active_tab().content {
                TabContent::Launcher => "Close Launcher".to_owned(),
                TabContent::Settings => "Close Settings".to_owned(),
                TabContent::Profiles => "Close Profiles".to_owned(),
                TabContent::Enterprise(_) => "Close Enterprise".to_owned(),
                TabContent::RemoteSessions(_) => "Close Remote Sessions".to_owned(),
                TabContent::MarkdownViewer(_) => "Close Markdown Viewer".to_owned(),
                TabContent::TextEditor(_) => "Close Editor".to_owned(),
                TabContent::SshAuthenticationRequired(_)
                | TabContent::SftpAuthenticationRequired(_)
                | TabContent::SftpFileManagerAuthenticationRequired(_)
                | TabContent::SftpFileManager(_)
                | TabContent::PowerShell(_)
                | TabContent::Session(_) => "Close Session…".to_owned(),
            },
            hint: binding_label(A::CloseActiveSurface),
            is_tab: false,
            shortcut_label: None,
        });
        let quick_switch_views = self
            .state
            .presentation_tabs()
            .into_iter()
            .take(MAX_QUICK_SWITCH_TABS)
            .map(|view| self.state.grouped_view_for_chip(view))
            .collect::<Vec<_>>();
        for tab in self.state.tabs() {
            let (label, hint) = match &tab.content {
                TabContent::Launcher => ("Launcher".to_owned(), None),
                TabContent::Settings => ("Settings".to_owned(), None),
                TabContent::Profiles => ("Profiles".to_owned(), None),
                TabContent::Enterprise(tab) => {
                    ("Enterprise".to_owned(), Some(tab.status_label().to_owned()))
                }
                TabContent::RemoteSessions(tab) => (
                    "Remote Sessions".to_owned(),
                    Some(tab.status_label().to_owned()),
                ),
                TabContent::MarkdownViewer(tab) => (
                    tab.title().to_owned(),
                    Some(tab.chip_secondary().to_owned()),
                ),
                TabContent::TextEditor(tab) => {
                    (tab.title().to_owned(), Some(tab.origin_label().to_owned()))
                }
                TabContent::SshAuthenticationRequired(tab) => (
                    tab.alias.as_ref().map_or_else(
                        || tab.profile.identifier().to_owned(),
                        |alias| alias.as_str().to_owned(),
                    ),
                    Some(format!(
                        "SSH authentication required · {}:{}",
                        tab.profile.host(),
                        tab.profile.port()
                    )),
                ),
                TabContent::SftpAuthenticationRequired(tab) => (
                    tab.alias.as_ref().map_or_else(
                        || tab.profile.identifier().to_owned(),
                        |alias| alias.as_str().to_owned(),
                    ),
                    Some(format!(
                        "SFTP authentication required · {}:{}",
                        tab.profile.host(),
                        tab.profile.port()
                    )),
                ),
                TabContent::SftpFileManagerAuthenticationRequired(tab) => (
                    tab.target.label.clone(),
                    Some(format!(
                        "GUI SFTP authentication required · {}:{}",
                        tab.target.host, tab.target.port
                    )),
                ),
                TabContent::SftpFileManager(tab) => (
                    tab.label.clone(),
                    Some(tab.connection_description().to_owned()),
                ),
                TabContent::PowerShell(tab) => (
                    tab.title(),
                    Some(format!("Structured PowerShell · {}", tab.state().label())),
                ),
                TabContent::Session(session) => {
                    let dynamic_title = session.terminal.title();
                    let hint = session
                        .dynamic_secondary()
                        .or_else(|| (!dynamic_title.is_empty()).then(|| dynamic_title.to_owned()))
                        .or_else(|| session.launch_secondary.clone());
                    (session.label.clone(), hint)
                }
            };
            items.push(PaletteItem {
                id: TAB_ACTIVATE_OFFSET + tab.id.chip_id(),
                category: C::Views,
                label,
                hint,
                is_tab: true,
                shortcut_label: quick_switch_views
                    .iter()
                    .position(|view| *view == tab.id)
                    .and_then(|index| crate::keyboard::QUICK_ACTIONS.get(index))
                    .and_then(|action| binding_label(*action)),
            });
        }
        items
    }

    /// Applies a selected command-palette item id, translating it back into
    /// the same `AppCommand` path used by chrome gestures and shortcuts.
    fn dispatch_palette_selection(&mut self, id: u64, context: &egui::Context) {
        const TAB_ACTIVATE_OFFSET: u64 = 1 << 32;
        match id {
            38..=41 => self.state.dispatch(
                AppCommand::FocusPaneDirection(
                    [
                        festerm_config::PaneSide::Left,
                        festerm_config::PaneSide::Right,
                        festerm_config::PaneSide::Above,
                        festerm_config::PaneSide::Below,
                    ][(id - 38) as usize],
                ),
                context,
            ),
            42..=45 => self.state.dispatch(
                AppCommand::ResizeFocusedPane {
                    axis: if id <= 43 {
                        festerm_config::PaneAxis::X
                    } else {
                        festerm_config::PaneAxis::Y
                    },
                    increase: id.is_multiple_of(2),
                },
                context,
            ),
            31 => self.pane_layout_menu = Some(self.state.active()),
            46 => self.begin_pane_rearrange(context),
            47 => self.finish_pane_rearrange(context),
            32 => self
                .state
                .dispatch(AppCommand::FocusNextPane { reverse: false }, context),
            33 => self
                .state
                .dispatch(AppCommand::FocusNextPane { reverse: true }, context),
            34 => self
                .state
                .dispatch(AppCommand::ZoomPane(self.state.active()), context),
            35 => self
                .state
                .dispatch(AppCommand::SeparatePane(self.state.active()), context),
            36 => self
                .state
                .dispatch(AppCommand::SeparatePaneGroup(self.state.active()), context),
            37 => self
                .state
                .dispatch(AppCommand::EqualizePanes(self.state.active()), context),
            1 => self.state.dispatch(AppCommand::OpenLauncher, context),
            3 => self.state.dispatch(AppCommand::StartLocalSession, context),
            #[cfg(feature = "javascript-program-dev")]
            4 if !self.safe_mode => self.state.dispatch(
                AppCommand::StartJavaScriptSave {
                    mode: festerm_javascript_session::ProgramLaunchMode::New,
                },
                context,
            ),
            #[cfg(feature = "javascript-program-dev")]
            48 if !self.safe_mode => self.state.dispatch(
                AppCommand::StartJavaScriptSave {
                    mode: festerm_javascript_session::ProgramLaunchMode::Resume,
                },
                context,
            ),
            #[cfg(feature = "javascript-program-dev")]
            49 if !self.safe_mode => self.state.dispatch(
                AppCommand::StartTw2k2 {
                    mode: festerm_javascript_session::ProgramLaunchMode::New,
                },
                context,
            ),
            #[cfg(feature = "javascript-program-dev")]
            50 if !self.safe_mode => self.state.dispatch(
                AppCommand::StartTw2k2 {
                    mode: festerm_javascript_session::ProgramLaunchMode::Resume,
                },
                context,
            ),
            60 => self
                .state
                .dispatch(AppCommand::ReviewInterruptedUploads, context),
            23 => self.state.dispatch(AppCommand::OpenWindow, context),
            30 => self
                .state
                .dispatch(AppCommand::OpenDevTunnelHostSetup, context),
            18 => self.state.dispatch(AppCommand::ReloadMarkdown, context),
            19 => self
                .state
                .dispatch(AppCommand::ToggleMarkdownPreviewSource, context),
            20 => self.state.dispatch(AppCommand::OpenMarkdownFind, context),
            21 => self
                .state
                .dispatch(AppCommand::ToggleMarkdownOutline, context),
            5 => {
                let active = self.state.active();
                self.request_close_tab(active, context);
            }
            6 => self.toggle_focus_mode(context),
            7 => self.zoom_active_session(ZoomCommand::In, context),
            8 => self.zoom_active_session(ZoomCommand::Out, context),
            9 => self.zoom_active_session(ZoomCommand::Reset, context),
            11 => self.reset_active_terminal(context),
            12 => self.clear_active_terminal(context),
            13 => self.copy_active_selection(context),
            14 => self.paste_into_active_session(context),
            15 => self.open_terminal_search(context),
            16 => self.toggle_port_forward_manager(context),
            17 => self
                .state
                .dispatch(AppCommand::OpenTerminalHistoryInEditor, context),
            22 => {
                let active = self.state.active();
                if let Some(target) = self.state.sftp_file_manager_target_for_tab(active) {
                    self.state
                        .dispatch(AppCommand::OpenSftpFileManager { target }, context);
                }
            }
            24 => self
                .state
                .dispatch(AppCommand::SaveTerminalHistoryAs, context),
            25 => {
                self.state
                    .dispatch(AppCommand::RedrawTerminal(self.state.active()), context);
                self.restore_active_terminal_focus();
            }
            26 => self
                .state
                .dispatch(AppCommand::BeginRectangleCopy(self.state.active()), context),
            27..=29 => {
                let scope = match id {
                    27 => festerm_ui_egui::SmartSelectionScope::Sentence,
                    28 => festerm_ui_egui::SmartSelectionScope::Paragraph,
                    _ => festerm_ui_egui::SmartSelectionScope::Block,
                };
                self.state
                    .dispatch(AppCommand::SmartSelect(self.state.active(), scope), context);
                self.restore_active_terminal_focus();
            }
            id if id >= TAB_ACTIVATE_OFFSET => {
                let chip_id = ChipId(id - TAB_ACTIVATE_OFFSET);
                if let Some(target) = self.tab_id_for_chip(chip_id) {
                    self.state
                        .dispatch(AppCommand::ActivateTab(target), context);
                }
            }
            _ => {}
        }
    }

    /// Recognized global shortcuts (`docs/gui-design.md` "Interaction
    /// Conventions"). Tab creation/closure deliberately use Command on macOS
    /// and Ctrl+Shift on Windows/Linux, leaving plain Ctrl+T and Ctrl+W
    /// available to terminal applications such as Vim and Emacs. All bindings
    /// dispatch through the same `AppCommand` path as chip clicks and the
    /// palette.
    fn terminal_owns_input(&self) -> bool {
        self.terminal_surface_owns_input()
            && !self.overlays.blocks_terminal_input()
            && matches!(&self.state.active_tab().content,
                TabContent::Session(session) if !session.view.rectangle_copy_active())
    }

    fn terminal_surface_owns_input(&self) -> bool {
        matches!(&self.state.active_tab().content,
            TabContent::Session(session) if !session.search.is_open()
                && session.host_key_prompt().is_none() && session.password_prompt().is_none())
            && !self.palette.is_open()
            && !self.state.inspector_open()
            && self.rename_restore_tab.is_none()
            && self.pane_layout_menu.is_none()
            && !self.pane_details_open
            && self.pane_close.is_none()
            && !self.pane_controls.blocks_input()
    }

    fn shortcut_context(
        &self,
        context: &egui::Context,
        before_opening_confirmation: bool,
    ) -> crate::keyboard::ShortcutContext {
        let blocked = if before_opening_confirmation && self.clipboard_confirmation_opening(context)
        {
            self.overlays.blocks_terminal_input_except_paste()
        } else {
            self.overlays.blocks_terminal_input()
        };
        crate::keyboard::ShortcutContext {
            blocked: blocked || crate::keyboard::composition_active(context, self.ime_owner()),
            palette_open: self.palette.is_open(),
            terminal_input: self.terminal_surface_owns_input(),
            markdown_viewer: matches!(
                self.state.active_tab().content,
                TabContent::MarkdownViewer(_)
            ),
            open_markdown: cfg!(target_os = "macos")
                || !matches!(self.state.active_tab().content, TabContent::Session(_)),
            port_forward_available: matches!(&self.state.active_tab().content,
                TabContent::Session(session) if session.live_port_forwarding_available()),
            tab_count: self.state.tabs().len(),
        }
    }

    fn clipboard_confirmation_opening(&self, context: &egui::Context) -> bool {
        self.overlays.pending_paste.as_ref().is_some_and(|pending| {
            pending.clipboard_token.is_some()
                && pending.opened_frame == context.cumulative_frame_nr()
        })
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        self.palette.set_composition_owns_keys(false);
        self.cancel_invalid_clipboard_paste(ctx);
        let deferred_id = Self::ordered_keyboard_events_id(ctx);
        let mut events = ctx
            .data_mut(|data| data.remove_temp::<Vec<egui::Event>>(deferred_id))
            .unwrap_or_default();
        events.extend(ctx.input_mut(|input| std::mem::take(&mut input.events)));
        // The keyboard editor is capturing a chord: hand it the keys rather
        // than dispatching them, or assigning a shortcut would also fire it.
        if crate::keyboard::recording(ctx) {
            crate::keyboard::stash_recorded_events(ctx, events);
            return;
        }
        if events
            .iter()
            .any(|event| matches!(event, egui::Event::WindowFocused(false)))
        {
            let cancelling = self.clipboard_paste.is_some();
            self.cancel_clipboard_paste(ctx);
            if cancelling {
                let bindings = self.state.keyboard_bindings();
                let scope = self.shortcut_context(ctx, false);
                let before = events.len();
                events.retain(|event| {
                    scope.activates(event, bindings, true)
                        || !matches!(
                            event,
                            egui::Event::Key { .. }
                                | egui::Event::Text(_)
                                | egui::Event::Ime(_)
                                | egui::Event::Copy
                                | egui::Event::Cut
                                | egui::Event::Paste(_)
                        )
                });
                if events.len() != before {
                    self.overlays.transient_notice = Some((
                        "Clipboard operation cancelled on focus loss; pending input was not sent."
                            .into(),
                        Instant::now() + Duration::from_secs(5),
                    ));
                }
            }
        }
        // The native adapter publishes ready reads before this frame's input.
        // Resolve their queue position before any later key/text is routed.
        self.associate_input_recorder(ctx);
        self.complete_clipboard_paste(ctx);
        let mut pending = std::collections::VecDeque::from(events);
        let mut remaining = Vec::new();
        if pending.is_empty() {
            self.handle_shortcut_packet(ctx);
            self.cancel_invalid_clipboard_paste(ctx);
        }
        while let Some(event) = pending.pop_front() {
            if matches!(event, egui::Event::WindowFocused(false)) {
                self.cancel_clipboard_paste(ctx);
            }
            let new_confirmation_action = self.clipboard_confirmation_opening(ctx)
                && self.shortcut_context(ctx, true).activates(
                    &event,
                    self.state.keyboard_bindings(),
                    false,
                );
            if new_confirmation_action
                || (self.clipboard_paste.is_some()
                    && self.shortcut_context(ctx, false).activates(
                        &event,
                        self.state.keyboard_bindings(),
                        true,
                    ))
            {
                let before = remaining.len();
                remaining.retain(|event| {
                    !matches!(
                        event,
                        egui::Event::Key { .. }
                            | egui::Event::Text(_)
                            | egui::Event::Ime(_)
                            | egui::Event::Copy
                            | egui::Event::Cut
                            | egui::Event::Paste(_)
                    )
                });
                let discarded = before - remaining.len();
                self.cancel_clipboard_paste(ctx);
                if new_confirmation_action {
                    self.cancel_paste_confirmation();
                }
                if discarded > 0 {
                    self.overlays.transient_notice = Some((
                        format!("Clipboard operation cancelled: pending input was not sent ({discarded} current-frame input events)."),
                        Instant::now() + Duration::from_secs(5)));
                }
            }
            // Deliver earlier widget/terminal input before a later shortcut
            // or pane click can change its owner. Retain only the suffix.
            if remaining.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Ime(_)
                        | egui::Event::Key { pressed: true, .. }
                )
            }) && (self.pane_focus_target(&event, ctx).is_some()
                || self.pane_handle_press(&event, ctx)
                || self.shortcut_context(ctx, false).activates(
                    &event,
                    self.state.keyboard_bindings(),
                    false,
                ))
            {
                pending.push_front(event);
                ctx.data_mut(|data| {
                    data.insert_temp(deferred_id, pending.into_iter().collect::<Vec<_>>())
                });
                ctx.request_repaint();
                break;
            }
            self.record_pane_pointer_release(&event);
            if self.pane_handle_press(&event, ctx) {
                self.own_pane_handle_press(&event);
                crate::keyboard::retire_composition(ctx);
                self.cancel_clipboard_paste(ctx);
            } else if let Some(view) = self.pane_focus_target(&event, ctx) {
                crate::keyboard::retire_composition(ctx);
                self.state.dispatch(AppCommand::ActivateTab(view), ctx);
                self.cancel_invalid_clipboard_paste(ctx);
                if let Some(session) = self.state.session_tab_mut(view) {
                    session.view.request_focus_on_next_frame();
                }
            }
            let mut packet = vec![event];
            // The native adapter's adjacent semantic clipboard event belongs
            // to this key, not to the next frame or newly selected surface.
            if matches!(packet[0], egui::Event::Key { .. })
                && pending.front().is_some_and(|event| {
                    matches!(
                        event,
                        egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                    )
                })
            {
                packet.push(pending.pop_front().unwrap());
            }
            ctx.input_mut(|input| input.events = packet);
            self.handle_shortcut_packet(ctx);
            self.cancel_invalid_clipboard_paste(ctx);
            remaining.extend(ctx.input_mut(|input| std::mem::take(&mut input.events)));
        }
        ctx.input_mut(|input| input.events = remaining);
        self.associate_input_recorder(ctx);
    }

    fn associate_input_recorder(&self, ctx: &egui::Context) {
        let recorder_id = egui::Id::new(festerm_ui_egui::routing_trace::CONTEXT_ID);
        if let TabContent::Session(session) = &self.state.active_tab().content {
            let recorder = session.controller.input_recorder.clone();
            recorder
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .set_target(
                    self.state.active().chip_id(),
                    session.controller.lifecycle_generation(),
                );
            recorder
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .set_focus(if self.overlays.blocks_terminal_input() {
                    "modal"
                } else if self.rename_restore_tab.is_some() {
                    "chip-rename"
                } else if self.palette.is_open() {
                    "palette"
                } else if self.state.inspector_open() {
                    "inspector"
                } else if session.search.is_open() {
                    "terminal-search"
                } else if session.host_key_prompt().is_some() || session.password_prompt().is_some()
                {
                    "authentication-widget"
                } else if session.view.rectangle_copy_active() {
                    "rectangle-copy"
                } else {
                    "terminal"
                });
            ctx.data_mut(|data| data.insert_temp(recorder_id, recorder));
        } else {
            ctx.data_mut(|data| {
                data.remove::<festerm_ui_egui::routing_trace::SharedRecorder>(recorder_id)
            });
        }
    }

    fn ime_owner(&self) -> crate::keyboard::CompositionOwner {
        crate::keyboard::CompositionOwner {
            surface: self.state.active().chip_id(),
            epoch: self.state.input_ownership_epoch(),
            generation: self
                .state
                .session_tab(self.state.active())
                .map(|session| session.controller.lifecycle_generation()),
        }
    }

    fn ordered_keyboard_events_id(context: &egui::Context) -> egui::Id {
        egui::Id::new(("ordered-keyboard-events", context.viewport_id()))
    }

    fn handle_shortcut_packet(&mut self, ctx: &egui::Context) {
        self.associate_input_recorder(ctx);
        let bindings = self.state.keyboard_bindings().clone();
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new("effective-keyboard-bindings"),
                bindings.clone(),
            )
        });
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new("command-palette-shortcut-label"),
                crate::keyboard::label(&bindings, festerm_config::KeyboardAction::CommandPalette)
                    .unwrap_or_else(|| "Unbound".into()),
            )
        });
        let composition_owns_keys = crate::keyboard::composition_owns_keys(ctx, self.ime_owner());
        // Packets reunite before palette rendering; a later release must not
        // clear an earlier composition-owned key in the same frame.
        if composition_owns_keys {
            self.palette.set_composition_owns_keys(true);
        }
        if crate::keyboard::take_composition_cancellation(ctx) {
            self.overlays.transient_notice = Some(("IME composition cancelled because its input owner changed. Re-enter the composed text in the intended pane.".into(),Instant::now()+Duration::from_secs(5)));
        }
        if composition_owns_keys {
            return;
        }
        let scope = self.shortcut_context(ctx, false);
        if scope.blocked {
            // Opening-frame input waits behind the confirmation. Suppressed
            // app-key repeats/releases are neither actions nor terminal input.
            let opening_scope = self.shortcut_context(ctx, true);
            if !opening_scope.blocked
                && ctx.input(|input| {
                    input.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key { pressed: false, .. }
                                | egui::Event::Key { repeat: true, .. }
                        )
                    })
                })
            {
                for action in festerm_config::KeyboardAction::ALL {
                    opening_scope.consume(ctx, &bindings, action);
                }
                crate::keyboard::consume_exact(
                    ctx,
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                    egui::Key::F12,
                );
            }
            return;
        }
        let consume = |action| scope.consume(ctx, &bindings, action);
        let terminal_owns_input = self.terminal_owns_input();
        let paired_paste = terminal_owns_input
            .then(|| crate::keyboard::paired_paste(ctx))
            .flatten();
        let paste = consume(festerm_config::KeyboardAction::Paste)
            | consume(festerm_config::KeyboardAction::PasteAlternate);
        if scope.terminal_input {
            crate::keyboard::prepare_terminal_events(ctx);
        }
        if crate::keyboard::consume_exact(
            ctx,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            egui::Key::F12,
        ) {
            self.palette.close();
            self.state.dispatch(AppCommand::OpenSettings, ctx);
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::new("keyboard-settings-recovery"), true)
            });
        }
        let open_palette = ApplicationShortcut::CommandPalette.consume(ctx, scope);
        if open_palette {
            self.palette.toggle();
        }
        // Quick-switch to one of the first `MAX_QUICK_SWITCH_TABS` chips by
        // position (`Cmd+1`..`Cmd+9`/`Ctrl+1`..`Ctrl+9`), matching the
        // keystroke shown next to each tab row in the command palette
        // (`palette_items`). Checked before the palette-open early return
        // below so the same keystroke works whether or not the palette
        // happens to be open.
        for index in 0..MAX_QUICK_SWITCH_TABS {
            if consume(crate::keyboard::QUICK_ACTIONS[index]) {
                if let Some(target) = self.state.presentation_tabs().get(index).copied() {
                    let target = self.state.grouped_view_for_chip(target);
                    self.state.dispatch(AppCommand::ActivateTab(target), ctx);
                }
                self.palette.close();
                break;
            }
        }
        // While the palette is open, it owns Enter/Escape/arrow keys; avoid
        // also acting on tab-management shortcuts this frame.
        if self.palette.is_open() {
            return;
        }
        let new_tab = ApplicationShortcut::NewSession.consume(ctx, scope);
        let new_window = ApplicationShortcut::NewWindow.consume(ctx, scope);
        let start_local_shell = ApplicationShortcut::StartLocalShell.consume(ctx, scope);
        let close_tab = ApplicationShortcut::CloseActiveSurface.consume(ctx, scope);
        let next_tab = ApplicationShortcut::NextSession.consume(ctx, scope);
        let previous_tab = ApplicationShortcut::PreviousSession.consume(ctx, scope);
        // Both bindings open Settings: the legacy macOS-only `Cmd+,`
        // convention (also present as a native app-menu accelerator) and the
        // cross-platform `SettingsHotkey` shown in Settings' own Keyboard
        // card. Both `consume` calls run unconditionally so neither chord is
        // ever left un-consumed by short-circuiting.
        let settings_legacy = ApplicationShortcut::Settings.consume(ctx, scope);
        let settings_hotkey = ApplicationShortcut::SettingsHotkey.consume(ctx, scope);
        let settings = settings_legacy || settings_hotkey;
        let zoom_in = consume(festerm_config::KeyboardAction::ZoomIn)
            | consume(festerm_config::KeyboardAction::ZoomInAlternate);
        let zoom_out = ApplicationShortcut::ZoomOut.consume(ctx, scope);
        let reset_zoom = ApplicationShortcut::ZoomReset.consume(ctx, scope);
        let clear_terminal = ApplicationShortcut::ClearTerminal.consume(ctx, scope);
        let reset_terminal = ApplicationShortcut::ResetTerminal.consume(ctx, scope);
        let toggle_focus_mode = ApplicationShortcut::ToggleFocusMode.consume(ctx, scope);
        let open_port_forward_manager = ApplicationShortcut::PortForwardManager.consume(ctx, scope);
        let open_find = ApplicationShortcut::Find.consume(ctx, scope);
        let markdown_find = ApplicationShortcut::MarkdownFind.consume(ctx, scope);
        let markdown_reload = ApplicationShortcut::MarkdownReload.consume(ctx, scope);
        let markdown_toggle_mode = ApplicationShortcut::MarkdownPreviewSource.consume(ctx, scope);
        let markdown_toggle_outline = ApplicationShortcut::MarkdownOutline.consume(ctx, scope);
        let open_markdown_file = ApplicationShortcut::OpenMarkdownFile.consume(ctx, scope);
        let copy = consume(festerm_config::KeyboardAction::Copy)
            | consume(festerm_config::KeyboardAction::CopyAlternate);
        let rectangle_copy = consume(festerm_config::KeyboardAction::RectangleCopy);
        if copy {
            if matches!(&self.state.active_tab().content,
                TabContent::Session(session) if session.view.rectangle_copy_active())
            {
                ctx.input_mut(|input| input.events.push(egui::Event::Copy));
            } else {
                self.copy_active_selection(ctx);
            }
        }
        if paste {
            self.paste_into_active_session_with_text(ctx, paired_paste);
        }
        if rectangle_copy {
            self.state
                .dispatch(AppCommand::BeginRectangleCopy(self.state.active()), ctx);
        }

        if new_tab {
            self.state.dispatch(AppCommand::OpenLauncher, ctx);
        }
        if new_window {
            self.state.dispatch(AppCommand::OpenWindow, ctx);
        }
        if start_local_shell {
            self.state.dispatch(AppCommand::StartLocalSession, ctx);
        }
        if close_tab {
            let active = self.state.active();
            self.request_close_tab(active, ctx);
        }
        if next_tab {
            self.state.dispatch(AppCommand::ActivateNextTab, ctx);
        }
        if previous_tab {
            self.state.dispatch(AppCommand::ActivatePreviousTab, ctx);
        }
        if settings {
            self.state.dispatch(AppCommand::OpenSettings, ctx);
        }
        if zoom_in {
            self.zoom_active_session(ZoomCommand::In, ctx);
        }
        if zoom_out {
            self.zoom_active_session(ZoomCommand::Out, ctx);
        }
        if reset_zoom {
            self.zoom_active_session(ZoomCommand::Reset, ctx);
        }
        if clear_terminal {
            self.clear_active_terminal(ctx);
        }
        if reset_terminal {
            self.reset_active_terminal(ctx);
        }
        if toggle_focus_mode {
            self.toggle_focus_mode(ctx);
        }
        if open_port_forward_manager {
            self.toggle_port_forward_manager(ctx);
        }
        if open_find {
            self.open_terminal_search(ctx);
        }
        if markdown_find {
            self.state.dispatch(AppCommand::OpenMarkdownFind, ctx);
        }
        if markdown_reload {
            self.state.dispatch(AppCommand::ReloadMarkdown, ctx);
        }
        if markdown_toggle_mode {
            self.state
                .dispatch(AppCommand::ToggleMarkdownPreviewSource, ctx);
        }
        if markdown_toggle_outline {
            self.state.dispatch(AppCommand::ToggleMarkdownOutline, ctx);
        }
        if open_markdown_file {
            self.open_markdown_file_picker(ctx);
        }
    }

    fn zoom_active_session(&mut self, command: ZoomCommand, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        let changed = match command {
            ZoomCommand::In => session.view.zoom_in(),
            ZoomCommand::Out => session.view.zoom_out(),
            ZoomCommand::Reset => session.view.reset_zoom(),
        };
        if changed {
            self.overlays.transient_notice = Some((
                format!("Terminal zoom: {:.0} pt", session.view.font_size_points()),
                Instant::now() + Duration::from_millis(1_500),
            ));
            context.request_repaint();
        }
    }

    /// Resets the active session's terminal display state (screen, cursor,
    /// colors/attributes, modes) without touching its retained scrollback
    /// history. Mirrors what a real terminal does on `ESC c` (RIS) or a
    /// shell's `reset` command, but works even if the running program can't
    /// be asked to emit that sequence itself (e.g. it's wedged).
    fn reset_active_terminal(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        let authoritative = session
            .controller
            .session()
            .is_some_and(ApplicationSession::recovery_protocol_is_authoritative);
        if let Err(error) = session.sync_recovery_reset() {
            session
                .controller
                .record_operation_error("terminal reset", error);
            return;
        } else if !authoritative {
            session.terminal.reset_to_initial_state();
            session.controller.record_local_observation_change();
            session.controller.record_reset();
        }
        session.view.cancel_rectangle_copy();
        self.overlays.transient_notice = Some((
            "Terminal reset".to_owned(),
            Instant::now() + Duration::from_millis(1_500),
        ));
        // The palette closes as this command is dispatched; without
        // explicitly restoring focus the terminal is left unfocused and
        // the next keystroke is swallowed until the user presses Escape.
        self.restore_active_terminal_focus();
        context.request_repaint();
    }

    /// Clears the visible display and retained scrollback while preserving
    /// terminal modes and attributes, matching the conventional Cmd+K action.
    fn clear_active_terminal(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        let authoritative = session
            .controller
            .session()
            .is_some_and(ApplicationSession::recovery_protocol_is_authoritative);
        if let Err(error) = session.sync_recovery_clear() {
            session
                .controller
                .record_operation_error("terminal clear", error);
            return;
        } else if !authoritative {
            session
                .controller
                .ingest_recorded_output(&mut session.terminal, b"\x1b[2J\x1b[3J\x1b[H");
            session.controller.record_local_observation_change();
        }
        session.view.cancel_rectangle_copy();
        self.overlays.transient_notice = Some((
            "Terminal cleared".to_owned(),
            Instant::now() + Duration::from_millis(1_500),
        ));
        self.restore_active_terminal_focus();
        context.request_repaint();
    }

    /// Copies the active session's current selection to the system
    /// clipboard, mirroring what pressing the OS copy shortcut
    /// (`egui::Event::Copy`, handled in `route_egui_events`) would do while
    /// the terminal has focus and text is selected.
    fn copy_active_selection(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        if let Some(text) = session.view.selected_text(&session.terminal) {
            context.copy_text(text);
            session.view.clear_selection();
            festerm_ui_egui::routing_trace::record_local(
                context,
                "copy-request",
                "selection-copied-and-cleared",
                0,
            );
        } else {
            festerm_ui_egui::routing_trace::record_local(
                context,
                "copy-request",
                "no-selection-no-input",
                0,
            );
        }
        self.restore_active_terminal_focus();
        context.request_repaint();
    }

    fn dispatch_terminal_history_action(
        &mut self,
        action: TerminalHistoryAction,
        context: &egui::Context,
    ) {
        self.state.dispatch(
            match action {
                TerminalHistoryAction::OpenInEditor => AppCommand::OpenTerminalHistoryInEditor,
                TerminalHistoryAction::SaveAs => AppCommand::SaveTerminalHistoryAs,
            },
            context,
        );
    }

    fn paste_into_active_session(&mut self, context: &egui::Context) {
        self.paste_into_active_session_with_text(context, None);
    }

    fn paste_into_active_session_with_text(
        &mut self,
        context: &egui::Context,
        text: Option<String>,
    ) {
        if !self.terminal_owns_input() {
            return;
        }
        self.cancel_clipboard_paste(context);
        let tab = self.state.active();
        let Some(session) = self
            .state
            .session_tab(tab)
            .filter(|session| session.accepts_input())
        else {
            return;
        };
        let generation = session.controller.lifecycle_generation();
        if let Some(text) = text {
            self.state
                .session_tab_mut(tab)
                .unwrap()
                .controller
                .finish_failed_clipboard_input();
            self.handle_paste_request(tab, text, None, context);
        } else if let Some(token) =
            egui_winit::clipboard_requests::request(context, egui::ViewportId::ROOT)
        {
            if !self
                .state
                .session_tab_mut(tab)
                .unwrap()
                .controller
                .begin_clipboard_input(token)
            {
                egui_winit::clipboard_requests::cancel(context, egui::ViewportId::ROOT, token);
                return;
            }
            self.clipboard_paste = Some(ClipboardPasteOrigin {
                token,
                tab,
                generation,
                ownership_epoch: self.state.input_ownership_epoch(),
            });
        }
        self.restore_active_terminal_focus();
        context.request_repaint();
    }

    fn cancel_clipboard_paste(&mut self, context: &egui::Context) {
        if let Some(origin) = self.clipboard_paste.take() {
            egui_winit::clipboard_requests::cancel(context, egui::ViewportId::ROOT, origin.token);
            if let Some(session) = self.state.session_tab_mut(origin.tab) {
                session
                    .controller
                    .fail_clipboard_input(origin.token, "discarded-clipboard-cancelled");
            }
            self.show_clipboard_discard_notice(origin.tab);
            let bindings = self.state.keyboard_bindings();
            let scope = self.shortcut_context(context, false);
            let discarded = context.input_mut(|input| {
                let before = input.events.len();
                input.events.retain(|event| {
                    scope.activates(event, bindings, true)
                        || !matches!(
                            event,
                            egui::Event::Key { .. }
                                | egui::Event::Text(_)
                                | egui::Event::Ime(_)
                                | egui::Event::Copy
                                | egui::Event::Cut
                                | egui::Event::Paste(_)
                        )
                });
                before - input.events.len()
            });
            if discarded > 0 {
                self.overlays.transient_notice = Some((
                    format!("Clipboard operation cancelled: pending input was not sent ({discarded} current-frame input events)."),
                    Instant::now() + Duration::from_secs(5)));
            }
        }
    }

    fn cancel_invalid_clipboard_paste(&mut self, context: &egui::Context) {
        let Some(origin) = self.clipboard_paste else {
            return;
        };
        if !self.terminal_owns_input()
            || self.state.active() != origin.tab
            || self.state.input_ownership_epoch() != origin.ownership_epoch
            || !self.state.session_tab(origin.tab).is_some_and(|session| {
                session.accepts_input()
                    && session.controller.clipboard_input_pending(origin.token)
                    && session.controller.lifecycle_generation() == origin.generation
            })
        {
            self.cancel_clipboard_paste(context);
        }
    }

    fn complete_clipboard_paste(&mut self, context: &egui::Context) {
        self.cancel_invalid_clipboard_paste(context);
        if let Some((token, text)) =
            egui_winit::clipboard_requests::take_response(context, egui::ViewportId::ROOT)
        {
            if self
                .clipboard_paste
                .is_some_and(|origin| origin.token == token)
            {
                let origin = self.clipboard_paste.unwrap();
                if let Some(text) = text {
                    self.clipboard_paste = None;
                    self.handle_paste_request(origin.tab, text, Some(origin.token), context);
                    if self
                        .state
                        .session_tab(origin.tab)
                        .is_some_and(|session| session.controller.clipboard_input_failed(token))
                    {
                        self.clipboard_paste = Some(origin);
                    }
                } else {
                    if let Some(session) = self.state.session_tab_mut(origin.tab) {
                        session
                            .controller
                            .fail_clipboard_input(origin.token, "discarded-clipboard-read-failed");
                    }
                    self.show_clipboard_discard_notice(origin.tab);
                }
            }
        }
    }

    fn deliver_ordered_paste(
        &mut self,
        tab: TabId,
        text: String,
        token: Option<u64>,
        context: &egui::Context,
    ) {
        if let Some(session) = self.state.session_tab_mut(tab) {
            let prepared =
                token.is_none_or(|token| session.controller.prepare_clipboard_input(token));
            if prepared {
                let _ = festerm_ui_egui::route_input(
                    &mut session.terminal,
                    festerm_core::InputEvent::Paste(text),
                    &mut session.controller,
                );
            }
            // Encoding or queue admission may have failed without filling the
            // reserved position. Never release the suffix in that case.
            if let Some(token) = token {
                if session.controller.clipboard_input_pending(token) {
                    session
                        .controller
                        .fail_clipboard_input(token, "discarded-clipboard-write-failed");
                }
            }
        }
        self.show_clipboard_discard_notice(tab);
        context.request_repaint();
    }

    fn show_clipboard_discard_notice(&mut self, tab: TabId) {
        let count = self.state.session_tab_mut(tab).map_or(0, |session| {
            session.controller.take_clipboard_discarded_bytes()
        });
        if count > 0 {
            self.overlays.transient_notice = Some((
                        format!("Clipboard operation cancelled or failed: {count} following input bytes were not sent. Re-enter any required input."),
                        Instant::now() + Duration::from_secs(5)));
        }
    }
    fn toggle_focus_mode(&mut self, context: &egui::Context) {
        if !matches!(self.state.active_tab().content, TabContent::Session(_)) {
            return;
        }
        self.focus_mode = !self.focus_mode;
        self.overlays.transient_notice = Some((
            if self.focus_mode {
                format!(
                    "Focus Mode · {} → Exit Focus Mode",
                    crate::keyboard::label(
                        self.state.keyboard_bindings(),
                        festerm_config::KeyboardAction::CommandPalette
                    )
                    .unwrap_or_else(|| "Ctrl+Shift+F12 (Settings recovery)".into())
                )
            } else {
                "Focus Mode exited".to_owned()
            },
            Instant::now() + Duration::from_millis(1_500),
        ));
        let active = self.state.active();
        if let Some(session) = self.state.session_tab_mut(active) {
            session.view.request_focus_on_next_frame();
        }
        context.request_repaint();
    }

    pub(crate) fn show_transient_notice(&mut self, context: &egui::Context) {
        self.show_transient_notice_at(context, Instant::now());
    }

    fn show_transient_notice_at(&mut self, context: &egui::Context, now: Instant) {
        if let Some((_, deadline)) = &mut self.overlays.configuration_notice {
            if !self.overlays.configuration_notice_rendered {
                *deadline = now + Duration::from_secs(12);
                self.overlays.configuration_notice_rendered = true;
            } else if now >= *deadline {
                self.overlays.configuration_notice = None;
            }
        }
        if self
            .overlays
            .session_name_notices
            .front()
            .is_some_and(|notice| notice.visible_until.is_some_and(|deadline| now >= deadline))
        {
            self.overlays.session_name_notices.pop_front();
        }
        if let Some(notice) = self.overlays.session_name_notices.front_mut() {
            notice
                .visible_until
                .get_or_insert(now + Duration::from_secs(8));
        }
        if self
            .overlays
            .transient_notice
            .as_ref()
            .is_some_and(|(_, deadline)| now >= *deadline)
        {
            self.overlays.transient_notice = None;
        }
        let mut texts: Vec<_> = [
            &self.overlays.configuration_notice,
            &self.overlays.transient_notice,
        ]
        .into_iter()
        .filter_map(|notice| notice.as_ref().map(|(text, _)| text.clone()))
        .collect();
        if let Some(notice) = self.overlays.session_name_notices.front() {
            let mut text = notice.kind.message().to_owned();
            if matches!(
                notice.kind,
                SessionNameNoticeKind::SaveFailed
                    | SessionNameNoticeKind::SaveBusy
                    | SessionNameNoticeKind::LiveOnly
            ) {
                text.push(' ');
                text.push_str(
                    self.configuration_reloader
                        .save_gate_warning()
                        .unwrap_or(crate::configuration_startup::SAVE_GATE_HEALTHY_MESSAGE),
                );
            }
            texts.push(text);
        }
        if texts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("fesTerm transient mode notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 16.0))
            .interactable(false)
            .show(context, |ui| {
                for text in texts {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(text).color(theme::TEXT_SECONDARY));
                        });
                }
            });
        context.request_repaint_after(Duration::from_millis(100));
    }

    fn version_information() -> String {
        let mut information = format!(
            "fesTerm {}\nOS: {}\nArchitecture: {}\nUI: egui/eframe 0.36\nAuthorship: {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            AI_AUTHORSHIP_SUMMARY,
        );
        if let Some(commit) = option_env!("FESTERM_BUILD_COMMIT") {
            information.push_str("\nBuild: ");
            information.push_str(commit);
        }
        if let Some(last_exit) = crate::diagnostics::last_exit_summary() {
            information.push_str("\nLast exit: ");
            information.push_str(&last_exit);
        }
        information
    }

    fn show_about(&mut self, context: &egui::Context, escape: bool) {
        use festerm_ui_egui::controls::{
            action_button, action_footer, action_footer_height, ActionButtonRole, FooterAction,
        };

        if !self.overlays.about_open {
            return;
        }
        if escape {
            self.overlays.about_open = false;
            self.overlays.about_licenses_open = false;
            self.restore_active_terminal_focus();
            return;
        }

        #[derive(Clone, Copy)]
        enum UpdateAction {
            Check,
            Download,
            Install,
        }

        let mut close = false;
        let mut restart_safe_mode = false;
        let mut restart_normally = false;
        let mut update_action = None;
        let update_status = self.updates.status().clone();
        let installation_kind = self.updates.installation_kind();
        let automatic_update_checks =
            self.state.automatic_update_checks() && installation_kind.can_install();
        let ready_to_install = matches!(update_status, UpdateStatus::ReadyToInstall(_));
        let recovery_blocks_install = self.state.has_recovery_notices()
            || self
                .overlays
                .open_refusal
                .as_ref()
                .is_some_and(crate::overlay_state::OpenRefusalNotice::requires_acknowledgement);
        let frame =
            egui::Frame::popup(&context.global_style()).inner_margin(egui::Margin::same(14));
        let size = festerm_ui_egui::controls::modal_content_size(
            context.content_rect().size(),
            &frame,
            egui::vec2(420.0, 600.0),
        );
        crate::software_background::show_modal(
            context,
            egui::Modal::new(egui::Id::new("fesTerm about dialog"))
                .frame(frame)
                .backdrop_color(egui::Color32::from_black_alpha(128)),
            |ui| {
                ui.set_width(size.x);
                ui.set_max_height(size.y);
                ui.spacing_mut().interact_size.y = 28.0;
                ui.heading("About fesTerm");
                ui.add_space(6.0);
                let license_action = FooterAction::new(
                    if self.overlays.about_licenses_open {
                        "Hide Licenses"
                    } else {
                        "Licenses"
                    },
                    ActionButtonRole::Secondary,
                );
                let restart_action = FooterAction::new(
                    if self.safe_mode {
                        "Restart Normally…"
                    } else {
                        "Restart in Safe Mode…"
                    },
                    ActionButtonRole::Secondary,
                );
                let copy_action =
                    FooterAction::new("Copy Version Information", ActionButtonRole::Secondary);
                let close_action = FooterAction::new(
                    "Close",
                    if ready_to_install {
                        ActionButtonRole::Secondary
                    } else {
                        ActionButtonRole::Accent
                    },
                );
                let install_action =
                    FooterAction::new("Install and Restart", ActionButtonRole::Accent)
                        .enabled(!recovery_blocks_install);
                let split_footer = size.x < 360.0 || ready_to_install;
                let primary_actions: &[FooterAction<'_>] = if ready_to_install {
                    &[close_action, install_action]
                } else if split_footer {
                    &[close_action]
                } else {
                    &[restart_action, license_action, close_action]
                };
                let footer_height = if split_footer {
                    action_footer_height(ui, &[copy_action, license_action])
                        + action_footer_height(ui, &[restart_action])
                        + ui.spacing().item_spacing.y
                } else {
                    action_footer_height(ui, &[copy_action])
                } + action_footer_height(ui, primary_actions)
                    + 3.0 * ui.spacing().item_spacing.y;
                egui::ScrollArea::vertical()
                    .id_salt("about_dialog_content")
                    .max_height((ui.available_height() - footer_height).max(0.0))
                    .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(about_icon) = &self.about_icon {
                        ui.add(
                            egui::Image::new(about_icon)
                                .fit_to_exact_size(egui::vec2(48.0, 48.0))
                                .alt_text("fesTerm application icon"),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.heading("fesTerm");
                        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    });
                });
                ui.add_space(6.0);
                ui.label("An AI-friendly local, SSH, and serial terminal.");
                if self.safe_mode {
                    ui.label(
                        egui::RichText::new(
                            "Safe Mode is active. MCP, JavaScript workflows and workflow registry activation are disabled for this process; saved settings and files are unchanged.",
                        )
                        .color(theme::TEXT_SECONDARY),
                    );
                }
                ui.label(egui::RichText::new(AI_AUTHORSHIP_SUMMARY).strong());
                ui.label(
                    egui::RichText::new(AI_AUTHORSHIP_DETAIL)
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
                ui.hyperlink_to("github.com/fes/fesTerm", "https://github.com/fes/fesTerm");
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Diagnostics").strong());
                #[cfg(feature = "local-host-settings")]
                desktop_remote_access::show_diagnostics(ui, self.local_remote_access.view().diagnostic, &self.local_remote_access.view().runtime_history);
                if let Some(last_exit) = crate::diagnostics::last_exit_summary() {
                    ui.label(format!("Last exit: {last_exit}"));
                } else {
                    ui.label("Last exit: No previous run information");
                }
                ui.label(
                    egui::RichText::new(
                        "Crash reports and logs are not uploaded. They may contain sensitive data, including paths or secrets; review before sharing.",
                    )
                    .small()
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Updates").strong());
                match &update_status {
                    UpdateStatus::Unavailable(message) => {
                        ui.label(*message);
                    }
                    UpdateStatus::Idle => {
                        if action_button(ui, ActionButtonRole::Secondary, "Check for Updates").clicked() {
                            update_action = Some(UpdateAction::Check);
                        }
                    }
                    UpdateStatus::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Checking GitHub Releases…");
                        });
                    }
                    UpdateStatus::Current => {
                        ui.label("fesTerm is up to date.");
                        if action_button(ui, ActionButtonRole::Secondary, "Check Again").clicked() {
                            update_action = Some(UpdateAction::Check);
                        }
                    }
                    UpdateStatus::Available(summary) => {
                        ui.label(format!("fesTerm {} is available.", summary.version));
                        if let Some(notes) = summary.notes.as_deref() {
                            let bounded = notes.chars().take(600).collect::<String>();
                            if !bounded.trim().is_empty() {
                                ui.label(
                                    egui::RichText::new(bounded)
                                        .small()
                                        .color(theme::TEXT_SECONDARY),
                                );
                            }
                        }
                        if installation_kind.can_install() {
                            ui.label(
                                egui::RichText::new(
                                    "Download and install actions re-check the latest release.",
                                )
                                .small()
                                .color(theme::TEXT_MUTED),
                            );
                            if action_button(ui, ActionButtonRole::Accent, "Download Update").clicked() {
                                update_action = Some(UpdateAction::Download);
                            }
                        } else {
                            ui.label(
                                "This installation is package-managed. Use its package manager to update.",
                            );
                            ui.hyperlink_to(
                                "Open Releases",
                                "https://github.com/fes/fesTerm/releases",
                            );
                        }
                    }
                    UpdateStatus::Refreshing(_, _) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Checking for the latest release before continuing…");
                        });
                    }
                    UpdateStatus::Downloading(summary) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!(
                                "Downloading and verifying fesTerm {}…",
                                summary.version
                            ));
                        });
                    }
                    UpdateStatus::ReadyToInstall(summary) => {
                        ui.label(format!(
                            "fesTerm {} is downloaded and verified.",
                            summary.version
                        ));
                        ui.label(
                            egui::RichText::new(
                                "Installing checks for a newer release and verifies it before use.",
                            )
                            .small()
                            .color(theme::TEXT_MUTED),
                        );
                        if recovery_blocks_install {
                            ui.label(
                                egui::RichText::new(
                                    "A save-recovery notice must be acknowledged before installing.",
                                )
                                .small()
                                .color(theme::TEXT_SECONDARY),
                            );
                        }
                    }
                    UpdateStatus::Installing(summary) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("Installing fesTerm {}…", summary.version));
                        });
                    }
                    UpdateStatus::Installed(summary) => {
                        ui.label(format!(
                            "fesTerm {} was installed. Restart fesTerm if it remains open.",
                            summary.version
                        ));
                    }
                    UpdateStatus::Failed {
                        message,
                        retry_check,
                    } => {
                        ui.colored_label(theme::STATUS_ERROR, *message);
                        if *retry_check && action_button(ui, ActionButtonRole::Secondary, "Try Again").clicked() {
                            update_action = Some(UpdateAction::Check);
                        }
                    }
                }
                if !matches!(update_status, UpdateStatus::Unavailable(_)) {
                    // The automatic poll contacts a third party without being
                    // asked each time, so the disclosure has to say so here
                    // rather than only in Settings.
                    let disclosure = if automatic_update_checks {
                        "Checks fesTerm’s public GitHub Releases when you check, download, or install an update and about once a day; turn automatic checks off in Settings. No profile, session, terminal, device, or configuration data is sent."
                    } else {
                        "Checks fesTerm’s public GitHub Releases when you check, download, or install an update. No profile, session, terminal, device, or configuration data is sent."
                    };
                    ui.label(
                        egui::RichText::new(disclosure)
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.hyperlink_to("Update endpoint", UpdateController::endpoint());
                }
                ui.add_space(6.0);
                if self.overlays.about_licenses_open {
                    egui::ScrollArea::vertical()
                        .id_salt("fesTerm license text")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "fesTerm\nMIT License\n\nThe workspace declares MIT licensing. The canonical source repository is linked above.",
                                )
                                    .monospace()
                                    .small(),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "JetBrains Mono 2.304 and Noto Emoji 3.002 remain runtime-bundled. Complete notices for every runtime-embedded terminal font and every separately downloaded optional family are embedded below, so packaged and offline copies do not depend on source-tree files or release assets.",
                                )
                                .small()
                                .color(theme::TEXT_MUTED),
                            );
                            for notice in crate::font_downloads::FONT_LICENSE_NOTICES {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {} — {}",
                                        notice.family, notice.version, notice.notice
                                    ))
                                    .strong(),
                                );
                                ui.label(egui::RichText::new(notice.text).monospace().small());
                            }
                        });
                }
                    });
                ui.add_space(ui.spacing().item_spacing.y);
                let (copy, license, restart) = if split_footer {
                    let [copy, license] = action_footer(ui, [copy_action, license_action]);
                    let [restart] = action_footer(ui, [restart_action]);
                    if ready_to_install {
                        let [dismiss, install] = action_footer(ui, [close_action, install_action]);
                        close = dismiss.clicked();
                        if install
                            .on_disabled_hover_text(
                                "A save-recovery notice must be acknowledged before installing.",
                            )
                            .clicked()
                        {
                            update_action = Some(UpdateAction::Install);
                        }
                    } else {
                        let [dismiss] = action_footer(ui, [close_action]);
                        close = dismiss.clicked();
                    }
                    (copy, license, restart)
                } else {
                    let [copy] = action_footer(ui, [copy_action]);
                    let [restart, license, dismiss] =
                        action_footer(ui, [restart_action, license_action, close_action]);
                    close = dismiss.clicked();
                    (copy, license, restart)
                };
                if copy.clicked() {
                    context.copy_text(Self::version_information());
                }
                if license.clicked() {
                    self.overlays.about_licenses_open = !self.overlays.about_licenses_open;
                }
                if restart.clicked() {
                    restart_normally = self.safe_mode;
                    restart_safe_mode = !self.safe_mode;
                }
            },
        );
        match update_action {
            Some(UpdateAction::Check) => self.updates.begin_check(),
            Some(UpdateAction::Download) => self.updates.begin_download(),
            Some(UpdateAction::Install) => self.request_update_install(),
            None => {}
        }
        if close {
            self.overlays.about_open = false;
            self.overlays.about_licenses_open = false;
            self.restore_active_terminal_focus();
        }
        if restart_safe_mode {
            self.overlays.about_open = false;
            self.overlays.about_licenses_open = false;
            self.request_safe_mode_restart(context);
        }
        if restart_normally {
            self.overlays.about_open = false;
            self.overlays.about_licenses_open = false;
            self.request_normal_restart(context);
        }
    }

    fn restore_active_terminal_focus(&mut self) {
        let active = self.state.active();
        if let Some(session) = self.state.session_tab_mut(active) {
            session.view.request_focus_on_next_frame();
        }
    }

    /// Opens (or refocuses) the terminal-content find bar for the active
    /// session (`docs/gui-design.md` "Terminal-content search"). The palette
    /// entry shares this same entry point.
    fn open_terminal_search(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        session.search.open();
        session.search.rescan(&session.terminal);
        if let Some(row) = session.search.current_match_row() {
            session.view.reveal_document_row(&session.terminal, row);
        }
        context.request_repaint();
    }

    /// Escape/close-button path: clears the transient query/highlights and
    /// restores terminal focus, matching Copy/Paste's ordinary focus
    /// restoration behavior after an overlay-ish surface dismisses.
    fn close_terminal_search(&mut self, context: &egui::Context) {
        let active = self.state.active();
        if let Some(session) = self.state.session_tab_mut(active) {
            session.search.close();
        }
        self.restore_active_terminal_focus();
        context.request_repaint();
    }

    fn sync_port_forward_manager(&mut self) {
        let Some(manager) = self.overlays.port_forward_manager.as_ref() else {
            return;
        };
        let active = self.state.active();
        let keep_open = manager.tab == active
            && matches!(
                self.state.active_tab().content,
                TabContent::Session(ref session) if session.is_ssh_session()
            );
        if !keep_open {
            self.overlays.port_forward_manager = None;
        }
    }

    fn port_forward_manager_open_for_active_tab(&self) -> bool {
        self.overlays
            .port_forward_manager
            .as_ref()
            .is_some_and(|manager| manager.tab == self.state.active())
    }

    fn close_port_forward_manager(&mut self, context: &egui::Context) {
        if self.overlays.port_forward_manager.take().is_some() {
            self.restore_active_terminal_focus();
            context.request_repaint();
        }
    }

    fn open_port_forward_manager(&mut self, context: &egui::Context) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        let available = session.live_port_forwarding_available();
        let search_open = session.search.is_open();
        if !available {
            return;
        }
        if search_open {
            self.close_terminal_search(context);
        }
        let query_result = self
            .state
            .session_tab_mut(active)
            .expect("active session tab still exists")
            .query_port_forwards();
        let mut manager = LivePortForwardManager::new(active);
        if let Err(error) = query_result {
            manager.error = Some(error.to_string());
        }
        self.overlays.port_forward_manager = Some(manager);
        context.request_repaint();
    }

    fn toggle_port_forward_manager(&mut self, context: &egui::Context) {
        if self.port_forward_manager_open_for_active_tab() {
            self.close_port_forward_manager(context);
        } else {
            self.open_port_forward_manager(context);
        }
    }

    /// Opens the "Open File…" picker (#132), reusing the SFTP file manager's
    /// local-pane browsing widget instead of the OS-native `rfd::FileDialog`
    /// previously used here.
    ///
    /// When the active tab is already a Markdown viewer a picked Markdown
    /// file replaces *that* document instead of opening another tab, so
    /// `Ctrl+O` behaves the way it does in every other document viewer.
    fn open_markdown_file_picker(&mut self, context: &egui::Context) {
        self.overlays.workflow_file_picker = false;
        self.overlays.workflow_editor_file_picker = false;
        let active = self.state.active();
        self.overlays.markdown_file_picker_replaces = matches!(
            self.state.active_tab().content,
            TabContent::MarkdownViewer(_)
        )
        .then_some(active);
        self.overlays.markdown_file_picker = Some(MarkdownFilePicker::new(
            self.markdown_file_picker_start_directory(),
            context.clone(),
        ));
        context.request_repaint();
    }

    fn open_workflow_file_picker(&mut self, context: &egui::Context) {
        if !self.automation_javascript_enabled() {
            tracing::warn!("workflow selection refused while JavaScript is disabled");
            return;
        }
        self.overlays.workflow_file_picker = true;
        self.overlays.workflow_editor_file_picker = false;
        self.overlays.markdown_file_picker_replaces = None;
        self.overlays.markdown_file_picker = Some(MarkdownFilePicker::new(
            self.markdown_file_picker_start_directory(),
            context.clone(),
        ));
        context.request_repaint();
    }

    fn open_workflow_editor_file_picker(&mut self, context: &egui::Context) {
        self.overlays.workflow_file_picker = false;
        self.overlays.workflow_editor_file_picker = true;
        self.overlays.markdown_file_picker_replaces = None;
        self.overlays.markdown_file_picker = Some(MarkdownFilePicker::new(
            self.markdown_file_picker_start_directory(),
            context.clone(),
        ));
        context.request_repaint();
    }

    /// Where a freshly opened picker starts browsing: the directory the last
    /// picker was left in (if it still exists), otherwise the user's home
    /// directory.
    fn markdown_file_picker_start_directory(&self) -> std::path::PathBuf {
        self.overlays
            .markdown_file_picker_directory
            .as_ref()
            .filter(|path| path.is_dir())
            .cloned()
            .unwrap_or_else(local_home_directory)
    }

    /// Remembers where the picker was browsing so the next one resumes
    /// there. Called on every way the picker can close, not just a
    /// successful pick, because navigating to a folder and then cancelling
    /// is still the user telling us where they are working.
    fn remember_markdown_file_picker_directory(&mut self) {
        if let Some(directory) = self
            .overlays
            .markdown_file_picker
            .as_ref()
            .and_then(MarkdownFilePicker::current_directory)
        {
            self.overlays.markdown_file_picker_directory = Some(directory);
        }
    }

    fn close_markdown_file_picker(&mut self, context: &egui::Context) {
        self.remember_markdown_file_picker_directory();
        if self.overlays.markdown_file_picker.take().is_some() {
            self.overlays.markdown_file_picker_replaces = None;
            self.overlays.workflow_file_picker = false;
            self.overlays.workflow_editor_file_picker = false;
            self.restore_active_terminal_focus();
            context.request_repaint();
        }
    }

    /// Opens the Save As sheet on the document the active editor is showing.
    ///
    /// It starts in that document's own directory, because saving a copy
    /// beside the original is far and away the common case, and falls back to
    /// wherever the last sheet was left.
    fn open_save_as_picker(&mut self, ctx: &egui::Context) {
        let Some(document) = self.state.active_document() else {
            return;
        };
        let documents = self.state.documents().clone();
        let registry = documents.borrow();
        let Some(open) = registry.get(document) else {
            return;
        };
        let name = open.origin().file_name().to_owned();
        let directory = match open.origin() {
            festerm_document::DocumentOrigin::Local(origin) => origin
                .path()
                .parent()
                .map(std::path::Path::to_path_buf)
                .or_else(|| self.overlays.save_as_directory.clone()),
            festerm_document::DocumentOrigin::Remote(_)
            | festerm_document::DocumentOrigin::Untitled(_) => {
                self.overlays.save_as_directory.clone()
            }
        }
        .unwrap_or_else(crate::sftp_file_manager::local_home_directory);
        drop(registry);
        self.overlays.save_as_picker = Some(crate::save_as::SaveAsPicker::new(
            directory,
            name,
            ctx.clone(),
        ));
        ctx.request_repaint();
    }

    fn open_terminal_image_save_picker(
        &mut self,
        image: festerm_core::kitty::KittyImage,
        ctx: &egui::Context,
    ) {
        if self.overlays.save_as_picker.is_some()
            || self.terminal_image_copy_result.is_some()
            || self.terminal_image_save_result.is_some()
        {
            self.overlays.transient_notice = Some((
                "Finish the current image save before saving another image.".to_owned(),
                Instant::now() + Duration::from_secs(5),
            ));
            return;
        }
        let directory = self
            .overlays
            .save_as_directory
            .clone()
            .unwrap_or_else(crate::sftp_file_manager::local_home_directory);
        self.pending_terminal_image_save = Some(image);
        self.overlays.save_as_picker = Some(crate::save_as::SaveAsPicker::new(
            directory,
            "terminal-image.png".to_owned(),
            ctx.clone(),
        ));
        ctx.request_repaint();
    }

    fn handle_terminal_image_export(
        &mut self,
        request: TerminalImageExportRequest,
        ctx: &egui::Context,
    ) {
        match request.action() {
            TerminalImageExportAction::Copy => {
                self.start_terminal_image_copy(request.into_image(), ctx);
            }
            TerminalImageExportAction::Save => {
                self.open_terminal_image_save_picker(request.into_image(), ctx);
            }
        }
    }

    fn start_terminal_image_copy(
        &mut self,
        image: festerm_core::kitty::KittyImage,
        ctx: &egui::Context,
    ) {
        if self.overlays.save_as_picker.is_some()
            || self.pending_terminal_image_save.is_some()
            || self.terminal_image_copy_result.is_some()
            || self.terminal_image_save_result.is_some()
        {
            self.overlays.transient_notice = Some((
                "Finish the current terminal image export before starting another.".to_owned(),
                Instant::now() + Duration::from_secs(5),
            ));
            return;
        }
        let wake = ctx.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        match thread::Builder::new()
            .name("festerm-terminal-image-copy".to_owned())
            .spawn(move || {
                let _ = sender.send(festerm_ui_egui::decode_kitty_image_for_export(&image));
                wake.request_repaint_of(egui::ViewportId::ROOT);
            }) {
            Ok(_) => {
                self.terminal_image_copy_result = Some(receiver);
                ctx.request_repaint();
            }
            Err(error) => {
                self.overlays.transient_notice = Some((
                    format!("Could not start terminal image copy: {error}"),
                    Instant::now() + Duration::from_secs(5),
                ));
            }
        }
    }

    fn process_terminal_image_copy_result(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.terminal_image_copy_result.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(image)) => ctx.copy_image(image),
            Ok(Err(error)) => {
                self.overlays.transient_notice =
                    Some((error, Instant::now() + Duration::from_secs(8)));
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.terminal_image_copy_result = Some(receiver);
                ctx.request_repaint_after(Duration::from_millis(16));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.overlays.transient_notice = Some((
                    "Terminal image copy ended before it could report a result.".to_owned(),
                    Instant::now() + Duration::from_secs(8),
                ));
            }
        }
        ctx.request_repaint();
    }

    fn start_terminal_image_save(
        &mut self,
        image: festerm_core::kitty::KittyImage,
        path: std::path::PathBuf,
        destination: Box<crate::document_store::ConfirmedDestination>,
        ctx: &egui::Context,
    ) {
        let wake = ctx.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        match thread::Builder::new()
            .name("festerm-terminal-image-save".to_owned())
            .spawn(move || {
                let result =
                    festerm_ui_egui::decode_kitty_image_for_export(&image).and_then(|decoded| {
                        save_terminal_image_file(&decoded, &path, destination.as_ref())
                    });
                let _ = sender.send(result);
                wake.request_repaint_of(egui::ViewportId::ROOT);
            }) {
            Ok(_) => {
                self.terminal_image_save_result = Some(receiver);
                ctx.request_repaint();
            }
            Err(error) => {
                self.overlays.transient_notice = Some((
                    format!("Could not start terminal image save: {error}"),
                    Instant::now() + Duration::from_secs(5),
                ));
            }
        }
    }

    fn process_terminal_image_save_result(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.terminal_image_save_result.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(_)) => {
                self.overlays.transient_notice = Some((
                    "Terminal image saved as PNG.".to_owned(),
                    Instant::now() + Duration::from_secs(4),
                ));
            }
            Ok(Err(error)) => {
                self.overlays.transient_notice =
                    Some((error, Instant::now() + Duration::from_secs(8)));
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.terminal_image_save_result = Some(receiver);
                ctx.request_repaint_after(Duration::from_millis(16));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.overlays.transient_notice = Some((
                    "Terminal image save ended before it could report a result.".to_owned(),
                    Instant::now() + Duration::from_secs(8),
                ));
            }
        }
        ctx.request_repaint();
    }

    fn close_save_as_picker(&mut self, ctx: &egui::Context) {
        if let Some(picker) = self.overlays.save_as_picker.take() {
            self.overlays.save_as_directory = picker.current_directory();
        }
        self.restore_active_terminal_focus();
        ctx.request_repaint();
    }

    fn cancel_save_as_picker(&mut self, ctx: &egui::Context) {
        self.overlays.pending_document_close_after_save_as = None;
        self.pending_terminal_image_save = None;
        self.cancel_active_editor_close_after_save();
        self.close_save_as_picker(ctx);
    }

    fn cancel_active_editor_close_after_save(&mut self) {
        let tab = self.state.active_tab_mut();
        if let TabContent::TextEditor(editor) = &mut tab.content {
            editor.cancel_close_after_save();
        }
    }

    fn active_editor_still_dirty(&self) -> bool {
        let Some(document) = self.state.active_document() else {
            return false;
        };
        self.state
            .documents()
            .borrow()
            .get(document)
            .is_some_and(|open| open.text().is_dirty())
    }

    fn show_save_as_picker(&mut self, ctx: &egui::Context, _content_rect: egui::Rect) {
        let Some(picker) = self.overlays.save_as_picker.as_mut() else {
            return;
        };
        picker.poll();
        let mut outcome = None;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(14));
        let size = festerm_ui_egui::controls::modal_content_size(
            ctx.content_rect().size(),
            &frame,
            egui::vec2(700.0, 600.0),
        );
        crate::software_background::show_modal(
            ctx,
            egui::Modal::new(egui::Id::new("text_editor_save_as")).frame(frame),
            |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                ui.spacing_mut().interact_size.y = 28.0;
                ui.heading(if self.pending_terminal_image_save.is_some() {
                    "Save Image"
                } else {
                    "Save As"
                });
                ui.add_space(6.0);
                outcome = Some(picker.ui(ui));
            },
        );
        match outcome {
            Some(crate::save_as::SaveAsOutcome::Save { path, destination }) => {
                self.close_save_as_picker(ctx);
                if let Some(image) = self.pending_terminal_image_save.take() {
                    self.start_terminal_image_save(image, path, destination, ctx);
                } else {
                    self.state.dispatch(
                        AppCommand::SaveTextDocumentTo {
                            path,
                            destination: *destination,
                        },
                        ctx,
                    );
                    if let Some(pending) = self.overlays.pending_document_close_after_save_as.take()
                    {
                        if self.state.document_close_consequence(pending.tab).is_none() {
                            self.state.dispatch(AppCommand::CloseTab(pending.tab), ctx);
                            self.continue_document_close(pending.then, ctx);
                        } else {
                            self.cancel_active_editor_close_after_save();
                        }
                    } else if self.active_editor_still_dirty() {
                        self.cancel_active_editor_close_after_save();
                    }
                }
            }
            Some(crate::save_as::SaveAsOutcome::Cancelled) => {
                self.cancel_save_as_picker(ctx);
            }
            Some(crate::save_as::SaveAsOutcome::Pending) | None => {}
        }
    }

    fn show_markdown_file_picker(&mut self, ctx: &egui::Context, _content_rect: egui::Rect) {
        let selecting_workflow = self.overlays.workflow_file_picker;
        let editing_workflow = self.overlays.workflow_editor_file_picker;
        if selecting_workflow && !self.automation_javascript_enabled() {
            self.close_markdown_file_picker(ctx);
            return;
        }
        let Some(picker) = self.overlays.markdown_file_picker.as_mut() else {
            return;
        };
        picker.poll();
        let mut outcome = None;
        let margin = if ctx.content_rect().height() < 360.0 {
            8
        } else {
            14
        };
        let frame =
            egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(margin));
        let size = festerm_ui_egui::controls::modal_content_size(
            ctx.content_rect().size(),
            &frame,
            egui::vec2(640.0, 560.0),
        );
        crate::software_background::show_modal(
            ctx,
            egui::Modal::new(egui::Id::new("markdown_file_picker")).frame(frame),
            |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                ui.spacing_mut().interact_size.y = 28.0;
                ui.heading(if selecting_workflow {
                    "Select JavaScript Workflow"
                } else if editing_workflow {
                    "Open JavaScript Workflow Source"
                } else {
                    "Open File"
                });
                if size.y >= 200.0 {
                    ui.add_space(6.0);
                }
                outcome = Some(picker.ui(ui));
            },
        );
        match outcome {
            Some(MarkdownPickerOutcome::Open(path)) => {
                self.remember_markdown_file_picker_directory();
                let replacing = self.overlays.markdown_file_picker_replaces.take();
                self.overlays.markdown_file_picker = None;
                self.overlays.workflow_file_picker = false;
                self.overlays.workflow_editor_file_picker = false;
                self.restore_active_terminal_focus();
                if editing_workflow {
                    self.finish_workflow_editor_file_pick(path, ctx);
                } else {
                    self.finish_markdown_file_pick(path, replacing, selecting_workflow, ctx);
                }
            }
            Some(MarkdownPickerOutcome::Cancelled) => {
                self.close_markdown_file_picker(ctx);
            }
            Some(MarkdownPickerOutcome::Pending) | None => {}
        }
    }

    fn finish_markdown_file_pick(
        &mut self,
        path: std::path::PathBuf,
        replacing: Option<TabId>,
        selecting_workflow: bool,
        ctx: &egui::Context,
    ) {
        if selecting_workflow {
            if self.automation_javascript_enabled() {
                self.queue_automation_command(crate::automation::NativeCommand::CaptureWorkflow(
                    crate::automation::SelectedWorkflow(path),
                ));
            } else {
                tracing::warn!("workflow selection refused while JavaScript is disabled");
            }
        } else {
            self.state
                .dispatch(picked_file_command(path, replacing), ctx);
        }
    }

    fn finish_workflow_editor_file_pick(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        self.state
            .dispatch(AppCommand::OpenJavaScriptWorkflowSource { path }, ctx);
    }

    fn port_forward_direction_label(direction: SshPortForwardDirection) -> &'static str {
        match direction {
            SshPortForwardDirection::Local => "Local",
            SshPortForwardDirection::Remote => "Remote",
        }
    }

    fn port_forward_source_label(source: SshPortForwardSource) -> &'static str {
        match source {
            SshPortForwardSource::Profile => "Profile",
            SshPortForwardSource::Ephemeral => "Ephemeral",
        }
    }

    fn port_forward_state_label(state: SshPortForwardState) -> &'static str {
        match state {
            SshPortForwardState::Active => "Active",
            SshPortForwardState::Failed => "Failed",
        }
    }

    fn port_forward_count_label(count: usize) -> Option<String> {
        (count > 0).then(|| {
            if count == 1 {
                "1 active forward".to_owned()
            } else {
                format!("{count} active forwards")
            }
        })
    }

    fn with_port_forward_row<R>(
        ui: &mut egui::Ui,
        forward: &SshPortForwardRuntime,
        render: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let id = ui.id().with((
            "ssh-port-forward-row",
            forward.direction() == SshPortForwardDirection::Local,
            forward.bind_host(),
            forward.bind_port(),
        ));
        ui.scope_builder(egui::UiBuilder::new().id(id), render)
    }

    fn show_port_forward_manager(&mut self, ctx: &egui::Context, content_rect: egui::Rect) {
        let Some(manager) = self.overlays.port_forward_manager.as_mut() else {
            return;
        };
        let Some(session) = self.state.session_tab_mut(manager.tab) else {
            self.overlays.port_forward_manager = None;
            return;
        };
        let available = session.live_port_forwarding_available();
        let forwards = session.port_forwards();
        let mut close_requested = false;
        let mut add_requested = false;
        let mut remove_requested: Option<SshPortForwardRuntime> = None;
        let width = (content_rect.width() - 32.0).clamp(360.0, 520.0);
        let height = (content_rect.height() - 24.0).clamp(280.0, 520.0);
        crate::software_background::show_modal_with_nested_frame(
            ctx,
            egui::Modal::new(egui::Id::new(("port_forward_manager", manager.tab)))
                .backdrop_color(egui::Color32::from_black_alpha(128)),
            |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.set_max_width(width);
                        ui.set_max_height(height);
                        ui.horizontal(|ui| {
                            ui.heading("Port Forward Manager");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if action_button(ui, ActionButtonRole::Secondary, "Close").clicked() {
                                        close_requested = true;
                                    }
                                },
                            );
                        });
                        ui.label(
                            egui::RichText::new(
                                "Live-only SSH forwards for this tab. Overlay-added mappings never change the saved profile.",
                            )
                            .small()
                            .color(theme::TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{}/{} recorded mappings. Pending additions also reserve slots; remove an active or failed mapping to make room.",
                                forwards.len(),
                                festerm_ssh::MAX_SSH_PORT_FORWARD_ENTRIES,
                            ))
                            .small()
                            .color(theme::TEXT_SECONDARY),
                        );
                        if let Some(error) = &manager.error {
                            ui.add_space(6.0);
                            ui.colored_label(theme::STATUS_ERROR, error);
                        }
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("CURRENT FORWARDS")
                                .size(10.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(4.0);
                        if !available {
                            ui.label(
                                egui::RichText::new(
                                    "Port forwarding is available only while this SSH session is connected.",
                                )
                                .color(theme::TEXT_SECONDARY),
                            );
                        } else if forwards.is_empty() {
                            ui.label(
                                egui::RichText::new("No live port forwards yet.")
                                    .color(theme::TEXT_SECONDARY),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt(("port_forward_manager_list", manager.tab))
                                .max_height((height * 0.45).max(140.0))
                                .show(ui, |ui| {
                                    for (index, forward) in forwards.iter().enumerate() {
                                        if index > 0 {
                                            ui.add_space(8.0);
                                        }
                                        Self::with_port_forward_row(ui, forward, |ui| {
                                        egui::Frame::new()
                                            .fill(theme::SURFACE_TAB_ACTIVE)
                                            .stroke(egui::Stroke::new(
                                                1.0,
                                                theme::BORDER_SUBTLE,
                                            ))
                                            .corner_radius(6.0)
                                            .inner_margin(egui::Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            Self::port_forward_direction_label(
                                                                forward.direction(),
                                                            ),
                                                        )
                                                        .strong(),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{}:{}",
                                                            forward.bind_host(),
                                                            forward.bind_port()
                                                        ))
                                                        .color(theme::TEXT_SECONDARY),
                                                    );
                                                    ui.label("→");
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{}:{}",
                                                            forward.destination_host(),
                                                            forward.destination_port()
                                                        ))
                                                        .color(theme::TEXT_SECONDARY),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .button(format!(
                                                                    "Remove forward {}:{}",
                                                                    forward.bind_host(),
                                                                    forward.bind_port()
                                                                ))
                                                                .clicked()
                                                            {
                                                                remove_requested =
                                                                    Some(forward.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.add_space(4.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            Self::port_forward_source_label(
                                                                forward.source(),
                                                            ),
                                                        )
                                                        .size(11.0)
                                                        .color(theme::TEXT_MUTED),
                                                    );
                                                    let state_color = match forward.state() {
                                                        SshPortForwardState::Active => {
                                                            theme::STATUS_RUNNING
                                                        }
                                                        SshPortForwardState::Failed => {
                                                            theme::STATUS_ERROR
                                                        }
                                                    };
                                                    ui.colored_label(
                                                        state_color,
                                                        Self::port_forward_state_label(
                                                            forward.state(),
                                                        ),
                                                    );
                                                    if let Some(reason) = forward.failure_reason() {
                                                        ui.label(
                                                            egui::RichText::new(reason)
                                                                .size(11.0)
                                                                .color(theme::TEXT_SECONDARY),
                                                        );
                                                    }
                                                });
                                            });
                                        });
                                    }
                                });
                        }
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("ADD LIVE FORWARD")
                                .size(10.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "New forwards listen on 127.0.0.1 by default. Choosing another listening address can expose the port to other computers.",
                            )
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(8.0);
                        ui.add_enabled_ui(available, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Listen on");
                                ui.radio_value(
                                    &mut manager.draft.direction,
                                    ConfigPortForwardDirection::Local,
                                    "This computer",
                                );
                                ui.radio_value(
                                    &mut manager.draft.direction,
                                    ConfigPortForwardDirection::Remote,
                                    "SSH server",
                                );
                            });
                            ui.horizontal(|ui| {
                                let label = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Listening address")
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                let field = ui.add(
                                    egui::TextEdit::singleline(&mut manager.draft.bind_host)
                                        .id_salt(("port_forward_bind_host", manager.tab))
                                        .desired_width(180.0),
                                );
                                let field = field.labelled_by(label.id);
                                if manager.request_focus {
                                    field.request_focus();
                                    manager.request_focus = false;
                                }
                            });
                            ui.horizontal(|ui| {
                                let label = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Listening port")
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut manager.draft.bind_port)
                                        .id_salt(("port_forward_bind_port", manager.tab))
                                        .desired_width(120.0),
                                )
                                .labelled_by(label.id);
                            });
                            ui.horizontal(|ui| {
                                let label = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Destination address")
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut manager.draft.destination_host,
                                    )
                                    .id_salt(("port_forward_destination_host", manager.tab))
                                    .desired_width(180.0),
                                )
                                .labelled_by(label.id);
                            });
                            ui.horizontal(|ui| {
                                let label = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Destination port")
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut manager.draft.destination_port,
                                    )
                                    .id_salt(("port_forward_destination_port", manager.tab))
                                    .desired_width(120.0),
                                )
                                .labelled_by(label.id);
                            });
                            ui.add_space(6.0);
                            if action_button(ui, ActionButtonRole::Secondary, "Add live forward").clicked() {
                                add_requested = true;
                            }
                        });
                    });
            },
        );

        if close_requested {
            self.close_port_forward_manager(ctx);
            return;
        }
        if let Some(forward) = remove_requested {
            manager.error = session
                .remove_port_forward(
                    forward.direction(),
                    forward.bind_host(),
                    forward.bind_port(),
                )
                .err()
                .map(|error| error.to_string());
            ctx.request_repaint();
        }
        if add_requested {
            match manager.draft.build() {
                Ok(forward) => match session.add_port_forward(&forward) {
                    Ok(()) => {
                        manager.error = None;
                        manager.draft.reset();
                    }
                    Err(error) => manager.error = Some(error.to_string()),
                },
                Err(error) => manager.error = Some(error),
            }
            ctx.request_repaint();
        }
    }

    /// Renders the find bar as a foreground overlay above the terminal
    /// viewport (`content_rect`) without altering `CentralPanel` layout or
    /// grid dimensions.
    fn show_terminal_find_bar(&mut self, ctx: &egui::Context, content_rect: egui::Rect) {
        let active = self.state.active();
        let Some(session) = self.state.session_tab_mut(active) else {
            return;
        };
        if !session.search.is_open() {
            return;
        }
        if let Some(delay) = session
            .search
            .refresh_if_stale(&session.terminal, Instant::now())
        {
            ctx.request_repaint_after(delay);
        }
        let area_id = egui::Id::new(("terminal_find_bar", active));
        let query_id = egui::Id::new(("terminal_find_query", active));
        let mut close_requested = false;
        egui::Area::new(area_id)
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(
                content_rect.right() - 320.0,
                content_rect.top() + 8.0,
            ))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.horizontal(|ui| {
                        let label = ui.add(egui::Label::new("Find:").selectable(false));
                        let mut query = session.search.query().to_owned();
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut query)
                                .id(query_id)
                                .hint_text("Search terminal…")
                                .desired_width(140.0),
                        );
                        let response = response.labelled_by(label.id);
                        if session.search.take_focus_request() {
                            response.request_focus();
                        }
                        let mut jump_to: Option<usize> = None;
                        if response.changed() {
                            session.search.set_query(&session.terminal, query);
                            jump_to = session.search.current_match_row();
                        }
                        let enter_pressed = response.has_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if enter_pressed {
                            session.search.refresh_pending(&session.terminal);
                            if ui.input(|input| input.modifiers.shift) {
                                session.search.retreat();
                            } else {
                                session.search.advance();
                            }
                            jump_to = session.search.current_match_row();
                        }
                        if let Some(row) = jump_to {
                            session.view.reveal_document_row(&session.terminal, row);
                        }
                        if response.has_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Escape))
                        {
                            close_requested = true;
                        }
                        ui.label(if session.search.has_query() {
                            match session.search.current_position() {
                                Some(position) => {
                                    format!("{position} of {}", session.search.match_count())
                                }
                                None => "No matches".to_owned(),
                            }
                        } else {
                            String::new()
                        });
                        if action_button_sized(
                            ui,
                            egui::vec2(24.0, 24.0),
                            ActionButtonRole::Secondary,
                            "\u{2191}",
                        )
                        .clicked()
                        {
                            session.search.refresh_pending(&session.terminal);
                            session.search.retreat();
                            jump_to = session.search.current_match_row();
                        }
                        if action_button_sized(
                            ui,
                            egui::vec2(24.0, 24.0),
                            ActionButtonRole::Secondary,
                            "\u{2193}",
                        )
                        .clicked()
                        {
                            session.search.refresh_pending(&session.terminal);
                            session.search.advance();
                            jump_to = session.search.current_match_row();
                        }
                        if let Some(row) = jump_to {
                            session.view.reveal_document_row(&session.terminal, row);
                        }
                        if action_button_sized(
                            ui,
                            egui::vec2(24.0, 24.0),
                            ActionButtonRole::Secondary,
                            "\u{2715}",
                        )
                        .clicked()
                        {
                            close_requested = true;
                        }
                    });
                });
            });
        if close_requested {
            self.close_terminal_search(ctx);
        }
    }

    /// Builds this frame's chip view models. Stable tab identity (label)
    /// always leads; a non-empty terminal-provided title is shown only as
    /// secondary metadata (`docs/gui-design.md` "Identity precedence").
    fn chip_view_models(&self) -> (Vec<ChipViewModel>, ChipId) {
        let mut chips: Vec<ChipViewModel> = self
            .state
            .tabs()
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let (primary, secondary, status) = match &tab.content {
                    TabContent::Launcher => (
                        "New Session".to_owned(),
                        Some("Launcher".to_owned()),
                        ChipStatus::Neutral,
                    ),
                    TabContent::Settings => (
                        "Settings".to_owned(),
                        Some("Application".to_owned()),
                        ChipStatus::Neutral,
                    ),
                    TabContent::Profiles => (
                        "Profiles".to_owned(),
                        Some("Application".to_owned()),
                        ChipStatus::Neutral,
                    ),
                    TabContent::MarkdownViewer(tab) => (
                        tab.title().to_owned(),
                        Some(tab.chip_secondary().to_owned()),
                        ChipStatus::Neutral,
                    ),
                    // The chip is where an editor with unsaved changes is
                    // noticed from another tab, so it carries the document's
                    // severity rather than a flat neutral dot (ADR 0034 §8).
                    TabContent::TextEditor(tab) => (
                        tab.title().to_owned(),
                        Some(tab.origin_label().to_owned()),
                        tab.chip_status(self.state.documents()),
                    ),
                    TabContent::SshAuthenticationRequired(tab) => (
                        tab.alias.as_ref().map_or_else(
                            || tab.profile.identifier().to_owned(),
                            |alias| alias.as_str().to_owned(),
                        ),
                        Some(format!(
                            "SSH authentication required · {}:{}",
                            tab.profile.host(),
                            tab.profile.port()
                        )),
                        ChipStatus::Neutral,
                    ),
                    TabContent::SftpAuthenticationRequired(tab) => (
                        tab.alias.as_ref().map_or_else(
                            || tab.profile.identifier().to_owned(),
                            |alias| alias.as_str().to_owned(),
                        ),
                        Some(format!(
                            "SFTP authentication required · {}:{}",
                            tab.profile.host(),
                            tab.profile.port()
                        )),
                        ChipStatus::Neutral,
                    ),
                    TabContent::SftpFileManagerAuthenticationRequired(tab) => (
                        tab.target.label.clone(),
                        Some(format!(
                            "GUI SFTP authentication required · {}:{}",
                            tab.target.host, tab.target.port
                        )),
                        ChipStatus::Neutral,
                    ),
                    TabContent::SftpFileManager(tab) => (
                        tab.label.clone(),
                        Some(tab.connection_description().to_owned()),
                        ChipStatus::Neutral,
                    ),
                    TabContent::PowerShell(tab) => (
                        tab.title(),
                        Some(format!("Structured PSRP · {}", tab.state().label())),
                        match tab.state() {
                            crate::powershell::PowerShellState::Connecting
                            | crate::powershell::PowerShellState::Closing => ChipStatus::Starting,
                            crate::powershell::PowerShellState::Ready => ChipStatus::Connected,
                            crate::powershell::PowerShellState::Running
                            | crate::powershell::PowerShellState::Cancelling => {
                                ChipStatus::Connected
                            }
                            crate::powershell::PowerShellState::Failed => ChipStatus::Failed,
                            crate::powershell::PowerShellState::Closed => ChipStatus::Exited,
                            crate::powershell::PowerShellState::Setup => ChipStatus::Neutral,
                        },
                    ),
                    TabContent::Enterprise(tab) => (
                        "Enterprise".to_owned(),
                        Some(tab.status_label().to_owned()),
                        if tab.is_busy() {
                            ChipStatus::Starting
                        } else {
                            ChipStatus::Neutral
                        },
                    ),
                    TabContent::RemoteSessions(tab) => (
                        "Remote Sessions".to_owned(),
                        Some(tab.status_label().to_owned()),
                        if tab.is_busy() {
                            ChipStatus::Starting
                        } else {
                            ChipStatus::Neutral
                        },
                    ),
                    TabContent::Session(session) => {
                        let dynamic_title = session.terminal.title();
                        let secondary = session
                            .dynamic_secondary()
                            .or_else(|| {
                                (!dynamic_title.is_empty())
                                    .then(|| Self::display_secondary(dynamic_title))
                            })
                            .or_else(|| session.launch_secondary.clone());
                        (session.label.clone(), secondary, session.chip_status())
                    }
                };
                let renamable = matches!(tab.content, TabContent::Session(_));
                // ADR 0033: the singleton application surfaces stay in the
                // window that opened them - every window can open its own
                // Launcher/Settings/Profiles, so moving one between windows
                // would only take a surface away from its source window.
                let movable_across_windows = tab.content.movable_across_windows();
                let has_unread_output = tab.id != self.state.active()
                    && matches!(
                        &tab.content,
                        TabContent::Session(session) if session.has_new_output_since_active
                    );
                ChipViewModel {
                    id: ChipId(tab.id.chip_id()),
                    panes: Vec::new(),
                    primary,
                    recording: matches!(
                        &tab.content,
                        TabContent::Session(session)
                            if self.recording_view.active.is_some()
                                && session.controller.recording_id() == self.recording_view.active
                    ),
                    secondary,
                    status,
                    closable: true,
                    renamable,
                    has_explicit_alias: matches!(&tab.content, TabContent::Session(session) if session.can_use_default_name()),
                    movable_across_windows,
                    quick_switch_number: crate::keyboard::QUICK_ACTIONS
                        .get(index)
                        .filter(|action| {
                            self.state
                                .keyboard_bindings()
                                .effective(**action, cfg!(target_os = "macos"))
                                == action.default_chord(cfg!(target_os = "macos"))
                        })
                        .map(|_| (index + 1) as u8),
                    has_unread_output,
                }
            })
            .collect();
        let members: std::collections::HashMap<_, _> = chips
            .iter()
            .map(|chip| {
                (
                    chip.id,
                    (
                        chip.primary.clone(),
                        chip.status,
                        chip.has_unread_output,
                        chip.recording,
                    ),
                )
            })
            .collect();
        let visible = self.state.presentation_tabs();
        chips.retain(|chip| visible.iter().any(|id| id.chip_id() == chip.id.0));
        for (index, chip) in chips.iter_mut().enumerate() {
            let view = TabId::from_chip_id(chip.id.0);
            if let Some(group) = self.state.pane_group(view) {
                chip.id = ChipId(self.state.presentation_chip(view).chip_id());
                chip.primary = group.label.clone();
                chip.secondary = Some("Pane group".into());
                let positions = crate::desktop_panes::geometry(
                    &group.tree,
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 1000.0)),
                    1.0,
                );
                chip.panes = positions
                    .into_iter()
                    .map(|(view, rect)| {
                        let (label, status, unread, recording) = members
                            .get(&ChipId(view.chip_id()))
                            .expect("live group view has a chip model");
                        let surface = self.state.tabs().iter().find(|tab| tab.id == view).map_or(
                            "View",
                            |tab| match &tab.content {
                                TabContent::Session(session) => {
                                    match &session.inspector_transport {
                                        InspectorTransport::Local { .. } => "Local",
                                        InspectorTransport::Ssh { .. } => "SSH",
                                        InspectorTransport::Sftp { .. } => "SFTP",
                                        InspectorTransport::Serial { .. } => "Serial",
                                        InspectorTransport::DevTunnel { .. } => "Dev Tunnel",
                                        #[cfg(feature = "javascript-program-dev")]
                                        InspectorTransport::JavaScript { .. } => "JavaScript",
                                    }
                                }
                                TabContent::TextEditor(_) => "Document",
                                TabContent::MarkdownViewer(_) => "Markdown",
                                TabContent::SftpFileManager(_) => "Files",
                                _ => "Authentication",
                            },
                        );
                        chrome::PaneMemberViewModel {
                            id: ChipId(view.chip_id()),
                            label: label.clone(),
                            recording: *recording,
                            surface,
                            status: *status,
                            focused: group.focused == view,
                            unread: *unread,
                            bounds: rect,
                        }
                    })
                    .collect();
                chip.recording = chip.panes.iter().any(|pane| pane.recording);
                chip.movable_across_windows = false;
                chip.renamable = true;
                chip.has_explicit_alias = false;
                chip.closable = true;
                chip.has_unread_output = group.tree.views().iter().any(|id| {
                    self.state
                        .session_tab(*id)
                        .is_some_and(|s| s.has_new_output_since_active)
                });
            }
            chip.quick_switch_number = crate::keyboard::QUICK_ACTIONS
                .get(index)
                .filter(|action| {
                    self.state
                        .keyboard_bindings()
                        .effective(**action, cfg!(target_os = "macos"))
                        == action.default_chord(cfg!(target_os = "macos"))
                })
                .map(|_| (index + 1) as u8);
        }
        let active = self.state.presentation_chip(self.state.active());
        (chips, ChipId(active.chip_id()))
    }

    /// Right-side session inspector (`docs/gui-design.md` "Application chrome
    /// and session context"): hidden by default, and shows only content-free
    /// connection state and diagnostics for the active session. It never
    /// hosts Settings.
    fn show_session_inspector(
        &self,
        context: &egui::Context,
        content_rect: egui::Rect,
        close_requested: bool,
    ) -> Option<InspectorAction> {
        let TabContent::Session(session) = &self.state.active_tab().content else {
            return None;
        };
        let tab = self.state.active();
        // Append the terminal view's own per-frame render diagnostics
        // (frame time, input->paint submission latency, dirty rows) after
        // the session/PTY line, so a slow-rendering report can be
        // diagnosed from the Inspector alone rather than needing extra
        // instrumentation.
        let diagnostics = session
            .view
            .diagnostics_summary(&session.controller.diagnostics_line());
        let grid = session.view.dimensions_label();
        let terminal_title =
            (!session.terminal.title().is_empty()).then(|| session.terminal.title());
        let status = session.status_bar_label();
        let chip_status = session.chip_status();
        let transport = match &session.inspector_transport {
            InspectorTransport::DevTunnel {
                host,
                port,
                account,
            } => TransportFacts::DevTunnel {
                host,
                port: *port,
                account: account.as_ref().map(|(id, login)| (*id, login.as_str())),
            },
            InspectorTransport::Local { .. } => TransportFacts::Local,
            #[cfg(feature = "javascript-program-dev")]
            InspectorTransport::JavaScript { name } => TransportFacts::JavaScript { name },
            InspectorTransport::Ssh {
                username,
                host,
                port,
                ..
            } => TransportFacts::Ssh {
                username,
                host,
                port: *port,
            },
            InspectorTransport::Sftp {
                username,
                host,
                port,
                ..
            } => TransportFacts::Sftp {
                username,
                host,
                port: *port,
            },
            InspectorTransport::Serial {
                device,
                baud_rate,
                data_bits,
                parity,
                stop_bits,
                flow_control,
            } => TransportFacts::Serial {
                device,
                baud_rate: *baud_rate,
                data_bits: serial_data_bits_label(*data_bits),
                parity: serial_parity_label(*parity),
                stop_bits: serial_stop_bits_label(*stop_bits),
                flow_control: serial_flow_control_label(*flow_control),
            },
        };
        let persistent_session = match &session.inspector_transport {
            InspectorTransport::Local {
                persistence: Some(persistence),
            }
            | InspectorTransport::Ssh {
                persistence: Some(persistence),
                ..
            } => Some(crate::inspector::PersistentSessionFacts {
                provider_label: persistence.provider_label,
                session_name: &persistence.session_name,
            }),
            InspectorTransport::Local { .. }
            | InspectorTransport::Ssh { .. }
            | InspectorTransport::Sftp { .. }
            | InspectorTransport::Serial { .. } => None,
            InspectorTransport::DevTunnel { .. } => None,
            #[cfg(feature = "javascript-program-dev")]
            InspectorTransport::JavaScript { .. } => None,
        };
        let type_label = match session.inspector_transport {
            InspectorTransport::DevTunnel { .. } => "Dev Tunnel",
            InspectorTransport::Local { .. } => "Local shell",
            InspectorTransport::Ssh { .. } => "SSH",
            InspectorTransport::Sftp { .. } => "SFTP",
            InspectorTransport::Serial { .. } => "Serial",
            #[cfg(feature = "javascript-program-dev")]
            InspectorTransport::JavaScript { .. } => "JavaScript terminal program",
        };
        let state_message = match chip_status {
            ChipStatus::Failed => Some(match session.inspector_transport {
                InspectorTransport::DevTunnel { .. } => "Dev Tunnel connection refused. Verify host binding, the same unattached session generation and a fresh scoped connect token; reopen explicitly. No automatic reconnect.",
                InspectorTransport::Local { .. } => {
                    "The local shell could not start. Review Diagnostics for the failure detail."
                }
                InspectorTransport::Ssh { .. } => {
                    "The SSH session could not start. Review Diagnostics for the failure detail."
                }
                InspectorTransport::Sftp { .. } => {
                    "The SFTP session could not start. Review Diagnostics for the failure detail."
                }
                InspectorTransport::Serial { .. } => {
                    "The serial session could not start. Review Diagnostics for the failure detail."
                }
                #[cfg(feature = "javascript-program-dev")]
                InspectorTransport::JavaScript { .. } => {
                    "The JavaScript program could not start. Review Diagnostics for the failure detail."
                }
            }),
            ChipStatus::Disconnected => session
                .recovery_retry_message()
                .or(Some("The connection has been lost.")),
            ChipStatus::Exited => Some("The session has exited."),
            ChipStatus::Reconnecting => Some(if persistent_session.is_some() {
                "Attempting to resume the durable remote session."
            } else {
                "Attempting to reconnect to the host."
            }),
            ChipStatus::AuthRequired => Some("Authentication is required to continue."),
            // The Session Inspector only ever describes sessions, so a
            // document's states cannot arrive here.
            ChipStatus::Starting
            | ChipStatus::Connected
            | ChipStatus::Neutral
            | ChipStatus::DocumentSaved
            | ChipStatus::DocumentUnsaved
            | ChipStatus::DocumentConflict => None,
        };
        let recorder = session
            .controller
            .input_recorder
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let input_recording = recorder.recording();
        let input_report = recorder.report();
        drop(recorder);
        crate::inspector::show(
            context,
            content_rect,
            InspectorContent {
                subject_id: tab.chip_id(),
                identity: &session.label,
                type_label,
                state: status,
                state_message,
                state_color: chip_status.color(),
                grid: grid.as_deref(),
                terminal_title,
                profile: session.profile_identifier.as_deref(),
                transport,
                trust_fingerprint: session
                    .host_key_prompt()
                    .map(|prompt| prompt.sha256_fingerprint()),
                diagnostics: &diagnostics,
                startup_attempt: session
                    .controller
                    .startup_diagnostics()
                    .and(session.controller.automation_instance()),
                startup_diagnostics_available: session.controller.startup_diagnostics().is_some(),
                input_recording,
                input_report: &input_report,
                reconnect_available: session.reconnect_available(),
                open_sftp_available: matches!(
                    session.inspector_transport,
                    InspectorTransport::Ssh { .. }
                ),
                persistent_session,
            },
            close_requested,
        )
    }

    /// Bottom application status bar. Session identity remains in the chip;
    /// this footer shows only sourced grid/locality facts and transport state.
    /// Application surfaces keep the same 24 px geometry with empty content.
    fn show_status_bar(&self, ui: &mut egui::Ui) {
        let show_session_details = self.state.show_session_details();
        let mode = match &self.state.active_tab().content {
            TabContent::TextEditor(tab) => tab.vi_mode_label(),
            _ => None,
        };
        let show_durable_session = self.state.show_durable_session_in_status_bar();
        let mut durable_session = None;
        // Held here rather than built in the arm below because the editor's
        // context is a sentence about this document, not a fixed word.
        let editor_context = match &self.state.active_tab().content {
            TabContent::TextEditor(tab) => Some(tab.status_bar_language(self.state.documents())),
            _ => None,
        };
        let (context, dimensions, system, status, status_label, detail, port_forwards) =
            match &self.state.active_tab().content {
                TabContent::Launcher
                | TabContent::Settings
                | TabContent::Profiles
                | TabContent::SshAuthenticationRequired(_)
                | TabContent::SftpAuthenticationRequired(_)
                | TabContent::SftpFileManagerAuthenticationRequired(_) => {
                    (None, None, None, ChipStatus::Neutral, "", None, None)
                }
                TabContent::PowerShell(tab) => (
                    Some("PowerShell"),
                    None,
                    Some(std::borrow::Cow::Owned(format!(
                        "Structured PSRP · {}",
                        tab.title()
                    ))),
                    match tab.state() {
                        crate::powershell::PowerShellState::Connecting
                        | crate::powershell::PowerShellState::Closing => ChipStatus::Starting,
                        crate::powershell::PowerShellState::Ready
                        | crate::powershell::PowerShellState::Running
                        | crate::powershell::PowerShellState::Cancelling => ChipStatus::Connected,
                        crate::powershell::PowerShellState::Failed => ChipStatus::Failed,
                        crate::powershell::PowerShellState::Closed => ChipStatus::Exited,
                        crate::powershell::PowerShellState::Setup => ChipStatus::Neutral,
                    },
                    tab.state().label(),
                    None,
                    None,
                ),
                TabContent::Enterprise(tab) => (
                    Some("Enterprise"),
                    None,
                    None,
                    if tab.is_busy() {
                        ChipStatus::Starting
                    } else {
                        ChipStatus::Neutral
                    },
                    tab.status_label(),
                    None,
                    None,
                ),
                TabContent::RemoteSessions(tab) => (
                    Some("Remote Sessions"),
                    None,
                    None,
                    if tab.is_busy() {
                        ChipStatus::Starting
                    } else {
                        ChipStatus::Neutral
                    },
                    tab.status_label(),
                    None,
                    None,
                ),
                // Same reasoning as the file manager below: the viewer has
                // source locality, encoding, and a read-only/stale state to
                // report, which is exactly what the mockup's `.fmd-status`
                // shows. Reporting it here instead of in a viewer-owned
                // footer keeps one status band in the window.
                // The editor reports the same kinds of fact as the viewer,
                // plus where the caret is and how large the buffer is, which
                // is what the mockup's status band shows (ADR 0034 §8).
                TabContent::TextEditor(tab) => (
                    editor_context.as_deref(),
                    Some(tab.status_bar_position()),
                    Some(std::borrow::Cow::Owned(
                        tab.status_bar_encoding(self.state.documents()),
                    )),
                    tab.chip_status(self.state.documents()),
                    tab.status_bar_label(self.state.documents()),
                    Some(tab.status_bar_size(self.state.documents())),
                    None,
                ),
                TabContent::MarkdownViewer(tab) => (
                    Some(tab.status_bar_context()),
                    None,
                    Some(std::borrow::Cow::Borrowed(tab.status_bar_encoding())),
                    tab.status_bar_status(),
                    tab.status_bar_label(),
                    None,
                    None,
                ),
                // The file manager has no terminal grid to report, but it
                // does have two endpoints and a transport state, so it fills
                // the bar the way the mockup's `.fsftp-statusline` does
                // rather than leaving 24px of empty chrome under the panes.
                TabContent::SftpFileManager(tab) => (
                    Some(tab.kind_label()),
                    None,
                    Some(std::borrow::Cow::Owned(tab.status_bar_endpoints())),
                    tab.chip_status(),
                    tab.status_bar_label(),
                    None,
                    None,
                ),
                TabContent::Session(session) => {
                    let status = session.chip_status();
                    // Durable identity is a separate question from the
                    // chip's detail, so this is gated on its own preference
                    // and may appear alongside `detail` rather than
                    // replacing it (feature request #168).
                    if show_durable_session {
                        durable_session = session.durable_session_label();
                    }
                    // Only relocate the detail here while chips are compact
                    // (`docs/gui-design.md` "Show session details in
                    // chips"): when chips already show it, repeating it in
                    // the status bar would duplicate stable session
                    // identity/title instead of merely relocating it.
                    let detail = (!show_session_details)
                        .then(|| {
                            let dynamic_title = session.terminal.title();
                            session
                                .dynamic_secondary()
                                .or_else(|| {
                                    (!dynamic_title.is_empty())
                                        .then(|| Self::display_secondary(dynamic_title))
                                })
                                .or_else(|| session.launch_secondary.clone())
                        })
                        .flatten();
                    (
                        session.view.rectangle_copy_status(),
                        session.view.dimensions_label(),
                        Some(std::borrow::Cow::Borrowed(session.system_label())),
                        status,
                        session.status_bar_label(),
                        detail,
                        Self::port_forward_count_label(session.active_port_forward_count()),
                    )
                }
            };
        egui::Panel::bottom("status_bar")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                crate::software_background::show_frame(
                    ui,
                    egui::Frame::new().fill(theme::SURFACE_WINDOW),
                    |ui| {
                        // Preserve the full-width stretch previously supplied by Panel's frame.
                        ui.set_min_width(ui.available_width());
                        festerm_ui_egui::statusbar::show(
                            ui,
                            festerm_ui_egui::statusbar::StatusBarContent {
                                mode,
                                context,
                                dimensions: dimensions.as_deref(),
                                system: system.as_deref(),
                                status,
                                status_label,
                                detail: detail.as_deref(),
                                durable_session: durable_session.as_deref(),
                                port_forwards: port_forwards.as_deref(),
                            },
                        )
                    },
                );
            });
    }

    /// Shows the openssh-style host-key verification prompt only for the
    /// active SSH tab, rendered pty-styled (monospace, terminal background)
    /// in place of the terminal content — there is no real PTY output yet at
    /// this point in the connection — with keyboard-driven `[y/N]` capture
    /// instead of buttons, mirroring `ssh`'s own
    /// "Are you sure you want to continue connecting (yes/no)?" prompt. The
    /// returned command is dispatched after UI construction, so pressing a
    /// key only signals the SSH worker and never waits for network I/O on
    /// the GUI thread.
    fn show_host_key_prompt_ui(
        ui: &mut egui::Ui,
        tab_id: TabId,
        prompt: &HostKeyPrompt,
    ) -> Option<AppCommand> {
        if prompt.is_key_change() {
            return Self::show_changed_host_key_prompt_ui(ui, tab_id, prompt);
        }
        if !festerm_ui_egui::terminal_fonts_installed(ui.ctx()) {
            // Mirrors `TerminalView`'s own guard: the named terminal font
            // family only becomes usable after egui rebuilds its atlas at
            // the next pass boundary, so skip laying out text with it here.
            festerm_ui_egui::install_terminal_fonts(ui.ctx());
            ui.ctx().request_repaint();
            return None;
        }
        let host_port = Self::canonical_host_port(prompt.host(), prompt.port());
        let fingerprint = prompt.sha256_fingerprint();
        let mut decision = None;
        let font = festerm_ui_egui::terminal_font(festerm_ui_egui::DEFAULT_TERMINAL_FONT_SIZE);
        let mono = |text: String, color: egui::Color32| {
            egui::RichText::new(text).font(font.clone()).color(color)
        };

        egui::Frame::new()
            .fill(theme::SURFACE_TERMINAL)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(mono(
                    format!("The authenticity of host '{host_port}' can't be established."),
                    theme::TEXT_PRIMARY,
                ));
                ui.label(mono(
                    format!("ED25519 key fingerprint is {fingerprint}."),
                    theme::TEXT_PRIMARY,
                ));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(mono(
                        "Are you sure you want to continue connecting (yes/no)? [y/N] ".to_owned(),
                        theme::TEXT_PRIMARY,
                    ));
                    ui.label(mono(
                        screens::pty_cursor_glyph(ui).to_owned(),
                        theme::TEXT_PRIMARY,
                    ));
                });
                ui.add_space(4.0);
                ui.label(mono(
                    "Press 'a' to accept and remember this host for future connections.".to_owned(),
                    theme::TEXT_SECONDARY,
                ));
            });

        // Keyboard-driven, matching the "feel" of a real pty prompt: no
        // terminal view is shown this frame to compete for these keys, so
        // consuming them here is sufficient to capture input without a
        // dedicated focus target.
        ui.ctx().input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::Y) {
                decision = Some(HostKeyTrustDecision::AcceptOnce);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::A) {
                decision = Some(HostKeyTrustDecision::AcceptAndPersist);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::N)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
            {
                decision = Some(HostKeyTrustDecision::Reject);
            }
        });

        decision.map(|decision| AppCommand::ResolveHostKeyTrust {
            tab: tab_id,
            decision,
        })
    }

    /// The changed-key warning path (ADR 0020, `docs/gui-action-graph.md`
    /// `TRUST-04`): a persistent trust record already names a different
    /// fingerprint for this host, so this never offers an ordinary
    /// low-friction Accept Once. The only way to proceed is to type the
    /// literal word `yes` and press Enter, mirroring the raw, unechoed
    /// keystroke capture used by the live SSH password prompt but echoing
    /// what is typed here (it is not secret) so the deliberate act is
    /// visible. Anything else, or Escape, cancels the connection.
    fn show_changed_host_key_prompt_ui(
        ui: &mut egui::Ui,
        tab_id: TabId,
        prompt: &HostKeyPrompt,
    ) -> Option<AppCommand> {
        if !festerm_ui_egui::terminal_fonts_installed(ui.ctx()) {
            festerm_ui_egui::install_terminal_fonts(ui.ctx());
            ui.ctx().request_repaint();
            return None;
        }
        let host_port = Self::canonical_host_port(prompt.host(), prompt.port());
        let fingerprint = prompt.sha256_fingerprint();
        let previous_fingerprint = prompt.previously_trusted_fingerprint().unwrap_or_default();
        let state_id = ui.id().with(("changed_host_key_prompt", tab_id));
        let mut typed: String = ui.data_mut(|data| data.get_temp(state_id).unwrap_or_default());
        let mut decision = None;
        let font = festerm_ui_egui::terminal_font(festerm_ui_egui::DEFAULT_TERMINAL_FONT_SIZE);
        let mono = |text: String, color: egui::Color32| {
            egui::RichText::new(text).font(font.clone()).color(color)
        };

        egui::Frame::new()
            .fill(theme::SURFACE_TERMINAL)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(mono(
                    "@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@".to_owned(),
                    theme::STATUS_ERROR,
                ));
                ui.label(mono(
                    "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @".to_owned(),
                    theme::STATUS_ERROR,
                ));
                ui.label(mono(
                    "@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@".to_owned(),
                    theme::STATUS_ERROR,
                ));
                ui.add_space(4.0);
                ui.label(mono(
                    format!(
                        "The key previously trusted for '{host_port}' was {previous_fingerprint}."
                    ),
                    theme::TEXT_PRIMARY,
                ));
                ui.label(mono(
                    format!("The server now presents a different key: {fingerprint}."),
                    theme::TEXT_PRIMARY,
                ));
                ui.label(mono(
                    "This could mean someone is intercepting this connection, or the host's key was legitimately changed.".to_owned(),
                    theme::TEXT_PRIMARY,
                ));
                ui.add_space(4.0);
                ui.label(mono(
                    "Type 'yes' and press Enter to replace the trusted key and continue, or press Escape to cancel.".to_owned(),
                    theme::TEXT_SECONDARY,
                ));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(mono(format!("> {typed}"), theme::TEXT_PRIMARY));
                    ui.label(mono(
                        screens::pty_cursor_glyph(ui).to_owned(),
                        theme::TEXT_PRIMARY,
                    ));
                });
            });

        let mut submitted = false;
        let mut cancelled = false;
        ui.ctx().input_mut(|input| {
            input.events.retain(|event| match event {
                egui::Event::Text(text) => {
                    typed.push_str(text);
                    false
                }
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    typed.pop();
                    false
                }
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    ..
                } => {
                    submitted = true;
                    false
                }
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } => {
                    cancelled = true;
                    false
                }
                _ => true,
            });
        });

        if cancelled {
            decision = Some(HostKeyTrustDecision::Reject);
        } else if submitted {
            decision = Some(if typed.trim() == "yes" {
                HostKeyTrustDecision::AcceptAndPersist
            } else {
                HostKeyTrustDecision::Reject
            });
        }

        if decision.is_some() {
            ui.data_mut(|data| data.remove_temp::<String>(state_id));
        } else {
            ui.data_mut(|data| data.insert_temp(state_id, typed));
        }

        decision.map(|decision| AppCommand::ResolveHostKeyTrust {
            tab: tab_id,
            decision,
        })
    }

    fn canonical_host_port(host: &str, port: u16) -> String {
        if host.contains(':') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        }
    }
}

impl eframe::App for FesTermApp {
    fn raw_input_hook(&mut self, context: &egui::Context, input: &mut egui::RawInput) {
        if tracing::enabled!(target: "festerm::input_timing", tracing::Level::DEBUG) {
            let movements = input
                .events
                .iter()
                .filter(|event| matches!(event, egui::Event::PointerMoved(_)))
                .count();
            let buttons = input
                .events
                .iter()
                .filter(|event| matches!(event, egui::Event::PointerButton { .. }))
                .count();
            let wheels = input
                .events
                .iter()
                .filter(|event| matches!(event, egui::Event::MouseWheel { .. }))
                .count();
            tracing::debug!(
                target: "festerm::input_timing",
                frame = context.cumulative_frame_nr(),
                movements,
                buttons,
                wheels,
                "delivering native pointer batch to application"
            );
        }
    }

    fn logic(&mut self, context: &egui::Context, frame: &mut eframe::Frame) {
        let timing = tracing::enabled!(target: "festerm::ui_timing", tracing::Level::DEBUG)
            .then(std::time::Instant::now);
        self.frame_logic(context);
        self.sync_native_window_chrome(context, frame);
        self.drive_native_smoke(context);
        if let Some(start) = timing {
            tracing::debug!(
                target: "festerm::ui_timing",
                frame = context.cumulative_frame_nr(),
                logic_ms = start.elapsed().as_secs_f64() * 1000.0,
                "completed application frame logic"
            );
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let timing = tracing::enabled!(target: "festerm::ui_timing", tracing::Level::DEBUG)
            .then(std::time::Instant::now);
        self.ui_content(ui);
        if let Some(start) = timing {
            tracing::debug!(
                target: "festerm::ui_timing",
                frame = ui.ctx().cumulative_frame_nr(),
                ui_ms = start.elapsed().as_secs_f64() * 1000.0,
                "built application UI"
            );
        }
    }
}

impl FesTermApp {
    pub(crate) fn session_recording_allowed(&self) -> bool {
        self.state.session_recording_allowed()
    }

    pub(crate) fn initialize_recording_preference(&self) {
        self.configuration_reloader
            .initialize_recording_preference(self.state.session_recording_allowed());
    }

    pub(crate) fn set_recording_allowed_state(&mut self, enabled: bool, unsaved: bool) {
        self.state.set_session_recording_allowed(enabled);
        self.recording_preference_unsaved = unsaved;
    }

    pub(crate) fn set_session_recording_allowed(&mut self, enabled: bool, context: &egui::Context) {
        self.initialize_recording_preference();
        if !enabled {
            if let Some(recording) = &self.recording_view.capture {
                if let Err(error) = recording.stop(festerm_recording::FinishReason::User) {
                    tracing::error!("Could not stop recording after opt-out: {error}");
                }
            }
            self.configuration_reloader.disable_recording_preference();
        }
        self.state
            .dispatch(AppCommand::SetSessionRecordingAllowed(enabled), context);
        let saved = self.apply_configuration_save(
            self.state
                .configuration()
                .with_interface_settings(self.current_interface_settings()),
            ConfigurationStartupStatus::InterfaceSettingsSaveFailure,
            |reloader, configuration| reloader.save_recording_preference(configuration, enabled),
        );
        if !saved {
            self.configuration_reloader.disable_recording_preference();
            self.state.set_session_recording_allowed(false);
            self.report_configuration_notice(
                "Session recording is off for this run, but the saved preference is unconfirmed and may permit recording after restart.",
            );
        }
        self.recording_preference_unsaved = !saved;
        self.recording_request = Some(crate::application::recording::Request::SetAllowed {
            enabled: enabled && saved,
            unsaved: !saved,
        });
    }

    fn dispatch_recording_command(&mut self, command: AppCommand) {
        use crate::application::recording::Request;
        self.recording_request = Some(match command {
            AppCommand::OpenRecording => Request::Open,
            AppCommand::OpenRecordingSettings => Request::Settings,
            AppCommand::OpenRecordingLibrary => Request::Library,
            _ => unreachable!("only recording commands are routed here"),
        });
    }

    pub(crate) fn set_recording_view(&mut self, view: crate::application::recording::WindowView) {
        self.overlays.recording_modal = view.modal;
        self.state
            .set_recording_auto_enrollment(view.auto_include.clone());
        self.recording_view = view;
    }

    pub(crate) fn take_recording_request(
        &mut self,
    ) -> Option<crate::application::recording::Request> {
        self.recording_request.take()
    }

    pub(crate) fn recording_choices(&self) -> Vec<(TabId, String, bool)> {
        self.state
            .tabs()
            .iter()
            .filter_map(|tab| match &tab.content {
                TabContent::Session(session) if session.recording_eligible() => {
                    Some((tab.id, session.label.clone(), tab.id == self.state.active()))
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn recording_session(&self, id: TabId) -> Option<&crate::tabs::SessionTab> {
        self.state
            .session_tab(id)
            .filter(|session| session.recording_eligible())
    }

    /// Whether `id` is a session that recording refuses because its frozen
    /// ADR 0089 decision enabled inline graphics.
    pub(crate) fn recording_refuses_inline_graphics(&self, id: TabId) -> bool {
        self.state
            .session_tab(id)
            .is_some_and(|session| session.inline_graphics().is_eligible())
    }

    pub(crate) fn recording_active_tab(&self) -> TabId {
        self.state.active()
    }

    pub(crate) fn attach_recording(
        &mut self,
        id: TabId,
        stream: festerm_recording::RecordingStream,
    ) -> bool {
        let Some(session) = self.state.session_tab_mut(id) else {
            return false;
        };
        if !session.recording_eligible() || session.controller.recording_id().is_some() {
            return false;
        }
        session.controller.attach_recording_stream(stream);
        true
    }

    pub(crate) fn detach_recording(&mut self, id: festerm_recording::RecordingId) {
        for (_, session) in self.state.session_tabs_with_id_mut() {
            session.controller.detach_recording_stream(id);
        }
    }

    fn show_recording_status(&mut self, ui: &mut egui::Ui) {
        let Some(label) = self.recording_view.label.clone() else {
            return;
        };
        use crate::application::recording::Request;
        egui::Panel::bottom("recording_status")
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&label);
                    if let Some(recording) = self.recording_view.active {
                        if action_button(ui, ActionButtonRole::Secondary, "Stop recording")
                            .clicked()
                        {
                            self.recording_request = Some(Request::Stop);
                        }
                        if self
                            .recording_session(self.state.active())
                            .is_some_and(|session| {
                                session.controller.recording_id() != Some(recording)
                            })
                            && action_button(
                                ui,
                                ActionButtonRole::Secondary,
                                "Include this session",
                            )
                            .clicked()
                        {
                            self.recording_request = Some(Request::IncludeActive);
                        }
                    } else if self.recording_view.exporting {
                        if action_button(ui, ActionButtonRole::Secondary, "Cancel export").clicked()
                        {
                            self.recording_request = Some(Request::CancelExport);
                        }
                    } else if self.recording_view.preparing {
                        if action_button(ui, ActionButtonRole::Secondary, "Cancel preparation")
                            .clicked()
                        {
                            self.recording_request = Some(Request::Stop);
                        }
                    } else if !self.recording_view.busy
                        && action_button(ui, ActionButtonRole::Secondary, "Dismiss").clicked()
                    {
                        self.recording_request = Some(Request::Dismiss);
                    }
                });
            });
    }

    /// The per-frame, pre-paint work every window does, regardless of whether
    /// it is the root viewport or an additional one (ADR 0032). Split out of
    /// [`eframe::App::logic`] because a secondary window has no
    /// `eframe::Frame` of its own - `Frame`'s fields are private to `eframe`
    /// and it is only ever handed to the root viewport - and because the two
    /// pieces it excludes, native window chrome and native-window smoke, are
    /// deliberately primary-window-only.
    pub(crate) fn document_activation_blocked(&self) -> bool {
        self.window_close_accepted
            || self.overlays.blocks_terminal_input()
            || self.overlays.open_refusal.is_some()
            || self.state.has_pending_open_refusal()
    }

    pub(crate) fn has_local_document(&mut self, path: &std::path::Path) -> bool {
        self.state.local_document_tab(path).is_some()
    }

    pub(crate) fn open_external_document(
        &mut self,
        path: std::path::PathBuf,
        context: &egui::Context,
    ) {
        self.state.dispatch(
            AppCommand::OpenLocalMarkdownFile {
                path,
                replacing: None,
            },
            context,
        );
    }

    pub(crate) fn report_document_activation_error(&mut self, detail: String) {
        if self.overlays.open_refusal.is_some() {
            return;
        }
        self.overlays.open_refusal = Some(crate::overlay_state::OpenRefusalNotice {
            _cleanup_diagnostic: None,
            title: None,
            acknowledgement_path: None,
            name: "Document request".to_owned(),
            path: String::new(),
            headline: "The document request could not be accepted".to_owned(),
            detail,
        });
        self.overlays.open_refusal_focused = false;
    }

    pub(crate) fn set_automation_ime_epoch(
        &mut self,
        epoch: &Arc<festerm_session::AutomationEpoch>,
    ) {
        for (_, session) in self.state.session_tabs_with_id_mut() {
            session.controller.set_automation_ime_epoch(epoch);
        }
    }

    pub(crate) fn frame_logic(&mut self, context: &egui::Context) {
        #[cfg(feature = "local-host-settings")]
        {
            self.local_remote_access.observe_accounts(
                self.state
                    .configuration()
                    .accounts()
                    .iter()
                    .map(|account| desktop_remote_access::HostAccount {
                        account_id: account.account_id(),
                        login: account.login().to_owned(),
                    })
                    .collect(),
            );
            self.local_remote_access
                .observe_share_epoch(self.state.local_share_epoch());
            self.local_remote_access
                .observe_share_targets(self.state.local_share_targets());
            #[cfg(not(test))]
            self.local_remote_access.ensure_startup_observation(context);
            self.local_remote_access.poll(context);
            crate::screens::set_local_remote_access_view(
                context,
                crate::screens::LocalRemoteAccessView {
                    host: self.local_remote_access.view(),
                    targets: self.state.local_share_targets(),
                },
            );
        }
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            self.poll_native_tunnel(context);
            self.poll_tunnel_browser(context);
            self.poll_host_browser(context);
            self.poll_host_discovery(context);
            self.poll_local_hosts(context);
            self.drive_tunnel_reconnects(context);
        }
        if self.role == WindowRole::Primary {
            let notices = self
                .configuration_reloader
                .secret_cleanup_failure()
                .load(Ordering::Acquire);
            self.report_shared_cleanup_failures(notices);
        }
        if context.input(|i| i.viewport().close_requested()) {
            let accepted = self.evaluate_close_request(context);
            // Nothing cancelled the close, so this window really is going
            // away. The primary window's teardown is eframe's; a secondary
            // window's is the composition root's.
            if accepted {
                self.window_close_accepted = true;
                if self.role == WindowRole::Primary && self.native_smoke.is_none() {
                    crate::diagnostics::record_exit_intent(
                        crate::diagnostics::ExitIntent::UserQuit,
                    );
                }
            }
        }
        self.handle_dropped_files(context);
        self.process_pending_password_store(context);
        self.process_terminal_image_copy_result(context);
        self.process_terminal_image_save_result(context);
        self.check_wake_monitor_signal();
        self.pump_all_sessions(context);
        self.state.reprompt_rejected_ssh_passwords(context);
        self.update_window_title(context);
        self.record_window_geometry(context);
        if self.window_close_accepted {
            // The window is going away this frame, so a resize the debounce
            // is still holding has to reach the workspace now or never.
            self.save_pending_geometry();
        }
        self.check_open_documents(context);
    }

    /// Notices outside changes to open files without anybody pressing
    /// Refresh. Every window reconciles the same immutable registrations and
    /// drains worker results; none performs filesystem I/O or owns a poll timer.
    fn check_open_documents(&mut self, context: &egui::Context) {
        let documents = Rc::clone(self.state.documents());
        let regained_focus = context.input(|i| i.viewport().focused).unwrap_or(true);
        let now = Instant::now();
        let changed = documents.borrow_mut().background_tick(
            context,
            now,
            regained_focus && !self.window_was_focused,
        );
        self.window_was_focused = regained_focus;
        if changed {
            context.request_repaint();
        }
        if let Some(delay) = documents.borrow().notice_repaint_after(now) {
            context.request_repaint_after(delay);
        };
    }

    fn drive_native_smoke(&mut self, context: &egui::Context) {
        if let Some(smoke) = self.native_smoke.as_mut() {
            if smoke.finish_if_timed_out(context) {
                return;
            }
            let Some(primary_tab) = self.primary_tab else {
                smoke.fail_startup(
                    context,
                    "native smoke primary tab was not created; startup did not select the controlled smoke fixture",
                );
                return;
            };
            let Some(primary) = self.state.session_tab_mut(primary_tab) else {
                smoke.fail_startup(
                    context,
                    "native smoke primary session is unavailable; smoke driver cannot attach to the controlled fixture",
                );
                return;
            };
            let color_emoji_paints = primary.view.diagnostics().color_emoji_paints;
            smoke.drive(
                context,
                &mut primary.terminal,
                &mut primary.controller,
                color_emoji_paints,
            );
        }
    }

    /// The full chrome/palette/session UI for one frame. Split out from
    /// [`eframe::App::ui`] so headless `egui_kittest` tests can drive it
    /// directly without constructing an `eframe::Frame` (whose fields are
    /// private to `eframe` and not test-constructible).
    pub(crate) fn ui_content(&mut self, ui: &mut egui::Ui) {
        let window_rect = ui.max_rect();
        self.sync_automation_preferences();
        self.image_budget = crate::markdown_images::ImageMemoryBudget::for_context(
            ui.ctx(),
            self.state.image_memory_budget(),
        );
        if !self.terminal_fonts_installed {
            self.terminal_font_generation = festerm_ui_egui::install_terminal_fonts(ui.ctx());
            self.effective_terminal_font = TerminalFontFamily::JetBrainsMono;
            self.terminal_fonts_installed = true;
            // `set_fonts` rebuilds egui's atlas after this pass. A test app
            // can begin directly on a terminal surface (unlike production,
            // which installs in its constructor), so do not request a named
            // family until the following repaint.
            ui.ctx().request_repaint();
            return;
        }
        self.reinstall_terminal_font(ui.ctx());
        self.process_pending_password_store(ui.ctx());
        self.poll_automatic_update_check();
        self.updates.poll();
        self.persist_update_check();
        if matches!(self.updates.status(), UpdateStatus::Failed { .. }) {
            self.update_restart_authorized = false;
            self.update_restart_declined = false;
        }
        if matches!(self.updates.status(), UpdateStatus::Installed(_))
            && self.update_restart_authorized
            && !self.update_restart_declined
            && !self.update_exit_requested
        {
            self.request_update_restart(ui.ctx());
        }
        if self.updates.status().is_busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        // Undecorated windows register resize gestures before nested layouts
        // narrow the root UI. macOS keeps native gesture ownership. Cursor-only
        // feedback runs after the complete frame on all desktop platforms.
        if !cfg!(target_os = "macos") {
            chrome::handle_resize_border(ui);
        }
        self.pane_details_open = self.state.presentation_tabs().iter().any(|id| {
            self.state.pane_group(*id).is_some()
                && chrome::pane_details_open(
                    ui.ctx(),
                    ChipId(self.state.presentation_chip(*id).chip_id()),
                )
        });
        self.handle_native_menu_commands(ui.ctx());
        self.prepare_pane_controls(ui.ctx());
        if self.pane_layout_menu.is_none() && !self.pane_details_open && self.pane_close.is_none() {
            self.handle_shortcuts(ui.ctx());
        } else {
            let deferred_id = Self::ordered_keyboard_events_id(ui.ctx());
            ui.ctx().data_mut(|data| {
                data.remove::<Vec<egui::Event>>(deferred_id);
            });
        }
        self.show_pane_layout_menu(ui.ctx());
        self.show_pane_group_close(ui.ctx());
        let opening_clipboard_confirmation = self.clipboard_confirmation_opening(ui.ctx());
        let terminal_input_target = ((self.terminal_surface_owns_input()
            && !self.overlays.blocks_terminal_input())
            || opening_clipboard_confirmation)
            .then_some(self.state.active())
            .filter(|_| self.pane_layout_menu.is_none());
        if let Some(smoke) = &mut self.native_smoke {
            smoke.observe_palette(self.palette.is_open());
        }
        self.update_native_menu();
        self.sync_port_forward_manager();
        if self.focus_mode && !matches!(self.state.active_tab().content, TabContent::Session(_)) {
            self.focus_mode = false;
        }

        // A destructive confirmation or the About modal owns Escape before
        // the terminal input adapter sees raw events. Backdrop clicks are
        // intentionally ignored. The key is only consumed when some modal
        // overlay is actually open, so other Escape handlers (inspector,
        // chip rename) still see the event when neither applies.
        let modal_owns_escape =
            self.overlays.blocks_terminal_input() && !self.overlays.recording_modal;
        let escape_pressed = modal_owns_escape
            && ui
                .ctx()
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let confirmation_escape = escape_pressed
            && (self.overlays.pending_close.is_some()
                || self.overlays.pending_paste.is_some()
                || self.overlays.pending_file_drop.is_some()
                || self.overlays.pending_settings_reset.is_some()
                || self.overlays.pending_native_termination.is_some()
                || self.overlays.pending_native_takeover.is_some()
                || self.overlays.pending_document_close.is_some()
                || self.overlays.pending_quit.is_some());
        let port_forward_manager_escape =
            escape_pressed && self.overlays.port_forward_manager.is_some();
        let markdown_file_picker_escape =
            escape_pressed && self.overlays.markdown_file_picker.is_some();
        let save_as_picker_escape = escape_pressed && self.overlays.save_as_picker.is_some();
        let about_escape = escape_pressed && self.overlays.about_open;

        if !self.focus_mode {
            let (chips, active_chip) = self.chip_view_models();
            let inspector_open = self.state.inspector_open();
            let inspector_available =
                matches!(self.state.active_tab().content, TabContent::Session(_));
            // Feature request #69: only overlays chip quick-switch numbers
            // while the same modifier the quick-switch shortcut itself uses
            // is currently held, so the visual cue always matches the live
            // shortcut, not just at the moment a chord completes.
            let quick_switch_overlay_active = self.state.quick_switch_overlay()
                && ui.ctx().input(|input| input.modifiers.command);
            let actions = chrome::show(
                ui,
                &chips,
                active_chip,
                inspector_open,
                inspector_available,
                self.state.chip_layout(),
                self.state.show_session_details(),
                quick_switch_overlay_active,
                self.updates.unacknowledged_version(),
            );
            self.dispatch_chrome_actions(actions, &ui.ctx().clone());
            self.pane_details_open = self.state.presentation_tabs().iter().any(|id| {
                self.state.pane_group(*id).is_some()
                    && chrome::pane_details_open(
                        ui.ctx(),
                        ChipId(self.state.presentation_chip(*id).chip_id()),
                    )
            });
        }
        let inspector_open = self.state.inspector_open();
        // Consume Escape before `TerminalView::show` routes raw input so the
        // dismissal key can never leak into Vim, Emacs, or another TUI.
        let inspector_escape = inspector_open
            && ui
                .ctx()
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        // Search's own `TextEdit` consumes Escape itself while focused; this
        // covers Escape pressed after the user clicked back into the
        // terminal without closing the find bar first.
        let search_escape = !inspector_escape
            && matches!(&self.state.active_tab().content, TabContent::Session(session) if session.search.is_open())
            && ui
                .ctx()
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

        if self.state.status_bar_visible() && !self.focus_mode {
            self.show_status_bar(ui);
        }
        self.show_recording_status(ui);

        if let Some(decision) = self
            .palette
            .is_open()
            .then(|| {
                let items = self.palette_items();
                palette::show(ui.ctx(), &mut self.palette, &items)
            })
            .flatten()
        {
            self.palette.close();
            if let Some(id) = decision {
                let context = ui.ctx().clone();
                self.dispatch_palette_selection(id, &context);
            }
        }

        let content_rect = ui.available_rect_before_wrap();
        let mut active_pane_rect = self.prepare_pane_geometry(ui, content_rect);
        let pane_revision = self.state.pane_revision();
        self.show_pane_controls(ui);
        if pane_revision != self.state.pane_revision() {
            active_pane_rect = self.prepare_pane_geometry(ui, content_rect);
        }
        // Rendered before `TerminalView::show_with_options` below: while the
        // find bar is open that call marks `terminal_input_enabled = false`
        // and strips this frame's keyboard/text events from the shared
        // input queue for a full modal-style blackout. The find bar's own
        // `TextEdit` must see its `Text`/`Key` events before that happens,
        // so it renders first even though it paints above the terminal.
        self.show_terminal_find_bar(&ui.ctx().clone(), content_rect);
        // Intercept outside pointer-button events before TerminalView reads
        // them. A foreground Area can paint above the terminal, but it cannot
        // retroactively undo input already routed earlier in the frame.
        let inspector_outside_click = if inspector_open {
            let inspector_rect = crate::inspector::overlay_rect(content_rect);
            ui.ctx().input_mut(|input| {
                let mut outside_click = false;
                input.events.retain(|event| {
                    let egui::Event::PointerButton { pos, .. } = event else {
                        return true;
                    };
                    if content_rect.contains(*pos) && !inspector_rect.contains(*pos) {
                        outside_click = true;
                        false
                    } else {
                        true
                    }
                });
                outside_click
            })
        } else {
            false
        };
        // Foreground widgets must see keyboard events before the terminal's
        // blackout removes them from the shared input stream.
        let inspector_action = inspector_open
            .then(|| {
                self.show_session_inspector(
                    ui.ctx(),
                    content_rect,
                    inspector_escape || inspector_outside_click,
                )
            })
            .flatten();
        let mut screen_command = None;
        let mut overlay_action = None;
        let paste_was_pending = self.overlays.pending_paste.is_some();
        let mut deferred_pastes = Vec::new();
        let mut clipboard_read_requested = false;
        let mut deferred_find_request = false;
        let mut deferred_links = Vec::new();
        let mut deferred_terminal_path_open = None;
        let mut deferred_history_actions = Vec::new();
        let mut deferred_image_export_requests = Vec::new();
        let chip_layout = self.state.chip_layout();
        let native_store_available = self.native_store_available();
        let secure_storage_status = self.secure_storage_status_message();
        let active_tab_id = self.state.active();
        let scroll_speed_multiplier = self.state.scroll_speed().multiplier();
        let scrollback_limit = self.state.scrollback_limit();
        let terminal_font_set = self.terminal_font_set();
        let sftp_pane_order = self.state.sftp_pane_order();
        // Matches the guard used above when the bar is actually drawn.
        let status_bar_visible = self.state.status_bar_visible() && !self.focus_mode;
        self.state.update_running_sessions(ui.ctx());
        // Taken before the active tab is borrowed mutably: an editor tab reads
        // and writes the shared registry while it draws.
        let documents = Rc::clone(self.state.documents());
        if self.effective_terminal_font != terminal_font_family(self.state.terminal_font()) {
            if let Some(status) = self.terminal_font_download_status() {
                ui.label(
                    egui::RichText::new(format!("{status} See Settings > Terminal."))
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
            }
        }
        #[cfg(feature = "experimental-dev-tunnels")]
        let running_tunnel_rows = if matches!(self.state.active_tab().content, TabContent::Launcher)
        {
            self.running_tunnel_rows(ui.ctx())
        } else {
            Vec::new()
        };
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        let running_tunnel_rows = Vec::new();
        let pane_content_events = self
            .pane_controls
            .blocks_input()
            .then(|| ui.input_mut(|input| std::mem::take(&mut input.events)));
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("surface", active_tab_id.chip_id()))
                .max_rect(active_pane_rect),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(active_pane_rect));
                if self.pane_controls.blocks_input() {
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                if self.show_inline_host_browser(ui, escape_pressed) {
                    return;
                }
                let open_automation_activity = std::mem::take(&mut self.open_automation_settings);
                // Read the current monotonic selection after chrome/shortcut commands,
                // immediately before any form can consume a picker completion.
                crate::key_file_import::navigation(
                    ui.ctx(),
                    self.state.key_import_navigation_revision(),
                );
                let tab = self.state.active_tab_mut();
                match &mut tab.content {
                    TabContent::Launcher => {
                        for error in &self.state.discovery.inventory.errors {
                            ui.colored_label(theme::TEXT_SECONDARY, error);
                        }
                        if self.state.native_termination_pending() {
                            ui.label("Terminating native session...");
                        }
                        if let Some(error) = &self.state.resume_error {
                            ui.colored_label(theme::TEXT_SECONDARY, error);
                        }
                        #[cfg(feature = "experimental-dev-tunnels")]
                        if let Some(error) = self.state.hosted_open_error(active_tab_id) {
                            ui.colored_label(theme::TEXT_SECONDARY, error);
                        }
                        screen_command = screens::show_launcher(
                            ui,
                            active_tab_id,
                            self.state.configuration(),
                            native_store_available,
                            secure_storage_status,
                            self.state.compact_launcher_grid(),
                            &self.state.discovery.inventory.native,
                            &self.state.discovery.inventory.tmux,
                            &self.state.discovery.inventory.screen,
                            &running_tunnel_rows,
                        );
                    }
                    TabContent::Settings => {
                        #[cfg(feature = "experimental-dev-tunnels")]
                        let dev_tunnel_accounts = self.dev_tunnel_account_rows(ui.ctx());
                        screen_command = screens::show_settings(
                            ui,
                            screens::SettingsViewModel {
                                #[cfg(feature = "local-host-settings")]
                                local_remote_access: self.local_remote_access.view(),
                                #[cfg(feature = "local-host-settings")]
                                local_share_targets: self.state.local_share_targets(),
                                keyboard_bindings: self.state.keyboard_bindings().clone(),
                                chip_layout,
                                status_bar_visible: self.state.status_bar_visible(),
                                show_session_details: self.state.show_session_details(),
                                show_pane_handles: self.state.show_pane_handles(),
                                pane_high_contrast: self.state.pane_high_contrast(),
                                confirm_session_close: self.state.confirm_session_close(),
                                prefer_powershell: self.state.prefer_powershell(),
                                extend_dev_tunnel_lifetime: self.state.extend_dev_tunnel_lifetime(),
                                show_running_dev_tunnels: self.state.show_running_dev_tunnels(),
                                dev_tunnel_extension_days: self.state.dev_tunnel_extension_days(),
                                #[cfg(feature = "experimental-dev-tunnels")]
                                dev_tunnel_accounts,
                                #[cfg(not(feature = "experimental-dev-tunnels"))]
                                dev_tunnel_accounts: Vec::new(),
                                customize_local_shell: self.state.customize_local_shell(),
                                restore_workspace: self.state.restore_workspace(),
                                terminal_font: self.state.terminal_font(),
                                font_download_status: self.terminal_font_download_status(),
                                font_download_failed: self.terminal_font_download_failed(),
                                terminal_ligatures: self.state.terminal_ligatures(),
                                emoji_presentation: self.state.emoji_presentation(),
                                scroll_speed: self.state.scroll_speed(),
                                rectangle_copy_trim_trailing_spaces: self
                                    .state
                                    .rectangle_copy_trim_trailing_spaces(),
                                scrollback_limit: self.state.scrollback_limit(),
                                inline_graphics: self.state.inline_graphics(),
                                inline_graphics_sessions: self.state.inline_graphics_sessions(),
                                image_memory_budget: self.image_budget.preference(),
                                image_memory_over_budget: self.image_budget.is_over_budget(),
                                quick_switch_overlay: self.state.quick_switch_overlay(),
                                compact_launcher_grid: self.state.compact_launcher_grid(),
                                show_resumable_sessions: self.state.show_resumable_sessions(),
                                show_durable_session_in_status_bar: self
                                    .state
                                    .show_durable_session_in_status_bar(),
                                automatic_update_checks: self.state.automatic_update_checks(),
                                safe_mode: self.safe_mode,
                                open_automation_activity,
                                mcp_enabled: !self.safe_mode && self.state.mcp_enabled(),
                                javascript_enabled: !self.safe_mode
                                    && self.state.javascript_enabled(),
                                automation_mcp_enabled: self.automation_mcp_enabled(),
                                automation_javascript_enabled: self.automation_javascript_enabled(),
                                automation_mcp_ui_revision: self.automation_preference_ui_revision(
                                    crate::automation::preferences::Feature::Mcp,
                                ),
                                automation_javascript_ui_revision: self
                                    .automation_preference_ui_revision(
                                        crate::automation::preferences::Feature::Javascript,
                                    ),
                                automation_preference_feedback: self
                                    .automation_preference_feedback(),
                                automation_preference_retry_available: self
                                    .automation_preference_retry_available(),
                                automation_window: self.automation_window,
                                automation: self.automation_settings.clone(),
                                javascript_program_storage: self.javascript_program_storage_views(),
                                default_sftp_local_directory: self
                                    .state
                                    .default_sftp_local_directory()
                                    .map(|path| path.to_string_lossy().into_owned()),
                                sftp_pane_order: self.state.sftp_pane_order(),
                                session_recording_enabled: self.state.session_recording_allowed(),
                                recording_preference_unsaved: self.recording_preference_unsaved,
                            },
                        );
                    }
                    TabContent::Profiles => {
                        #[cfg(feature = "experimental-dev-tunnels")]
                        if let Some(error) = self.state.hosted_open_error(active_tab_id) {
                            ui.colored_label(theme::TEXT_SECONDARY, error);
                        }
                        if let Some(status) = secure_storage_status.filter(|_| {
                            cfg!(feature = "experimental-dev-tunnels")
                                || self
                                    .state
                                    .configuration()
                                    .profiles()
                                    .iter()
                                    .any(|profile| profile.as_dev_tunnel().is_some())
                        }) {
                            ui.colored_label(theme::TEXT_SECONDARY, status);
                        }
                        let pending_edit = self.state.take_pending_profile_edit();
                        let pending_create = self.state.take_pending_profile_create();
                        screen_command = screens::show_profiles(
                            ui,
                            active_tab_id,
                            self.state.configuration(),
                            pending_edit,
                            pending_create,
                            self.local_persistence_provider,
                        );
                    }
                    TabContent::MarkdownViewer(tab) => {
                        tab.set_status_bar_visible(status_bar_visible);
                        screen_command = tab.show(ui, active_tab_id);
                    }
                    TabContent::TextEditor(tab) => {
                        tab.set_status_bar_visible(status_bar_visible);
                        screen_command = tab.show(ui, active_tab_id, &documents);
                    }
                    TabContent::SshAuthenticationRequired(tab) => {
                        screen_command = screens::show_ssh_authentication_required(
                            ui,
                            active_tab_id,
                            &tab.profile,
                            native_store_available,
                        );
                    }
                    TabContent::SftpAuthenticationRequired(tab) => {
                        screen_command = screens::show_sftp_authentication_required(
                            ui,
                            active_tab_id,
                            &tab.profile,
                            native_store_available,
                        );
                    }
                    TabContent::SftpFileManagerAuthenticationRequired(tab) => {
                        screen_command = sftp_file_manager::show_authentication_required(
                            ui,
                            active_tab_id,
                            &tab.target,
                            tab.return_to_profiles,
                            &mut tab.authentication,
                        );
                    }
                    TabContent::SftpFileManager(tab) => {
                        tab.set_pane_order(sftp_pane_order);
                        tab.set_status_bar_visible(status_bar_visible);
                        screen_command = tab.show(ui, active_tab_id);
                    }
                    TabContent::PowerShell(tab) => {
                        screen_command = tab.show(ui).map(|action| AppCommand::PowerShell {
                            tab_id: active_tab_id,
                            action,
                        });
                    }
                    TabContent::Enterprise(tab) => {
                        screen_command = tab.show(ui).map(|action| AppCommand::Enterprise {
                            tab_id: active_tab_id,
                            action,
                        });
                    }
                    TabContent::RemoteSessions(tab) => {
                        screen_command = tab.show(ui).map(|action| AppCommand::RemoteSessions {
                            tab_id: active_tab_id,
                            action,
                        });
                    }
                    TabContent::Session(session) => {
                        if session.adopt_recovered_terminal() {
                            session.apply_frontend_terminal_configuration(scrollback_limit);
                            session.complete_recording_auto_enrollment();
                            ui.ctx().request_repaint();
                        }
                        session.prepare_terminal_link_context();
                        session.view.set_font_set(terminal_font_set);
                        let host_key_prompt = session.host_key_prompt().cloned();
                        let password_prompt = host_key_prompt
                            .is_none()
                            .then(|| session.password_prompt().cloned())
                            .flatten();
                        if let Some(prompt) = &host_key_prompt {
                            screen_command =
                                Self::show_host_key_prompt_ui(ui, active_tab_id, prompt);
                        } else if let Some(prompt) = &password_prompt {
                            screen_command =
                                screens::show_ssh_live_password_prompt(ui, active_tab_id, prompt);
                        } else {
                            let options = festerm_ui_egui::TerminalViewOptions {
                                #[cfg(feature = "experimental-dev-tunnels")]
                                maximum_dimensions: matches!(
                                    session.inspector_transport,
                                    InspectorTransport::DevTunnel { .. }
                                )
                                .then(|| {
                                    festerm_core::Dimensions::new(
                                        usize::from(
                                            festerm_tunnel_bridge::protocol::MAX_TERMINAL_COLUMNS,
                                        ),
                                        usize::from(
                                            festerm_tunnel_bridge::protocol::MAX_TERMINAL_ROWS,
                                        ),
                                    )
                                    .expect("HOST terminal bounds are valid dimensions")
                                }),
                                #[cfg(not(feature = "experimental-dev-tunnels"))]
                                maximum_dimensions: None,
                                paste_available: session.accepts_input(),
                                terminal_input_enabled: terminal_input_target
                                    == Some(active_tab_id)
                                    && (!self.overlays.blocks_terminal_input()
                                        || opening_clipboard_confirmation)
                                    && !self.palette.is_open()
                                    && !inspector_open
                                    && self.rename_restore_tab.is_none()
                                    && self.pane_layout_menu.is_none()
                                    && !self.pane_details_open
                                    && self.pane_close.is_none()
                                    && !self.pane_controls.blocks_input()
                                    && !egui::DragAndDrop::has_any_payload(ui.ctx())
                                    && !session.search.is_open(),
                                keyboard_input_enabled: session.accepts_typed_input(),
                                persistent_keyboard_focus: false,
                                defer_paste_to_application: true,
                                scroll_speed_multiplier,
                                context_menu_action: session.terminal_context_menu_action(),
                                history_snapshot_actions: true,
                                expose_text_to_accessibility: false,
                            };
                            let rectangle_was_active = session.view.rectangle_copy_active();
                            let dimensions_before = session.terminal.dimensions();
                            if self.pane_rects.len() > 1 {
                                session.view.show_in_pane_with_options(
                                    ui,
                                    &mut session.terminal,
                                    &mut session.controller,
                                    options,
                                );
                            } else {
                                session.view.show_with_options(
                                    ui,
                                    &mut session.terminal,
                                    &mut session.controller,
                                    options,
                                );
                            }
                            if session.terminal.dimensions() != dimensions_before {
                                session.controller.record_resize(&session.terminal);
                            }
                            session.observe_inline_graphics_geometry(ui.ctx().pixels_per_point());
                            if session.search.is_open()
                                && session.search.has_query()
                                && session
                                    .search
                                    .observe_layout_change(&session.terminal, Instant::now())
                            {
                                ui.ctx().request_repaint();
                            }
                            if tracing::enabled!(target: "festerm::render", tracing::Level::DEBUG) {
                                let diagnostics = session.view.diagnostics();
                                let terminal = &session.terminal;
                                let dimensions = terminal.dimensions();
                                let backgrounds = (0..dimensions.rows())
                                    .flat_map(|row| {
                                        (0..dimensions.columns())
                                            .filter_map(move |column| terminal.cell(column, row))
                                    })
                                    .filter(|cell| {
                                        cell.background() != festerm_core::Color::Default
                                    })
                                    .count();
                                tracing::debug!(
                                    target: "festerm::render",
                                    frame = ui.ctx().cumulative_frame_nr(),
                                    reused = diagnostics.retained_rows_reused,
                                    rebuilt = diagnostics.retained_rows_rebuilt,
                                    bytes = diagnostics.retained_row_bytes,
                                    dirty_rows = diagnostics.dirty_rows,
                                    columns = dimensions.columns(),
                                    rows = dimensions.rows(),
                                    backgrounds,
                                    "terminal row paint diagnostics"
                                );
                            }
                            if session.update_terminal_context_menu(ui.ctx()) {
                                ui.ctx().request_repaint();
                            }
                            if rectangle_was_active && !session.view.rectangle_copy_active() {
                                // The view consumes its batch on frozen exit. Its
                                // application-deferred suffix belongs to that same
                                // batch, not to the newly live terminal or UI.
                                let id = Self::ordered_keyboard_events_id(ui.ctx());
                                ui.ctx().data_mut(|data| {
                                    if let Some(mut events) =
                                        data.remove_temp::<Vec<egui::Event>>(id)
                                    {
                                        events.retain(|event| {
                                            matches!(
                                                event,
                                                egui::Event::Key { pressed: false, .. }
                                                    | egui::Event::PointerButton {
                                                        pressed: false,
                                                        ..
                                                    }
                                                    | egui::Event::WindowFocused(_)
                                                    | egui::Event::PointerGone
                                            )
                                        });
                                        data.insert_temp(id, events);
                                    }
                                });
                            }
                            deferred_pastes = session.view.take_paste_requests();
                            clipboard_read_requested = session.view.take_clipboard_read_request();
                            deferred_find_request = session.view.take_find_request();
                            deferred_links = session
                                .view
                                .take_link_requests()
                                .into_iter()
                                .map(|link| (session.controller.lifecycle_generation(), link))
                                .collect();
                            if session.view.take_context_action_request() {
                                deferred_terminal_path_open = Some(active_tab_id);
                            }
                            deferred_history_actions = session.view.take_history_actions();
                            deferred_image_export_requests =
                                session.view.take_image_export_requests();
                        }
                        session
                            .controller
                            .observe_resize_probe_terminal_state(&session.terminal);
                        session
                            .controller
                            .forward_terminal_replies(&mut session.terminal);
                        session.controller.flush_pending_writes();
                        session.controller.flush_pending_resize();
                        overlay_action = overlay::show(
                            ui.ctx(),
                            session.chip_status(),
                            session.reconnect_available(),
                            session.recovery_retry_message(),
                            session.local_connect_required(),
                        );
                    }
                }
            },
        );
        if let Some(events) = pane_content_events {
            ui.input_mut(|input| input.events = events);
        }
        self.show_passive_panes(ui);
        for command in take_viewer_commands(ui.ctx()) {
            let context = ui.ctx().clone();
            self.state.dispatch(command, &context);
        }
        if let Some(tab_id) = deferred_terminal_path_open {
            let context = ui.ctx().clone();
            self.state
                .dispatch(AppCommand::OpenTerminalDetectedPath { tab_id }, &context);
        }
        if search_escape {
            self.close_terminal_search(&ui.ctx().clone());
        }
        if paste_was_pending && !deferred_pastes.is_empty() {
            // A later clipboard-delivery event invalidates the captured
            // operation. Never replace an open dialog or route a second paste.
            self.cancel_paste_confirmation();
        }
        // Untagged Paste events may belong to an old widget request. They
        // never authorize terminal delivery; native key payloads were handled
        // in order above, and explicit terminal reads have identified replies.
        if clipboard_read_requested && terminal_input_target == Some(active_tab_id) {
            self.paste_into_active_session(ui.ctx());
        }
        if deferred_find_request {
            self.open_terminal_search(ui.ctx());
        }
        for request in deferred_image_export_requests {
            self.handle_terminal_image_export(request, ui.ctx());
        }
        for action in deferred_history_actions {
            self.dispatch_terminal_history_action(action, ui.ctx());
        }
        for (lifecycle_generation, link) in deferred_links {
            self.state.dispatch(
                AppCommand::OpenTerminalHyperlink {
                    tab_id: active_tab_id,
                    lifecycle_generation,
                    target: ExternalLinkTarget::new(link.to_string()),
                },
                ui.ctx(),
            );
        }
        if let Some(action) = inspector_action {
            let context = ui.ctx().clone();
            match action {
                InspectorAction::Close => {
                    if let Some(target) = self.inspector_restore_focus.take() {
                        context.memory_mut(|memory| memory.request_focus(target));
                    } else if let Some(session) = self.state.session_tab_mut(active_tab_id) {
                        session.view.request_focus_on_next_frame();
                    }
                    self.state
                        .dispatch(AppCommand::ToggleSessionInspector, &context);
                }
                InspectorAction::Reconnect => self
                    .state
                    .dispatch(AppCommand::ReconnectSession(active_tab_id), &context),
                InspectorAction::OpenSftp => {
                    if let Some(target) = self.state.sftp_file_manager_target_for_tab(active_tab_id)
                    {
                        self.state
                            .dispatch(AppCommand::OpenSftpFileManager { target }, &context);
                    }
                }
                InspectorAction::ToggleInputRecording => {
                    if let Some(session) = self.state.session_tab(active_tab_id) {
                        let enabled = !session
                            .controller
                            .input_recorder
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .recording();
                        self.state.dispatch(
                            AppCommand::SetInputRecording {
                                tab: active_tab_id,
                                enabled,
                            },
                            &context,
                        );
                    }
                }
                InspectorAction::ClearInputRecording => self
                    .state
                    .dispatch(AppCommand::ClearInputRecording(active_tab_id), &context),
                InspectorAction::CopyInputRecording => self
                    .state
                    .dispatch(AppCommand::CopyInputRecording(active_tab_id), &context),
                InspectorAction::CopyStartupDiagnostics => self
                    .state
                    .dispatch(AppCommand::CopyStartupDiagnostics(active_tab_id), &context),
            }
        }
        if let Some(command) = screen_command {
            match command {
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::FindDevTunnelHosts {
                    tab_id,
                    request,
                    account,
                } => {
                    self.find_host_tunnels(tab_id, request, &account, ui.ctx());
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::ReviewDevTunnelHost {
                    tab_id,
                    request,
                    host,
                } => {
                    self.review_discovered_host(tab_id, request, host, ui.ctx());
                }
                AppCommand::HostRecipe(command) => self.apply_host_recipe_command(command),
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::HostRecipeFromProfiles {
                    tab_id,
                    request,
                    command,
                } => {
                    self.apply_host_recipe_editor_command(tab_id, request, command, ui.ctx());
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::ReviewHostFromProfiles {
                    tab_id,
                    request,
                    recipe,
                } => {
                    self.review_host(tab_id, request, *recipe, ui.ctx());
                }
                command @ (AppCommand::OpenRecording
                | AppCommand::OpenRecordingSettings
                | AppCommand::OpenRecordingLibrary) => self.dispatch_recording_command(command),
                AppCommand::SetSessionRecordingAllowed(enabled) => {
                    self.set_session_recording_allowed(enabled, ui.ctx());
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::ImportPublicDevTunnelProfile { import } => {
                    self.import_public_tunnel_profile(import);
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::SelectDevTunnelFilesHost {
                    tab_id,
                    request,
                    host,
                } => {
                    if self.state.active_tab().id == tab_id
                        && matches!(self.state.active_tab().content, TabContent::Profiles)
                        && ui.ctx().input(|input| input.focused)
                        && self.state.configuration().account(&host.account).is_some()
                    {
                        screens::select_discovered_files_host(ui.ctx(), tab_id, request, &host);
                    }
                }
                AppCommand::OpenDevTunnelFiles { target } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.start_host_files(target, ui.ctx());
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    {
                        let _ = target;
                        self.secure_storage_feedback =
                            Some("Files connections require a Dev Tunnels-enabled build.");
                    }
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::ReopenDevTunnelFiles {
                    target,
                    pin,
                    navigation,
                } => self.reopen_host_files(target, pin, navigation, ui.ctx()),
                AppCommand::StartConfiguredDevTunnelFilesProfile { profile_id } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.start_configured_files(&profile_id, ui.ctx());
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    {
                        let _ = profile_id;
                        self.secure_storage_feedback =
                            Some("Files connections require a Dev Tunnels-enabled build.");
                    }
                }
                AppCommand::StartConfiguredDevTunnelProfile { profile_id } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    if self
                        .state
                        .configuration()
                        .profile(&profile_id)
                        .and_then(Profile::as_dev_tunnel)
                        .is_some_and(|profile| profile.tunnel_name().is_some())
                    {
                        self.begin_native_tunnel(profile_id, false, true, true, ui.ctx());
                    } else if let Ok(store) = &self.secret_store {
                        self.state.start_configured_tunnel_profile(
                            profile_id,
                            Arc::clone(store),
                            &ui.ctx().clone(),
                        );
                    } else {
                        self.secure_storage_feedback = Some("Secure storage is unavailable, so this legacy Dev Tunnel profile cannot connect. Use New Session > Connect once with its tunnel name.");
                    }
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    {
                        let _ = profile_id;
                        self.secure_storage_feedback = Some(
                            "Dev Tunnel connections require an experimental-dev-tunnels build.",
                        );
                    }
                }
                AppCommand::BrowseDevTunnels { account } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.begin_tunnel_browser(Some(account), ui.ctx());
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = account;
                }
                AppCommand::AddDevTunnelAccount => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.begin_tunnel_browser(None, ui.ctx());
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::ReauthenticateHostAccount(request) => {
                    self.dispatch_host_reauthentication(request, ui.ctx())
                }
                AppCommand::ReauthenticateDevTunnelAccount { account } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.dispatch_account_reauthentication(
                        AppCommand::ReauthenticateDevTunnelAccount { account },
                        ui.ctx(),
                    );
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = account;
                }
                AppCommand::RemoveDevTunnelAccount { account } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.remove_dev_tunnel_account(&account);
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = account;
                }
                AppCommand::ConnectRunningDevTunnel { locator } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.connect_running_tunnel(&locator, ui.ctx());
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = locator;
                }
                AppCommand::ConnectDevTunnelForm {
                    tunnel,
                    account,
                    takeover,
                    save_as,
                } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.connect_dev_tunnel_form(tunnel, account, takeover, save_as, ui.ctx());
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = (tunnel, account, takeover, save_as);
                }
                AppCommand::RefreshRunningSessions => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.running_tunnels.invalidate();
                    let context = ui.ctx().clone();
                    self.state
                        .dispatch(AppCommand::RefreshRunningSessions, &context);
                }
                AppCommand::SaveAndConnectDevTunnel { profile } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    {
                        let id = profile.identifier().to_owned();
                        if self.save_profile(profile) {
                            self.begin_native_tunnel(id, false, true, true, ui.ctx());
                        }
                    }
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    let _ = profile;
                }
                AppCommand::StoreDevTunnelConnectToken { profile_id, token } => {
                    if !token.is_valid() {
                        self.secure_storage_feedback = Some("Enter one nonempty connect token (at most 16 KiB, without whitespace). No credential was stored.");
                    } else if cfg!(feature = "experimental-dev-tunnels")
                        && self
                            .state
                            .configuration()
                            .profile(&profile_id)
                            .is_some_and(|profile| profile.as_dev_tunnel().is_some())
                    {
                        self.store_credential_for_profile(
                            profile_id,
                            festerm_config::CredentialKind::Password,
                            move || token.into_stored_secret(),
                            None,
                            &ui.ctx().clone(),
                        );
                    }
                }
                #[cfg(feature = "local-host-settings")]
                AppCommand::LocalRemoteAccess(action) => {
                    if matches!(action, desktop_remote_access::Action::SignInAccount) {
                        self.begin_tunnel_browser(None, ui.ctx());
                    } else {
                        self.dispatch_local_remote_access(action, ui.ctx());
                    }
                }
                AppCommand::PowerShell { tab_id, action } => {
                    self.dispatch_powershell_action(tab_id, action, ui.ctx());
                }
                AppCommand::Enterprise { tab_id, action } => {
                    if self.auxiliary_action_allowed(tab_id, action.starts_worker()) {
                        if let TabContent::Enterprise(tab) =
                            &mut self.state.active_tab_mut().content
                        {
                            tab.dispatch(action, ui.ctx());
                        } else {
                            self.overlays.transient_notice = Some((
                                "Enterprise action cancelled because its tab changed.".into(),
                                Instant::now() + Duration::from_secs(3),
                            ));
                        }
                    }
                }
                AppCommand::RemoteSessions { tab_id, action } => {
                    if self.auxiliary_action_allowed(tab_id, action.starts_worker()) {
                        if let TabContent::RemoteSessions(tab) =
                            &mut self.state.active_tab_mut().content
                        {
                            if let Some(request) = tab.dispatch(action, ui.ctx()) {
                                self.state.attach_remote_session(request, ui.ctx());
                            }
                        } else {
                            self.overlays.transient_notice = Some((
                                "Remote-session action cancelled because its tab changed.".into(),
                                Instant::now() + Duration::from_secs(3),
                            ));
                        }
                    }
                }
                AppCommand::OpenMarkdownWorkspace => {
                    self.open_markdown_file_picker(&ui.ctx().clone());
                }
                AppCommand::OpenWorkflowPicker => {
                    self.open_workflow_file_picker(&ui.ctx().clone());
                }
                AppCommand::OpenJavaScriptWorkflowEditorPicker => {
                    self.open_workflow_editor_file_picker(&ui.ctx().clone());
                }
                AppCommand::RegisterJavaScriptWorkflowSource => {
                    self.register_active_workflow(ui.ctx());
                }
                #[cfg(feature = "javascript-program-dev")]
                AppCommand::StartJavaScriptProgram
                | AppCommand::StartJavaScriptSave { .. }
                | AppCommand::StartTw2k2 { .. }
                    if self.safe_mode =>
                {
                    self.report_configuration_notice(
                        "Safe Mode blocks JavaScript developer programs. Restart normally to launch one.",
                    );
                }
                #[cfg(feature = "javascript-program-dev")]
                AppCommand::StartTw2k2 { mode } => {
                    self.state
                        .dispatch(AppCommand::StartTw2k2 { mode }, &ui.ctx().clone());
                    self.persist_interface_settings();
                }
                AppCommand::OpenLocalMarkdownFile { path, replacing } => {
                    let context = ui.ctx().clone();
                    self.state.dispatch(
                        AppCommand::OpenLocalMarkdownFile { path, replacing },
                        &context,
                    );
                }
                AppCommand::StartStoredPasswordSshProfile {
                    profile_id,
                    options,
                    local_bind,
                } => {
                    self.start_stored_password_profile_with_options(
                        profile_id,
                        options,
                        Some(local_bind),
                        &ui.ctx().clone(),
                    );
                }
                AppCommand::StartConfiguredSshProfile { profile_id } => {
                    self.start_configured_ssh_profile(profile_id, &ui.ctx().clone());
                }
                AppCommand::StartConfiguredSftpProfile { profile_id } => {
                    self.start_configured_sftp_profile(profile_id, &ui.ctx().clone());
                }
                AppCommand::StoreSshPassword {
                    profile_id,
                    password,
                    options,
                    local_bind,
                } => self.store_password_for_profile(
                    profile_id,
                    password,
                    festerm_ssh::SshSessionOptions::new(),
                    Some(StoredCredentialLaunch::Ssh {
                        options,
                        local_bind,
                    }),
                    &ui.ctx().clone(),
                ),
                AppCommand::StartStoredPasswordSftpProfile {
                    profile_id,
                    local_bind,
                } => {
                    self.start_stored_sftp_profile(profile_id, Some(local_bind), &ui.ctx().clone());
                }
                AppCommand::StartStoredSftpFileManagerProfile { target } => {
                    self.start_stored_sftp_file_manager_target(target, &ui.ctx().clone());
                }
                AppCommand::StoreSftpPassword {
                    profile_id,
                    password,
                    local_bind,
                } => self.store_password_for_profile(
                    profile_id,
                    password,
                    festerm_ssh::SshSessionOptions::new(),
                    Some(StoredCredentialLaunch::Sftp { local_bind }),
                    &ui.ctx().clone(),
                ),
                AppCommand::StoreProfilePassword {
                    profile_id,
                    password,
                } => self.store_password_for_profile(
                    profile_id,
                    password,
                    festerm_ssh::SshSessionOptions::new(),
                    None,
                    &ui.ctx().clone(),
                ),
                AppCommand::StoreProfilePrivateKey {
                    profile_id,
                    private_key,
                } => self.store_private_key_for_profile(
                    profile_id,
                    private_key,
                    festerm_ssh::SshSessionOptions::new(),
                    None,
                    &ui.ctx().clone(),
                ),
                AppCommand::SaveProfile { profile } => {
                    self.save_profile(profile);
                }
                AppCommand::SaveLocalProfile {
                    tab_id,
                    request,
                    original_id,
                    profile,
                    expose,
                    explicit_enable,
                } => {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    self.save_local_hosted_profile(
                        tab_id,
                        request,
                        profile_hosting::LocalProfileEdit {
                            original_id,
                            profile,
                            expose,
                            explicit_enable,
                        },
                        ui.ctx(),
                    );
                    #[cfg(not(feature = "experimental-dev-tunnels"))]
                    {
                        let _ = (original_id, profile, expose, explicit_enable);
                        screens::report_local_profile_save_outcome(ui.ctx(), tab_id, request,
                            Err("Use a Dev Tunnel hosting-capable build to change this profile's exposure.".into()));
                    }
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::LocalTunnelHost { profile_id, action } => {
                    self.local_host_action(&profile_id, action);
                }
                #[cfg(feature = "experimental-dev-tunnels")]
                AppCommand::LocalTunnelCleanup {
                    installation,
                    action,
                } => {
                    self.local_host_cleanup_action(&installation, action);
                }
                AppCommand::SaveDevTunnelProfile {
                    tab_id,
                    request,
                    profile,
                } => {
                    self.save_dev_tunnel_profile(tab_id, request, profile, ui.ctx());
                }
                AppCommand::SaveProfileWithCredential {
                    profile,
                    credential,
                } => self.save_profile_with_credential(profile, credential, &ui.ctx().clone()),
                AppCommand::DeleteProfile { identifier } => {
                    self.delete_profile(&identifier, ui.ctx())
                }
                AppCommand::ReorderProfiles { moved, before } => {
                    self.reorder_profiles(&moved, before.as_deref());
                }
                AppCommand::CloseTab(id) => {
                    self.request_close_tab(id, &ui.ctx().clone());
                }
                AppCommand::DiscardAndCloseTab(id) => {
                    // No prompt: `:q!` is the prompt, answered before it was
                    // asked.
                    let context = ui.ctx().clone();
                    self.state.dispatch(AppCommand::CloseTab(id), &context);
                }
                AppCommand::SetImageMemoryBudget(budget) => {
                    let context = ui.ctx().clone();
                    self.set_image_memory_budget(budget, &context);
                }
                AppCommand::Automation(command) => {
                    self.queue_automation_command(command);
                }
                AppCommand::ToggleMcpEnabled => self.toggle_automation_preference(
                    crate::automation::preferences::Feature::Mcp,
                    ui.ctx(),
                ),
                AppCommand::ToggleJavascriptEnabled => self.toggle_automation_preference(
                    crate::automation::preferences::Feature::Javascript,
                    ui.ctx(),
                ),
                AppCommand::RetryAutomationSettings => {
                    self.retry_automation_preferences(ui.ctx());
                }
                #[cfg(feature = "javascript-program-dev")]
                AppCommand::DeleteJavaScriptProgramStorage { digest } => {
                    let Some(root) = crate::javascript_program_storage::application_data_root()
                    else {
                        self.overlays.transient_notice = Some((
                            "JavaScript program storage is unavailable.".to_owned(),
                            Instant::now() + Duration::from_secs(5),
                        ));
                        return;
                    };
                    let message = match crate::javascript_program_storage::delete_program_storage(
                        &root, &digest,
                    ) {
                        Ok(true) => "JavaScript program save data deleted.",
                        Ok(false) => "This JavaScript program has no saved data.",
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            "Close this JavaScript program before deleting its saved data."
                        }
                        Err(_) => "JavaScript program save data could not be deleted.",
                    };
                    self.overlays.transient_notice =
                        Some((message.to_owned(), Instant::now() + Duration::from_secs(5)));
                }
                #[cfg(feature = "javascript-program-dev")]
                AppCommand::RevealJavaScriptProgramStorage { digest } => {
                    let Some(root) = crate::javascript_program_storage::application_data_root()
                    else {
                        self.overlays.transient_notice = Some((
                            "JavaScript program storage is unavailable.".to_owned(),
                            Instant::now() + Duration::from_secs(5),
                        ));
                        return;
                    };
                    let path =
                        crate::javascript_program_storage::program_storage_path(&root, &digest);
                    if !path.exists() {
                        self.overlays.transient_notice = Some((
                            "This JavaScript program has not created save storage yet.".to_owned(),
                            Instant::now() + Duration::from_secs(5),
                        ));
                    } else if let Err(error) =
                        crate::sftp_file_manager::reveal_in_file_manager(&path)
                    {
                        self.overlays.transient_notice = Some((
                            format!("Could not reveal JavaScript program storage: {error}"),
                            Instant::now() + Duration::from_secs(5),
                        ));
                    }
                }
                #[cfg(not(feature = "javascript-program-dev"))]
                AppCommand::DeleteJavaScriptProgramStorage { .. }
                | AppCommand::RevealJavaScriptProgramStorage { .. } => {}
                command @ (AppCommand::ToggleChipLayout
                | AppCommand::ToggleStatusBar
                | AppCommand::ToggleShowSessionDetails
                | AppCommand::TogglePaneHandles
                | AppCommand::TogglePaneHighContrast
                | AppCommand::ToggleInlineGraphics
                | AppCommand::ToggleConfirmSessionClose
                | AppCommand::TogglePreferPowershell
                | AppCommand::ToggleExtendDevTunnelLifetime
                | AppCommand::ToggleShowRunningDevTunnels
                | AppCommand::SetDevTunnelExtensionDays(_)
                | AppCommand::ToggleQuickSwitchOverlay
                | AppCommand::ToggleCompactLauncherGrid
                | AppCommand::ToggleShowResumableSessions
                | AppCommand::ToggleDurableSessionInStatusBar
                | AppCommand::ToggleCustomizeLocalShell
                | AppCommand::SetScrollSpeed(_)
                | AppCommand::ToggleRectangleCopyTrimTrailingSpaces
                | AppCommand::SetEditorSettings(_)
                | AppCommand::SetScrollbackLimit(_)
                | AppCommand::SetDefaultSftpLocalDirectory(_)
                | AppCommand::SetSftpPaneOrder(_)
                | AppCommand::SetJavaScriptProgramStorage(_)) => {
                    let context = ui.ctx().clone();
                    self.state.dispatch(command, &context);
                    if !self.state.mcp_enabled() {
                        self.automation_settings.disable();
                    }
                    if !self.state.javascript_enabled() {
                        self.automation_settings.workflow.disable();
                        self.cancel_automation_workflow_picker(&context);
                    }
                    self.persist_interface_settings();
                }
                command @ (AppCommand::ToggleTerminalLigatures
                | AppCommand::SetEmojiPresentation(_)) => {
                    let context = ui.ctx().clone();
                    self.state.dispatch(command, &context);
                    self.apply_terminal_font_policy();
                    self.persist_interface_settings();
                }
                AppCommand::SetKeyboardBindings(bindings) => {
                    if let Err(error) = bindings.validate(cfg!(target_os = "macos")) {
                        self.overlays.transient_notice =
                            Some((error.to_owned(), Instant::now() + Duration::from_secs(5)));
                    } else {
                        self.state
                            .dispatch(AppCommand::SetKeyboardBindings(bindings), ui.ctx());
                        self.persist_interface_settings();
                        self.update_native_menu();
                    }
                }
                AppCommand::SetTerminalFont(font) => {
                    let context = ui.ctx().clone();
                    self.state
                        .dispatch(AppCommand::SetTerminalFont(font), &context);
                    self.reinstall_terminal_font(&context);
                    self.persist_interface_settings();
                }
                AppCommand::RetryTerminalFontDownload => {
                    self.font_downloads.retry();
                    self.reinstall_terminal_font(ui.ctx());
                    ui.ctx().request_repaint();
                }
                AppCommand::ToggleRestoreWorkspace => {
                    let context = ui.ctx().clone();
                    self.state
                        .dispatch(AppCommand::ToggleRestoreWorkspace, &context);
                    self.persist_interface_settings();
                    // Turning the preference off scrubs any previously
                    // saved tab list from disk immediately, rather than
                    // leaving it dormant until the next unrelated write -
                    // "explicit" means no stale snapshot can resurface
                    // later just by re-enabling the toggle.
                    if !self.state.restore_workspace() {
                        self.clear_saved_workspace();
                    }
                }
                AppCommand::ToggleAutomaticUpdateChecks => {
                    let context = ui.ctx().clone();
                    self.state
                        .dispatch(AppCommand::ToggleAutomaticUpdateChecks, &context);
                    self.persist_interface_settings();
                    // The controller keeps its own copy so the per-frame
                    // schedule check never has to reach into `AppState`.
                    self.updates
                        .set_automatic_checks_enabled(self.state.automatic_update_checks());
                }
                AppCommand::ResetAllSettings => {
                    self.request_reset_all_settings(&ui.ctx().clone());
                }
                AppCommand::TerminateUnattachedSession { session } => {
                    if !self.state.native_termination_pending() {
                        self.palette.close();
                        self.overlays.pending_native_termination =
                            Some(crate::overlay_state::PendingNativeTerminationConfirmation {
                                session,
                                cancel_focus_requested: false,
                            });
                    }
                }
                AppCommand::TakeOverDiscoveredSession { session } => {
                    if !self.state.native_termination_pending() {
                        self.palette.close();
                        self.overlays.pending_native_takeover =
                            Some(crate::overlay_state::PendingNativeTakeoverConfirmation {
                                selection:
                                    crate::overlay_state::NativeTakeoverSelection::Discovered(
                                        session,
                                    ),
                                cancel_focus_requested: false,
                            });
                    }
                }
                AppCommand::ResolveHostKeyTrust { tab, decision } => {
                    let context = ui.ctx().clone();
                    if matches!(decision, HostKeyTrustDecision::AcceptAndPersist) {
                        self.persist_known_host_trust(tab);
                    }
                    self.state
                        .dispatch(AppCommand::ResolveHostKeyTrust { tab, decision }, &context);
                }
                command => {
                    let context = ui.ctx().clone();
                    self.state.dispatch(command, &context);
                }
            }
        }
        if let Some(action) = overlay_action {
            let context = ui.ctx().clone();
            match action {
                OverlayAction::Connect => {
                    self.state.dispatch(
                        AppCommand::ConnectRestoredLocalProfile(active_tab_id),
                        &context,
                    );
                }
                OverlayAction::Reconnect => {
                    self.state
                        .dispatch(AppCommand::ReconnectSession(self.state.active()), &context);
                }
                OverlayAction::OpenDiagnostics => {
                    self.inspector_restore_focus = None;
                    if !self.state.inspector_open() {
                        self.state
                            .dispatch(AppCommand::ToggleSessionInspector, &context);
                    }
                }
            }
        }

        self.cancel_invalid_clipboard_paste(ui.ctx());
        let tabs = self
            .state
            .tabs()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        for tab in tabs {
            if let Some(session) = self.state.session_tab_mut(tab) {
                session.controller.finish_failed_clipboard_input();
            }
            self.show_clipboard_discard_notice(tab);
        }
        self.sync_port_forward_manager();
        if let Some(review) = self.state.take_local_take_back_review() {
            self.overlays.pending_native_takeover =
                Some(crate::overlay_state::PendingNativeTakeoverConfirmation {
                    selection: crate::overlay_state::NativeTakeoverSelection::OriginalView(review),
                    cancel_focus_requested: false,
                });
        }
        if self.overlays.pending_close.is_some() {
            self.show_close_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_document_close.is_some() {
            self.show_document_close_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_quit.is_some() {
            self.show_quit_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_settings_reset.is_some() {
            self.show_settings_reset_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_native_termination.is_some() {
            self.show_native_termination_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_native_takeover.is_some() {
            self.show_native_takeover_confirmation(ui.ctx(), confirmation_escape);
        } else if self.overlays.pending_file_drop.is_some() {
            self.show_file_drop_confirmation(ui.ctx(), confirmation_escape);
        } else {
            self.show_paste_confirmation(ui.ctx(), confirmation_escape);
        }

        if port_forward_manager_escape {
            self.close_port_forward_manager(ui.ctx());
        } else {
            self.show_port_forward_manager(ui.ctx(), content_rect);
        }

        if markdown_file_picker_escape {
            self.close_markdown_file_picker(ui.ctx());
        } else {
            self.show_markdown_file_picker(ui.ctx(), content_rect);
        }

        self.state.update_pending_terminal_path_opens(ui.ctx());
        if self.overlays.open_refusal.is_none() && !self.overlays.blocks_terminal_input() {
            let notice = self
                .state
                .take_open_refusal()
                .map(|(path, failure)| crate::overlay_state::OpenRefusalNotice {
                    _cleanup_diagnostic: None,
                    title: None,
                    acknowledgement_path: None,
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned()),
                    path: path.to_string_lossy().into_owned(),
                    headline: failure.headline(),
                    detail: failure.detail(),
                })
                .or_else(|| self.state.take_open_refusal_notice())
                .or_else(|| self.state.take_sftp_cleanup_notice());
            if let Some(notice) = notice {
                self.overlays.open_refusal = Some(notice);
                self.overlays.open_refusal_focused = false;
            }
        }
        if let Some(refusal) = self.state.take_history_snapshot_refusal() {
            self.overlays.transient_notice = Some((
                format!("Cannot snapshot terminal history. {}", refusal.detail()),
                Instant::now() + Duration::from_secs(5),
            ));
        }
        if let Some(refusal) = self.state.take_rectangle_copy_refusal() {
            self.overlays.transient_notice = Some((
                format!("Cannot start rectangle copy. {refusal}"),
                Instant::now() + Duration::from_secs(5),
            ));
        }
        self.show_open_refusal_notice(ui.ctx(), confirmation_escape);
        self.show_upload_recovery(ui.ctx());

        if self.state.take_save_as_request() {
            self.open_save_as_picker(ui.ctx());
        }
        if save_as_picker_escape {
            self.cancel_save_as_picker(ui.ctx());
        } else {
            self.show_save_as_picker(ui.ctx(), content_rect);
        }

        self.show_about(ui.ctx(), about_escape);

        #[cfg(feature = "experimental-dev-tunnels")]
        {
            self.show_native_tunnel(ui.ctx(), escape_pressed);
            self.show_tunnel_browser(ui.ctx(), escape_pressed);
            self.show_host_browser(ui.ctx(), escape_pressed);
        }
        self.show_transient_notice(ui.ctx());

        // Autosave the workspace exactly once per frame that actually
        // changed it, but only when workspace restore is currently enabled.
        // `take_workspace_dirty` still runs every frame regardless, so the
        // flag never piles up while autosave is intentionally inactive.
        if self.state.take_workspace_dirty() && self.workspace_autosave_enabled() {
            // One workspace covers every window (ADR 0033), so the window
            // that changed only reports it; the composition root gathers the
            // other windows' tabs and performs the single write.
            self.workspace_save_requested = true;
        }
        if let Some(profile_id) = self.state.take_pending_profile_usage() {
            self.record_profile_launch(&profile_id, ui.ctx());
        }

        if self.native_smoke.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(10));
        }
        // Widgets above may select text/link/split cursors. The actual window
        // border wins last; interiors and native macOS controls stay untouched.
        chrome::set_resize_border_cursor(ui, window_rect, cfg!(target_os = "macos"));
    }
}

#[cfg(test)]
impl FesTermApp {
    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn state_for_test(&self) -> &AppState {
        &self.state
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn state_mut_for_test(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// Builds a `FesTermApp` around a launcher tab instead of a live local
    /// shell, so headless end-to-end UI tests do not need a real PTY and do
    /// not depend on `eframe::Frame`, which has no public/test constructor.
    /// Dispatches one application command as a window would, for
    /// Application-level tests that need a window in a particular state.
    pub(crate) fn dispatch_for_test(&mut self, command: AppCommand, context: &egui::Context) {
        #[cfg(feature = "local-host-settings")]
        if let AppCommand::LocalRemoteAccess(action) = command {
            self.dispatch_local_remote_access(action, context);
            return;
        }
        self.state.dispatch(command, context);
    }

    pub(crate) fn tab_count_for_test(&self) -> usize {
        self.state.tabs().len()
    }

    pub(crate) fn set_session_metadata_for_test(
        &mut self,
        tab: TabId,
        profile: Option<&str>,
        native: Option<festerm_config::DurableSessionIdentity>,
    ) {
        let session = self.state.session_tab_mut(tab).unwrap();
        session.profile_identifier = profile.map(str::to_owned);
        if let Some(identity) = native {
            session.set_test_durable_identity(identity);
        }
    }

    pub(crate) fn session_label_for_test(&self, tab: TabId) -> &str {
        &self.state.session_tab(tab).unwrap().label
    }

    pub(crate) fn session_alias_for_test(&self, tab: TabId) -> Option<&str> {
        self.state
            .session_tab(tab)
            .unwrap()
            .explicit_alias()
            .map(festerm_config::SessionAlias::as_str)
    }

    #[cfg(test)]
    pub(crate) fn can_use_default_name_for_test(&self, tab: TabId) -> bool {
        self.state.session_tab(tab).unwrap().can_use_default_name()
    }

    pub(crate) fn session_name_notice_for_test(&self) -> Option<&str> {
        self.overlays
            .session_name_notices
            .back()
            .map(|notice| notice.kind.message())
    }

    #[cfg(test)]
    pub(crate) fn show_transient_notice_at_for_test(
        &mut self,
        context: &egui::Context,
        now: Instant,
    ) {
        self.show_transient_notice_at(context, now);
    }

    pub(crate) fn chip_primary_for_test(&self, tab: TabId) -> String {
        self.chip_view_models()
            .0
            .into_iter()
            .find(|chip| chip.id == ChipId(tab.chip_id()))
            .unwrap()
            .primary
    }

    /// Builds a primary window from a configuration that carries a saved
    /// workspace, including the additional windows the composition root then
    /// reopens (ADR 0033).
    pub(crate) fn with_restored_workspace_for_test(
        context: &egui::Context,
        configuration: Configuration,
    ) -> Self {
        let workspace = configuration
            .workspace()
            .cloned()
            .expect("a configuration with a saved workspace");
        let mut window = Self::for_test_with_configuration(configuration.clone());
        window.pending_restored_windows = workspace.windows().to_vec();
        window.window_geometry = workspace.geometry().copied();
        window.state = AppState::with_restored_workspace(context, configuration, &workspace);
        window
    }

    /// Stands in for waiting out the geometry debounce, so a test can reach
    /// the save a resize schedules without sleeping for half a second.
    pub(crate) fn expire_geometry_debounce_for_test(&mut self) {
        if self.pending_geometry_save.is_some() {
            self.pending_geometry_save = Some(std::time::Instant::now());
        }
    }

    /// Stands in for the frame that notices a changed tab list, so a test
    /// can drive the composition root's workspace save without rendering.
    pub(crate) const fn request_workspace_save_for_test(&mut self) {
        self.workspace_save_requested = true;
    }

    pub(crate) fn set_reloader_for_test(
        &mut self,
        mut reloader: crate::configuration_startup::ConfigurationReloader,
    ) {
        if let Some(preferences) = self.configuration_reloader.automation_preferences() {
            reloader.set_automation_preferences(preferences);
        }
        self.configuration_reloader = reloader;
    }

    pub(crate) fn set_window_geometry_for_test(
        &mut self,
        geometry: festerm_config::WorkspaceWindowGeometry,
    ) {
        self.window_geometry = Some(geometry);
    }

    pub(crate) fn tab_ids_for_test(&self) -> Vec<TabId> {
        self.state.tabs().iter().map(|tab| tab.id).collect()
    }

    pub(crate) fn active_tab_id_for_test(&self) -> TabId {
        self.state.active()
    }

    #[cfg(test)]
    pub(crate) fn active_editor_is_workflow_source_for_test(&self) -> bool {
        matches!(
            &self.state.active_tab().content,
            TabContent::TextEditor(editor) if editor.is_workflow_source()
        )
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn begin_javascript_cleanup_for_test(&mut self, context: &egui::Context) {
        self.state.request_background_shutdown();
        self.state.drain_background_tabs(context);
    }

    #[cfg(feature = "javascript-program-dev")]
    pub(crate) fn drain_javascript_cleanup_for_test(&mut self, context: &egui::Context) {
        self.state.drain_background_tabs(context);
    }

    pub(crate) fn active_tab_is_launcher_for_test(&self) -> bool {
        matches!(self.state.active_tab().content, TabContent::Launcher)
    }

    pub(crate) const fn compact_launcher_grid_for_test(&self) -> bool {
        self.state.compact_launcher_grid()
    }

    pub(crate) fn profile_count_for_test(&self) -> usize {
        self.state.configuration().profiles().len()
    }

    pub(crate) fn keyboard_binding_for_test(
        &self,
        action: festerm_config::KeyboardAction,
    ) -> String {
        self.state
            .keyboard_bindings()
            .effective(action, cfg!(target_os = "macos"))
            .to_owned()
    }

    pub(crate) const fn terminal_font_preference_for_test(&self) -> TerminalFontPreference {
        self.state.terminal_font()
    }

    pub(crate) fn reinstall_terminal_font_for_test(&mut self, context: &egui::Context) {
        self.reinstall_terminal_font(context);
    }

    /// Stands in for a successful configuration save, which is the only thing
    /// that queues a cross-window broadcast. Tests use this instead of a real
    /// save so they do not need a writable configuration file.
    pub(crate) fn broadcast_for_test(&mut self, configuration: Configuration) {
        self.pending_configuration_broadcast = Some(configuration.clone());
        self.state.replace_configuration(configuration);
    }

    #[cfg(test)]
    pub(crate) fn documents_for_test(&self) -> &SharedDocuments {
        self.state.documents()
    }

    #[cfg(test)]
    pub(crate) fn queue_recovery_notice_for_test(
        &mut self,
        path: std::path::PathBuf,
        error: festerm_document::SaveError,
    ) {
        self.state.queue_recovery_notice_for_test(path, error);
    }

    #[cfg(test)]
    pub(crate) fn open_refusal_headline_for_test(&self) -> Option<&str> {
        self.overlays
            .open_refusal
            .as_ref()
            .map(|notice| notice.headline.as_str())
    }

    #[cfg(test)]
    pub(crate) fn pending_quit_counts_for_test(&self) -> Option<crate::tabs::LiveSessionCounts> {
        self.overlays.pending_quit.map(|pending| pending.counts)
    }

    #[cfg(test)]
    pub(crate) fn pending_quit_purpose_for_test(
        &self,
    ) -> Option<crate::overlay_state::QuitConfirmationPurpose> {
        self.overlays.pending_quit.map(|pending| pending.purpose)
    }

    #[cfg(test)]
    pub(crate) fn evaluate_close_request_for_test(&mut self, context: &egui::Context) -> bool {
        self.evaluate_close_request(context)
    }

    /// Lets the screenshot gallery arrange a real application state -- an
    /// open document, a real close request -- rather than drawing a modal by
    /// hand that nothing else in the product would ever produce.
    pub(crate) fn dispatch_for_gallery(&mut self, command: AppCommand, context: &egui::Context) {
        self.state.dispatch(command, context);
    }

    #[cfg(test)]
    pub(crate) fn open_about_for_gallery(
        &mut self,
        licenses: bool,
        updates: UpdateController,
        context: &egui::Context,
    ) {
        self.updates = updates;
        self.dispatch_chrome_actions(vec![ChromeAction::OpenAbout], context);
        self.overlays.about_licenses_open = licenses;
    }

    #[cfg(test)]
    pub(crate) fn install_about_icon_for_gallery(&mut self, context: &egui::Context) {
        self.about_icon = Some(load_application_icon(context));
    }

    #[cfg(test)]
    pub(crate) fn open_palette_for_gallery(&mut self, context: &egui::Context) {
        self.dispatch_chrome_actions(vec![ChromeAction::TogglePalette], context);
    }

    #[cfg(test)]
    fn gallery_picker_display_path(directory: &std::path::Path, kind: &str) -> std::path::PathBuf {
        let mut display = std::path::PathBuf::from(format!("/review-fixtures/{kind}"));
        let deep = directory
            .ancestors()
            .any(|ancestor| ancestor.ends_with("release-review"));
        if deep {
            display.extend([
                "synthetic-project",
                "documentation",
                "architecture",
                "decisions",
                "release-review",
            ]);
            if directory
                .file_name()
                .is_some_and(|name| name == "missing-fixture-directory")
            {
                display.push("missing-fixture-directory");
            }
        } else {
            display.push(
                directory
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("listing")),
            );
        }
        display
    }

    #[cfg(test)]
    pub(crate) fn open_file_picker_for_gallery(
        &mut self,
        directory: std::path::PathBuf,
        context: &egui::Context,
    ) {
        // A missing fixture directory intentionally exercises the real loader's
        // error path, rather than falling back to the user's home directory.
        let display_directory = Self::gallery_picker_display_path(&directory, "open-file");
        let mut picker = MarkdownFilePicker::new_for_test(directory, context.clone());
        picker.complete_pending_for_test();
        picker.set_display_directory_for_gallery(display_directory);
        self.overlays.markdown_file_picker = Some(picker);
    }

    #[cfg(test)]
    pub(crate) fn open_save_as_for_gallery(
        &mut self,
        source: std::path::PathBuf,
        directory: std::path::PathBuf,
        name: String,
        context: &egui::Context,
    ) {
        self.state
            .dispatch(AppCommand::OpenTextEditor { path: source }, context);
        assert!(self.state.active_document().is_some());
        let TabContent::TextEditor(editor) = &mut self.state.active_tab_mut().content else {
            panic!("gallery save-as source must open in the real editor");
        };
        editor.set_origin_label_for_gallery("review-fixtures/editor/SOURCE.md");
        let display_directory = Self::gallery_picker_display_path(&directory, "save-as");
        let mut picker =
            crate::save_as::SaveAsPicker::new_for_test(directory, name, context.clone());
        picker.complete_pending_for_test();
        picker.set_display_directory_for_gallery(display_directory);
        self.overlays.save_as_picker = Some(picker);
    }

    #[cfg(test)]
    pub(crate) fn request_paste_for_gallery(&mut self, text: String, context: &egui::Context) {
        self.handle_paste_request(self.state.active(), text, None, context);
        assert!(self.overlays.pending_paste.is_some());
    }

    #[cfg(test)]
    pub(crate) fn paste_preview_for_gallery(&self) -> (String, usize, usize) {
        bounded_paste_preview(
            &self
                .overlays
                .pending_paste
                .as_ref()
                .expect("gallery paste confirmation")
                .text,
        )
    }

    #[cfg(test)]
    pub(crate) fn active_document_dirty_for_gallery(&self) -> bool {
        self.active_editor_still_dirty()
    }

    #[cfg(test)]
    pub(crate) fn set_terminal_title_for_gallery(&mut self, title: &str) {
        let tab = self.state.active();
        self.state
            .session_tab_mut(tab)
            .expect("gallery session")
            .terminal
            .ingest(format!("\x1b]0;{title}\x07").as_bytes());
    }

    #[cfg(test)]
    pub(crate) fn palette_identity_for_gallery(&self) -> String {
        let TabContent::Session(session) = &self.state.active_tab().content else {
            panic!("gallery palette session");
        };
        let item = self
            .palette_items()
            .into_iter()
            .find(|item| item.is_tab && item.label == session.label)
            .expect("real palette session item");
        format!(
            "{}  —  {}, {}",
            item.label,
            item.hint.expect("synthetic secondary metadata"),
            item.shortcut_label.expect("configured quick-tab shortcut"),
        )
    }

    #[cfg(test)]
    pub(crate) fn dirty_document_close_for_gallery(
        &mut self,
        path: std::path::PathBuf,
        context: &egui::Context,
    ) {
        self.state
            .dispatch(AppCommand::OpenTextEditor { path }, context);
        let documents = self.state.documents().clone();
        let TabContent::TextEditor(editor) = &mut self.state.active_tab_mut().content else {
            panic!("gallery document must open in the real editor");
        };
        editor.set_origin_label_for_gallery("review-fixtures/editor/SOURCE.md");
        editor.set_mode_for_gallery(crate::text_editor::EditorMode::Edit);
        editor.type_for_gallery(&documents, "\nSynthetic unsaved change.\n");
        self.request_active_tab_close_for_gallery(context);
        assert!(self.overlays.pending_document_close.is_some());
    }

    #[cfg(test)]
    pub(crate) fn set_pending_document_close_origin_for_gallery(
        &mut self,
        origin: impl Into<String>,
    ) {
        self.overlays
            .pending_document_close
            .as_mut()
            .expect("gallery close request")
            .gallery_display_origin = Some(origin.into());
    }

    #[cfg(test)]
    pub(crate) fn set_active_editor_origin_for_gallery(&mut self, origin: impl Into<String>) {
        let TabContent::TextEditor(editor) = &mut self.state.active_tab_mut().content else {
            panic!("gallery document must open in the real editor");
        };
        editor.set_origin_label_for_gallery(origin);
    }

    #[cfg(test)]
    pub(crate) fn sanitize_save_as_for_gallery(&mut self) {
        self.set_active_editor_origin_for_gallery("review-fixtures/editor/NOTES.md");
        if let Some(picker) = &mut self.overlays.save_as_picker {
            picker.set_display_directory_for_gallery("/review-fixtures/save-as/listing".into());
        }
    }

    #[cfg(test)]
    pub(crate) fn configure_session_for_gallery(
        &mut self,
        read_only: bool,
        context: &egui::Context,
    ) {
        let tab = self.state.active();
        let session = self.state.session_tab_mut(tab).expect("fixture session");
        session.label = "Synthetic SSH".into();
        session
            .terminal
            .ingest(b"Synthetic session history.\r\nfixture$ ");
        if read_only {
            session
                .controller
                .set_lifecycle_for_test(festerm_session::SessionLifecycle::Exited(
                    festerm_session::SessionExit::with_exit_code(0),
                ));
        }
        if !self.state.interface_settings().confirm_session_close() {
            self.state
                .dispatch(AppCommand::ToggleConfirmSessionClose, context);
        }
    }

    pub(crate) fn request_active_tab_close_for_gallery(&mut self, context: &egui::Context) {
        let active = self.state.active();
        self.request_close_tab(active, context);
    }

    pub(crate) fn active_tab_for_gallery(&self) -> crate::tabs::TabId {
        self.state.active()
    }

    /// Re-reads every open document's source, which is what the per-frame
    /// freshness poll does on its own schedule; the gallery needs it to happen
    /// now so a fixture changed underneath an editor is in conflict by the
    /// time the frame is captured.
    pub(crate) fn refresh_documents_for_gallery(&mut self) {
        let documents = self.state.documents().clone();
        let ids: Vec<_> = documents.borrow().open_ids().collect();
        for id in ids {
            documents.borrow_mut().refresh(id);
        }
    }

    pub(crate) const fn accept_window_close_for_test(&mut self) {
        self.window_close_accepted = true;
    }

    pub(crate) fn retire_powershell_for_test(
        &mut self,
    ) -> crate::powershell::PowerShellShutdownHandle {
        let handle = crate::powershell::PowerShellShutdownHandle::pending_for_test();
        self.state.retire_powershell_for_test(handle.clone());
        handle
    }

    pub(crate) fn expire_powershell_shutdown_for_test(&mut self) {
        self.powershell_shutdown_started = Some(Instant::now() - Duration::from_secs(46));
    }

    pub(crate) fn for_test_with_configuration(configuration: Configuration) -> Self {
        let image_budget = crate::markdown_images::ImageMemoryBudget::for_context(
            &egui::Context::default(),
            configuration.interface_settings().image_memory_budget(),
        );
        let state = AppState::for_test_with_configuration(configuration);
        Self {
            state,
            last_session_pump: None,
            recording_view: Default::default(),
            recording_request: None,
            recording_preference_unsaved: false,
            pane_rects: Vec::new(),
            pane_layout_menu: None,
            pane_controls: panes::PaneControls::default(),
            pane_details_open: false,
            pane_close: None,
            image_budget,
            local_persistence_provider: PersistenceProviderKind::FestermSessiond,
            primary_tab: None,
            window_title: APPLICATION_TITLE.to_owned(),
            native_smoke: None,
            palette: PaletteState::default(),
            configuration_status: ConfigurationStartupStatus::Missing,
            configuration_reloader: ConfigurationReloader::unavailable(),
            secret_store: Ok(Arc::new(MemorySecretStore::new())),
            secure_storage_feedback: None,
            host_recipe_outcome: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            native_tunnel: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            tunnel_browser: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_browser: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_discovery: Vec::new(),
            #[cfg(feature = "experimental-dev-tunnels")]
            host_discovery_queue: std::collections::VecDeque::new(),
            #[cfg(feature = "experimental-dev-tunnels")]
            running_tunnels: Default::default(),
            #[cfg(feature = "experimental-dev-tunnels")]
            local_hosting: Default::default(),
            #[cfg(feature = "local-host-settings")]
            local_remote_access: desktop_remote_access::Controller::native(),
            inspector_restore_focus: None,
            rename_restore_focus: None,
            rename_restore_tab: None,
            clipboard_paste: None,
            overlays: OverlayState::default(),
            pending_terminal_image_save: None,
            terminal_image_copy_result: None,
            terminal_image_save_result: None,
            native_menu: festerm_macos_window::NativeMenu::unavailable(),
            native_menu_shortcut_cache: NativeMenuShortcutCache::default(),
            wake_monitor: None,
            wake_requested: Arc::new(AtomicBool::new(false)),
            automation_window: crate::application::WindowId::PRIMARY,
            automation_settings: Default::default(),
            automation_commands: Vec::new(),
            automation_command_overflow: false,
            safe_mode: false,
            open_automation_settings: false,
            focus_mode: false,
            terminal_fonts_installed: false,
            window_was_focused: true,
            effective_terminal_font: TerminalFontFamily::JetBrainsMono,
            terminal_font_generation: TerminalFontGeneration::default(),
            font_downloads: crate::font_downloads::FontDownloads::unavailable_for_test(),
            about_icon: None,
            updates: UpdateController::unavailable_for_test(),
            update_exit_requested: false,
            update_restart_authorized: false,
            update_restart_declined: false,
            quit_confirmed: false,
            safe_restart_requested: false,
            normal_restart_requested: false,
            powershell_shutdown_started: None,
            #[cfg(feature = "javascript-program-dev")]
            javascript_shutdown_settled: false,
            role: WindowRole::Primary,
            application_live_session_counts: None,
            pending_configuration_broadcast: None,
            window_close_accepted: false,
            workspace_save_requested: false,
            window_geometry: None,
            pending_geometry_save: None,
            pending_restored_windows: Vec::new(),
            #[cfg(test)]
            palette_build_count: Cell::new(0),
            #[cfg(test)]
            native_menu_shortcut_build_count: Cell::new(0),
        }
    }

    fn for_test_with_live_session(context: &egui::Context) -> (Self, TabId) {
        let (state, tab) = AppState::with_primary_session(context, None, Configuration::empty());
        let mut app = Self::for_test_with_configuration(Configuration::empty());
        app.state = state;
        (app, tab)
    }

    pub(crate) fn for_test_with_fake_ssh_session(
        events: impl IntoIterator<Item = festerm_session::SessionEvent>,
    ) -> (Self, TabId, crate::session_controller::fake::FakeSshSession) {
        let mut app = Self::for_test_with_configuration(Configuration::empty());
        let session = crate::session_controller::fake::FakeSshSession::new(events);
        let tab = app.state.replace_active_with_test_ssh_session(
            session.clone(),
            "test-user",
            "ssh.example.test",
            22,
        );
        (app, tab, session)
    }

    /// A window whose local test session was placed after opting in, so its
    /// frozen decision enables inline graphics where the build allows it.
    #[cfg(unix)]
    pub(crate) fn for_test_with_inline_graphics_session() -> (Self, TabId) {
        let mut app = Self::for_test_with_configuration(
            Configuration::empty()
                .with_interface_settings(InterfaceSettings::DEFAULT.with_inline_graphics(true))
                .unwrap(),
        );
        let tab = app.state.place_test_local_session();
        (app, tab)
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(crate) fn active_terminal_dimensions_for_test(&self) -> festerm_core::Dimensions {
        self.state
            .session_tab(self.state.active())
            .expect("active test terminal")
            .terminal
            .dimensions()
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, thread, time::Duration};

    use super::*;

    #[test]
    fn safe_mode_dominates_saved_automation_without_rewriting_it() {
        let configuration = Configuration::empty()
            .with_interface_settings(
                InterfaceSettings::DEFAULT
                    .with_mcp_enabled(true)
                    .with_javascript_enabled(true),
            )
            .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        app.set_safe_mode(true);
        app.initialize_automation_preferences();
        let context = egui::Context::default();

        assert!(!app.automation_mcp_enabled());
        assert!(!app.automation_javascript_enabled());
        assert!(app.state.configuration().interface_settings().mcp_enabled());
        assert!(app
            .state
            .configuration()
            .interface_settings()
            .javascript_enabled());

        app.toggle_automation_preference_for_test(
            crate::automation::preferences::Feature::Javascript,
            &context,
        );
        assert!(app.take_automation_command().is_none());
        assert_eq!(app.state.configuration(), &configuration);
    }

    #[cfg(feature = "javascript-program-dev")]
    #[test]
    fn safe_mode_hides_javascript_developer_commands() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.set_safe_mode(true);
        let labels = app
            .palette_items()
            .into_iter()
            .map(|item| item.label)
            .collect::<Vec<_>>();

        assert!(!labels
            .iter()
            .any(|label| label.starts_with("Start JavaScript Save Fixture")));
        assert!(!labels
            .iter()
            .any(|label| label.starts_with("Resume JavaScript Save Fixture")));
    }

    #[test]
    fn safe_mode_restart_reuses_session_and_document_confirmation() {
        let context = egui::Context::default();
        let (mut app, _) = FesTermApp::for_test_with_live_session(&context);
        app.request_safe_mode_restart(&context);

        assert!(app.overlays.pending_quit.is_some_and(|pending| {
            pending.purpose == crate::overlay_state::QuitConfirmationPurpose::RestartInSafeMode
        }));
        assert!(!app.quit_confirmed);
    }

    #[test]
    fn safe_mode_restart_revalidates_documents_after_confirmation() {
        let context = egui::Context::default();
        let (mut app, _) = FesTermApp::for_test_with_live_session(&context);
        app.request_safe_mode_restart(&context);
        assert!(app.overlays.pending_quit.is_some());

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.txt");
        std::fs::write(&path, "before\n").unwrap();
        app.state
            .dispatch(AppCommand::OpenTextEditor { path: path.clone() }, &context);
        let document = app.state.active_document().unwrap();
        app.state
            .documents()
            .borrow_mut()
            .get_mut(document)
            .unwrap()
            .text_mut()
            .sync_from_view("after\n")
            .unwrap();

        app.confirm_quit_purpose_for_test(
            crate::overlay_state::QuitConfirmationPurpose::RestartInSafeMode,
            &context,
        );
        assert!(!app.quit_confirmed);
        assert!(app.overlays.pending_document_close.is_some());
    }

    #[test]
    fn about_safe_mode_restart_uses_the_same_confirmed_exit() {
        let context = egui::Context::default();
        let (mut app, _) = FesTermApp::for_test_with_live_session(&context);
        app.overlays.about_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(520.0, 700.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("Restart in Safe Mode…").click();
        harness.run();
        assert!(harness
            .state()
            .overlays
            .pending_quit
            .is_some_and(|pending| {
                pending.purpose == crate::overlay_state::QuitConfirmationPurpose::RestartInSafeMode
            }));
    }

    #[test]
    fn about_explains_safe_mode_and_offers_normal_restart() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.set_safe_mode(true);
        app.overlays.about_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label_contains("Safe Mode is active");
        harness.get_by_label("Restart Normally…");
        assert!(harness.query_by_label("Restart in Safe Mode…").is_none());
    }

    #[test]
    fn workflow_registration_opens_automation_activity_directly() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.open_automation_settings = true;
        app.state
            .dispatch(AppCommand::OpenSettings, &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(752.0, 516.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("Registered workflows");
        assert!(harness.query_by_label("Keyboard shortcuts").is_none());
    }

    #[test]
    fn terminal_image_save_writes_exact_png_through_confirmed_destination() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("terminal-image.png");
        let destination = crate::document_store::observe_destination(&path).unwrap();
        let source =
            egui::ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 255, 0, 127]);

        assert_eq!(
            save_terminal_image_file(&source, &path, &destination).unwrap(),
            path
        );
        let decoded = image::open(&path).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 1));
        assert_eq!(decoded.as_raw(), &[255, 0, 0, 255, 0, 255, 0, 127]);
    }

    #[test]
    fn dev_tunnel_host_recipe_app_commands_persist_metadata_only_and_publish_after_save() {
        use festerm_config::host_recipes::{
            AccountReference, HostId, HostReference, MetadataCommand, MetadataOutcome,
            PublicRecipe, Recipe, RecipeError, RecipeId,
        };
        let legacy = Profile::dev_tunnel("legacy", "legacy-public.json").unwrap();
        let configuration = Configuration::new(vec![legacy.clone()]).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        app.secret_store = Err(SecretStoreError::Unsupported);
        let fixture = crate::configuration_startup::SessionNameConfigurationFixture::new();
        app.configuration_reloader =
            ConfigurationReloader::from_path_for_test(fixture.path.clone());
        let tab_count = app.state.tabs().len();
        let recipe = PublicRecipe::persistent(
            "Saved shell",
            HostReference {
                id: HostId::new(),
                account: AccountReference::Github { account_id: 42 },
            },
            Recipe::default(),
        )
        .unwrap();
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        app.apply_host_recipe_command(MetadataCommand::Save(recipe.clone()));
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            let context = egui::Context::default();
            let tab = app.state.active();
            let request = egui::Id::new("recipe-editor-save");
            screens::install_host_recipe_request_for_test(&context, tab, request);
            app.apply_host_recipe_editor_command(
                tab,
                egui::Id::new("stale-recipe-editor-save"),
                MetadataCommand::Save(recipe.clone()),
                &context,
            );
            assert!(app.state.configuration().host_recipes().is_empty());
            app.apply_host_recipe_editor_command(
                tab,
                request,
                MetadataCommand::Save(recipe.clone()),
                &context,
            );
            assert!(!screens::host_recipe_request_is_current(
                &context, tab, request
            ));
        }
        assert_eq!(
            app.host_recipe_outcome,
            Some(MetadataOutcome::Saved(recipe.id.clone()))
        );
        let saved = app.state.configuration().clone();
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::HostRecipeSaved
        );
        assert_eq!(Configuration::load_from_path(&fixture.path).unwrap(), saved);
        assert_eq!(saved.profiles(), &[legacy]);
        assert!(saved.accounts().is_empty());
        assert_eq!(app.state.tabs().len(), tab_count);
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            assert!(app.native_tunnel.is_none());
            assert!(app.tunnel_browser.is_none());
        }
        app.apply_host_recipe_command(MetadataCommand::Import(recipe.export().unwrap()));
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::HostRecipeCommandFailure(RecipeError::Duplicate)
        );
        assert!(!app.configuration_status.was_saved());
        assert!(app
            .configuration_status
            .settings_message()
            .contains("already exists"));
        assert!(app.host_recipe_outcome.is_none());
        assert_eq!(app.state.configuration(), &saved);
        let mut edit = recipe.clone();
        edit.launch.cwd = Some("/remote/future-create".into());
        app.configuration_reloader = ConfigurationReloader::unavailable();
        app.apply_host_recipe_command(MetadataCommand::Edit(edit));
        assert!(matches!(
            app.configuration_status,
            ConfigurationStartupStatus::HostRecipeSaveFailure(_)
        ));
        assert!(app.host_recipe_outcome.is_none());
        assert_eq!(app.state.configuration(), &saved);
        assert_eq!(Configuration::load_from_path(&fixture.path).unwrap(), saved);
        app.apply_host_recipe_command(MetadataCommand::Export(RecipeId::new()));
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::HostRecipeCommandFailure(RecipeError::NotFound)
        );
        assert!(!app.configuration_status.was_saved());
        assert!(!app.configuration_status.settings_message().contains("sav"));
        assert!(app.host_recipe_outcome.is_none());
        assert_eq!(app.state.configuration(), &saved);
        // Export works with no persistence service or credential store.
        app.apply_host_recipe_command(MetadataCommand::Export(recipe.id.clone()));
        let Some(MetadataOutcome::Exported(text)) = &app.host_recipe_outcome else {
            panic!("expected portable metadata export");
        };
        assert_eq!(PublicRecipe::import(text).unwrap(), recipe);
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::HostRecipeExported
        );
        assert!(!app.configuration_status.was_saved());
        app.configuration_reloader =
            ConfigurationReloader::from_path_for_test(fixture.path.clone());
        app.apply_host_recipe_command(MetadataCommand::Delete(recipe.id));
        assert!(app.state.configuration().host_recipes().is_empty());
        assert_eq!(app.state.configuration(), &configuration);
        assert_eq!(app.state.tabs().len(), tab_count);
    }

    struct FailingDeleteStore(MemorySecretStore);

    impl SecretStore for FailingDeleteStore {
        fn put(
            &self,
            secret: &festerm_secret_store::SecretBytes,
        ) -> Result<festerm_secret_store::SecretReference, SecretStoreError> {
            self.0.put(secret)
        }
        fn get(
            &self,
            reference: &festerm_secret_store::SecretReference,
        ) -> Result<festerm_secret_store::SecretBytes, SecretStoreError> {
            self.0.get(reference)
        }
        fn update(
            &self,
            reference: &festerm_secret_store::SecretReference,
            secret: &festerm_secret_store::SecretBytes,
        ) -> Result<(), SecretStoreError> {
            self.0.update(reference, secret)
        }
        fn delete(
            &self,
            _: &festerm_secret_store::SecretReference,
        ) -> Result<bool, SecretStoreError> {
            Err(SecretStoreError::BackendFailure)
        }
    }

    #[test]
    fn configuration_notice_does_not_expire_before_its_first_render() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.report_configuration_notice("Configuration may have changed.");
        app.overlays.configuration_notice.as_mut().unwrap().1 =
            Instant::now() - Duration::from_secs(30);
        let context = egui::Context::default();
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            app.show_transient_notice(ui.ctx());
        });
        output.textures_delta.clear();
        assert!(app.overlays.configuration_notice.as_ref().unwrap().1 > Instant::now());
        assert!(app.overlays.configuration_notice_rendered);
    }

    #[test]
    fn delayed_secondary_session_name_notice_gets_full_visible_lifetime() {
        use crate::configuration_startup::ConfigurationLoadFailure;

        let context = egui::Context::default();
        let primary = FesTermApp::for_test_with_configuration(Configuration::empty());
        let (configuration, status, reloader, secret_store, documents) =
            primary.shared_application_services();
        let mut secondary = FesTermApp::secondary_window(
            &context,
            configuration,
            status,
            reloader,
            secret_store,
            documents,
        );
        secondary.show_session_name_persistence_notice(
            &context,
            false,
            Some(ConfigurationLoadFailure::SaveBusy),
        );
        assert!(secondary.overlays.configuration_notice.is_none());
        let first_render = Instant::now() + Duration::from_secs(17);
        assert!(secondary
            .overlays
            .session_name_notices
            .front()
            .unwrap()
            .visible_until
            .is_none());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output = context.run_ui(input.clone(), |ui| {
                secondary.show_transient_notice_at(ui.ctx(), first_render);
            });
            output.textures_delta.clear();
        }
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains("blocked before writing")
                    && text.galley.job.text.contains("no in-process save was unresolved")
                    && !text.galley.job.text.contains("Retry")
        )));
        assert_eq!(
            secondary
                .overlays
                .session_name_notices
                .front()
                .unwrap()
                .visible_until,
            Some(first_render + Duration::from_secs(8))
        );

        secondary.report_configuration_notice("Separate configuration warning.");
        let mut output = context.run_ui(input.clone(), |ui| {
            secondary.show_transient_notice_at(ui.ctx(), first_render + Duration::from_secs(7));
        });
        output.textures_delta.clear();
        assert!(!secondary.overlays.session_name_notices.is_empty());
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output = context.run_ui(input.clone(), |ui| {
                secondary.show_transient_notice_at(ui.ctx(), first_render + Duration::from_secs(8));
            });
            output.textures_delta.clear();
        }
        assert!(secondary.overlays.session_name_notices.is_empty());
        assert!(secondary.overlays.configuration_notice.is_some());
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains("Separate configuration warning")
        )));
        assert!(!output.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains("blocked before writing")
        )));
    }

    #[test]
    fn queued_prewrite_and_busy_notices_remain_truthful_after_unknown_save() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
            SAVE_BUSY_MESSAGE, UNKNOWN_SAVE_MESSAGE,
        };

        for earlier_failure in [
            ConfigurationLoadFailure::Unreadable,
            ConfigurationLoadFailure::SaveBusy,
        ] {
            let fixture = SessionNameConfigurationFixture::new();
            let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
            let configuration = Configuration::empty();
            let earlier = reloader.clone().with_save_failure_for_test(earlier_failure);
            assert_eq!(
                earlier.save_configuration(&configuration),
                Err(earlier_failure)
            );
            assert!(!fixture.path.exists());
            let context = egui::Context::default();
            let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
            app.configuration_reloader = reloader.clone();
            app.show_session_name_persistence_notice(&context, false, Some(earlier_failure));

            let later = reloader
                .clone()
                .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
            assert_eq!(
                later.save_configuration(&configuration),
                Err(ConfigurationLoadFailure::OutcomeUnknown)
            );
            assert_eq!(
                Configuration::load_from_path(&fixture.path).unwrap(),
                configuration
            );
            assert_eq!(
                reloader.save_configuration(&configuration),
                Err(ConfigurationLoadFailure::ReconciliationRequired)
            );
            app.show_session_name_persistence_notice(
                &context,
                false,
                Some(ConfigurationLoadFailure::OutcomeUnknown),
            );
            if earlier_failure == ConfigurationLoadFailure::SaveBusy {
                app.report_configuration_notice(SAVE_BUSY_MESSAGE);
                app.report_configuration_notice(UNKNOWN_SAVE_MESSAGE);
            }

            let first_render = Instant::now() + Duration::from_secs(30);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            for (elapsed, expected) in [
                (0, "This session naming change applied locally"),
                (8, "whether it was saved is unknown"),
            ] {
                let mut output = egui::FullOutput::default();
                for _ in 0..3 {
                    output = context.run_ui(input.clone(), |ui| {
                        app.show_transient_notice_at(
                            ui.ctx(),
                            first_render + Duration::from_secs(elapsed),
                        )
                    });
                    output.textures_delta.clear();
                }
                let text = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text.contains(expected) => {
                        Some(text.galley.job.text.as_str())
                    }
                    _ => None,
                });
                let text = text.expect("the queued notice is rendered");
                assert!(!text.contains("will not survive restart"));
                assert!(!text.contains("Retry after it completes"));
                assert_eq!(
                    app.overlays
                        .session_name_notices
                        .front()
                        .unwrap()
                        .visible_until,
                    Some(first_render + Duration::from_secs(elapsed + 8))
                );
                if elapsed == 0 {
                    assert!(text.contains("reconcile manually"));
                    assert!(!text.contains("Retry"));
                    if earlier_failure == ConfigurationLoadFailure::SaveBusy {
                        assert!(text.contains("blocked before writing"));
                    } else {
                        assert!(text.contains("this save did not write its candidate"));
                    }
                } else {
                    assert!(text.contains("reconcile manually"));
                    assert!(!text.contains("Retry"));
                }
                if earlier_failure == ConfigurationLoadFailure::SaveBusy {
                    let shared = output.shapes.iter().find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text
                                .galley
                                .job
                                .text
                                .contains("This save was blocked before writing") =>
                        {
                            Some(text.galley.job.text.as_str())
                        }
                        _ => None,
                    });
                    let shared = shared.expect("the shared busy notice is rendered");
                    assert!(!shared.contains("Retry"));
                    assert!(shared.contains("save outcome is unknown"));
                }
            }
            context
                .run_ui(input, |ui| {
                    app.show_transient_notice_at(ui.ctx(), first_render + Duration::from_secs(16))
                })
                .drop_without_applying_deltas();
            assert!(app.overlays.session_name_notices.is_empty());
        }
    }

    #[test]
    fn delayed_session_save_notices_track_unrelated_gate_changes_after_banner_expiry() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
            UNKNOWN_SAVE_MESSAGE,
        };

        fn render(app: &mut FesTermApp, context: &egui::Context, now: Instant) -> Vec<String> {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let mut output = egui::FullOutput::default();
            for _ in 0..3 {
                output = context.run_ui(input.clone(), |ui| {
                    app.show_transient_notice_at(ui.ctx(), now);
                });
                output.textures_delta.clear();
            }
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect()
        }

        for earlier_failure in [
            ConfigurationLoadFailure::Unreadable,
            ConfigurationLoadFailure::SaveBusy,
        ] {
            for transition in ["already-unknown", "later-unknown", "later-poisoned"] {
                let fixture = SessionNameConfigurationFixture::new();
                let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
                let original = Configuration::empty();
                let unrelated =
                    Configuration::new(vec![
                        Profile::local("unrelated", "sh", vec![], None).unwrap()
                    ])
                    .unwrap();
                let first = reloader.clone().with_save_failure_for_test(earlier_failure);
                assert_eq!(first.save_configuration(&original), Err(earlier_failure));
                let context = egui::Context::default();
                let mut app = FesTermApp::for_test_with_configuration(original);
                app.configuration_reloader = reloader.clone();
                app.show_session_name_notice(&context, SessionNameNoticeKind::LiveOnly);
                app.show_session_name_notice(&context, SessionNameNoticeKind::SecretLike);
                app.show_session_name_persistence_notice(&context, false, Some(earlier_failure));

                if transition == "already-unknown" {
                    let later = reloader
                        .clone()
                        .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
                    assert_eq!(
                        later.save_configuration(&unrelated),
                        Err(ConfigurationLoadFailure::OutcomeUnknown)
                    );
                    app.report_configuration_notice(UNKNOWN_SAVE_MESSAGE);
                }

                let first_render = Instant::now() + Duration::from_secs(30);
                let texts = render(&mut app, &context, first_render);
                let live_only = texts
                    .iter()
                    .find(|text| text.contains("open tab only"))
                    .unwrap();
                if transition == "already-unknown" {
                    assert!(live_only.contains("reconcile manually"));
                } else {
                    assert!(live_only.contains("no in-process save was unresolved"));
                }
                assert!(
                    render(&mut app, &context, first_render + Duration::from_secs(8))
                        .iter()
                        .any(|text| text.contains("secret-like"))
                );
                let texts = render(&mut app, &context, first_render + Duration::from_secs(16));
                assert!(app.overlays.configuration_notice.is_none());
                let notice = texts
                    .iter()
                    .find(|text| text.contains("This session naming change applied locally"))
                    .unwrap();
                assert!(!notice.contains("Retry"));
                assert!(!notice.contains("will not survive restart"));
                if earlier_failure == ConfigurationLoadFailure::SaveBusy {
                    assert!(notice.contains("blocked before writing"));
                } else {
                    assert!(notice.contains("this save did not write its candidate"));
                }
                if transition == "already-unknown" {
                    assert!(notice.contains("reconcile manually"));
                    assert_eq!(
                        Configuration::load_from_path(&fixture.path).unwrap(),
                        unrelated
                    );
                } else {
                    assert!(notice.contains("no in-process save was unresolved"));
                    let guard = reloader.hold_save_gate_for_test();
                    let texts = render(&mut app, &context, first_render + Duration::from_secs(17));
                    let notice = texts
                        .iter()
                        .find(|text| text.contains("This session naming change applied locally"))
                        .unwrap();
                    assert!(notice.contains("save is in progress"));
                    assert!(!notice.contains("Retry"));
                    drop(guard);

                    if transition == "later-poisoned" {
                        let later = reloader.clone().with_panic_after_installation_for_test();
                        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let _ = later.save_configuration(&unrelated);
                        }))
                        .is_err());
                    } else {
                        let later = reloader
                            .clone()
                            .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
                        assert_eq!(
                            later.save_configuration(&unrelated),
                            Err(ConfigurationLoadFailure::OutcomeUnknown)
                        );
                    }
                    let texts = render(&mut app, &context, first_render + Duration::from_secs(18));
                    let notice = texts
                        .iter()
                        .find(|text| text.contains("This session naming change applied locally"))
                        .unwrap();
                    assert!(notice.contains("reconcile manually"));
                    assert!(!notice.contains("Retry"));
                }
                assert_eq!(
                    app.overlays
                        .session_name_notices
                        .front()
                        .unwrap()
                        .visible_until,
                    Some(first_render + Duration::from_secs(24))
                );
                render(&mut app, &context, first_render + Duration::from_secs(24));
                assert!(app.overlays.session_name_notices.is_empty());
            }
        }
    }

    #[test]
    fn repeated_configuration_notice_renews_visible_lifetime_without_duplication() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let first = SecretCleanupNotice::ProfileRetained.message();
        let other = SecretCleanupNotice::ImportCleanupFailed.message();
        let start = Instant::now();
        app.report_configuration_notice_at(first, start);
        app.report_configuration_notice_at(other, start);
        app.overlays.configuration_notice_rendered = true;
        app.report_configuration_notice_at(first, start + Duration::from_secs(11));
        let (text, deadline) = app.overlays.configuration_notice.as_ref().unwrap();
        assert_eq!(*deadline, start + Duration::from_secs(23));
        assert_eq!(text.matches(first).count(), 1);
        assert_eq!(text.matches(other).count(), 1);
        assert!(text.len() < 4096);
        assert!(!app.overlays.configuration_notice_rendered);
    }

    #[test]
    fn repeated_shared_notice_renews_after_originating_window_closes() {
        let context = egui::Context::default();
        let mut primary = FesTermApp::for_test_with_configuration(Configuration::empty());
        let message = SecretCleanupNotice::ProfileRetained.message();
        primary.report_configuration_notice(message);
        let previous_deadline = Instant::now() + Duration::from_secs(2);
        primary.overlays.configuration_notice.as_mut().unwrap().1 = previous_deadline;
        primary.overlays.configuration_notice_rendered = true;
        let (configuration, status, reloader, secret_store, documents) =
            primary.shared_application_services();
        let mut secondary = FesTermApp::secondary_window(
            &context,
            configuration,
            status,
            reloader,
            secret_store,
            documents,
        );
        secondary.publish_shared_notice(SecretCleanupNotice::ProfileRetained);
        drop(secondary);
        primary.frame_logic(&context);
        let (text, deadline) = primary.overlays.configuration_notice.as_ref().unwrap();
        assert!(deadline.duration_since(previous_deadline) >= Duration::from_secs(9));
        assert_eq!(text.matches(message).count(), 1);
        assert!(!primary.overlays.configuration_notice_rendered);
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            primary.show_transient_notice(ui.ctx());
        });
        output.textures_delta.clear();
        assert!(primary.overlays.configuration_notice_rendered);
    }

    #[test]
    fn postpass_profile_usage_unknown_and_blocked_wake_idle_viewport() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
        };
        for blocked in [false, true] {
            for secondary in [false, true] {
                let fixture = SessionNameConfigurationFixture::new();
                let configuration =
                    Configuration::new(vec![Profile::local("saved", "sh", vec![], None).unwrap()])
                        .unwrap();
                configuration.save_to_path(&fixture.path).unwrap();
                let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
                if blocked {
                    let first = reloader
                        .clone()
                        .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
                    assert_eq!(
                        first.save_configuration(&configuration),
                        Err(ConfigurationLoadFailure::OutcomeUnknown)
                    );
                }
                let mut app = FesTermApp::for_test_with_configuration(configuration);
                app.configuration_reloader = if blocked {
                    reloader
                } else {
                    reloader.with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown)
                };
                let context = egui::Context::default();
                let viewport = if secondary {
                    egui::ViewportId::from_hash_of("usage-secondary")
                } else {
                    egui::ViewportId::ROOT
                };
                let mut input = egui::RawInput {
                    viewport_id: viewport,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..Default::default()
                };
                input.viewports.entry(viewport).or_default();
                for _ in 0..4 {
                    context
                        .run_ui(input.clone(), |_| {})
                        .drop_without_applying_deltas();
                }
                assert!(!context.has_requested_repaint_for(&viewport));
                let mut output = context.run_ui(input.clone(), |ui| {
                    app.show_transient_notice(ui.ctx());
                    app.record_profile_launch("saved", ui.ctx());
                    assert!(ui.ctx().has_requested_repaint_for(&viewport));
                });
                output.textures_delta.clear();
                for _ in 0..3 {
                    output =
                        context.run_ui(input.clone(), |ui| app.show_transient_notice(ui.ctx()));
                    output.textures_delta.clear();
                }
                let expected = if blocked {
                    "blocked"
                } else {
                    "outcome is unknown"
                };
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text.contains(expected))), "blocked={blocked} secondary={secondary}");
            }
        }
    }

    #[test]
    fn ssh_credential_cleanup_failure_is_visible_on_terminal() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
        };
        use festerm_secret_store::SecretBytes;
        for mode in ["profile-change", "save-failure", "previous-secret"] {
            let fixture = SessionNameConfigurationFixture::new();
            let store = Arc::new(FailingDeleteStore(MemorySecretStore::new()));
            let old = store.put(&SecretBytes::copy_from_slice(b"old")).unwrap();
            let new = store.put(&SecretBytes::copy_from_slice(b"new")).unwrap();
            let profile = Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24)
                .unwrap()
                .with_credential_reference(old.duplicate_for_transport())
                .unwrap();
            let configuration = Configuration::new(vec![profile.clone()]).unwrap();
            configuration.save_to_path(&fixture.path).unwrap();
            let (mut app, _, _) = FesTermApp::for_test_with_fake_ssh_session([]);
            app.state
                .replace_configuration(if mode == "profile-change" {
                    Configuration::empty()
                } else {
                    configuration
                });
            let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
            app.configuration_reloader = if mode == "save-failure" {
                reloader.with_save_failure_for_test(ConfigurationLoadFailure::Unreadable)
            } else {
                reloader
            };
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    new.duplicate_for_transport(),
                    store.clone(),
                    app.configuration_reloader.secret_cleanup_failure(),
                    SecretCleanupNotice::ProfilePending,
                    egui::Context::default(),
                )))
                .is_ok());
            app.overlays.pending_password_store = Some(PendingPasswordStore {
                expected_profile: profile,
                receiver,
                profile_id: "saved".into(),
                store: store.clone(),
                launch_after_store: None,
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: app.state.active(),
                launch_epoch: app.state.input_ownership_epoch(),
            });
            let context = egui::Context::default();
            app.process_pending_password_store(&context);
            assert!(store.get(&old).is_ok() && store.get(&new).is_ok());
            let notice = &app.overlays.configuration_notice.as_ref().unwrap().0;
            assert!(
                notice.contains("cleanup") || notice.contains("could not be removed"),
                "{mode}: {notice}"
            );
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let mut output = egui::FullOutput::default();
            for _ in 0..3 {
                output = context.run_ui(input.clone(), |ui| app.show_transient_notice(ui.ctx()));
                output.textures_delta.clear();
            }
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape, egui::Shape::Text(text) if text.galley.job.text.contains("Reconcile secure storage manually")
            )), "{mode}");
        }
    }

    #[test]
    fn ssh_queued_and_late_credential_cleanup_failures_reach_primary() {
        for late in [false, true] {
            let context = egui::Context::default();
            let profile =
                Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24).unwrap();
            let mut primary = FesTermApp::for_test_with_configuration(
                Configuration::new(vec![profile.clone()]).unwrap(),
            );
            let (configuration, status, reloader, secret_store, documents) =
                primary.shared_application_services();
            let mut secondary = FesTermApp::secondary_window(
                &context,
                configuration,
                status,
                reloader,
                secret_store,
                documents,
            );
            let store = Arc::new(FailingDeleteStore(MemorySecretStore::new()));
            let reference = store
                .put(&festerm_secret_store::SecretBytes::copy_from_slice(
                    b"fixture",
                ))
                .unwrap();
            let secret = PendingSecret::new(
                reference.duplicate_for_transport(),
                store.clone(),
                secondary.configuration_reloader.secret_cleanup_failure(),
                SecretCleanupNotice::ProfilePending,
                context.clone(),
            );
            let (sender, receiver) = mpsc::sync_channel(1);
            secondary.overlays.pending_password_store = Some(PendingPasswordStore {
                expected_profile: profile,
                receiver,
                profile_id: "saved".into(),
                store: store.clone(),
                launch_after_store: None,
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: secondary.state.active(),
                launch_epoch: secondary.state.input_ownership_epoch(),
            });
            if late {
                drop(secondary);
                assert!(sender.send(Ok(secret)).is_err());
            } else {
                assert!(sender.send(Ok(secret)).is_ok());
                drop(secondary);
            }
            primary.frame_logic(&context);
            assert!(store.get(&reference).is_ok());
            assert!(primary
                .overlays
                .configuration_notice
                .as_ref()
                .unwrap()
                .0
                .contains("could not be removed"));
        }
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn tunnel_connect_token_cancel_cleanup_notice_is_type_neutral() {
        use festerm_secret_store::SecretBytes;
        let context = egui::Context::default();
        let profile = Profile::named_dev_tunnel("private-profile", "owned.usw3").unwrap();
        let mut primary =
            FesTermApp::for_test_with_configuration(Configuration::new(vec![profile]).unwrap());
        let (configuration, status, reloader, _, documents) = primary.shared_application_services();
        let store: Arc<dyn SecretStore> = Arc::new(FailingDeleteStore(MemorySecretStore::new()));
        let mut secondary = FesTermApp::secondary_window(
            &context,
            configuration,
            status,
            reloader,
            Ok(Arc::clone(&store)),
            documents,
        );
        secondary.store_credential_for_profile(
            "private-profile".to_owned(),
            festerm_config::CredentialKind::Password,
            || SecretBytes::copy_from_slice(b"private-secret-canary"),
            None,
            &context,
        );
        let pending = secondary.overlays.pending_password_store.take().unwrap();
        let secret = pending
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        drop(pending);
        drop(secondary);
        drop(secret);
        primary.frame_logic(&context);
        let text = &primary.overlays.configuration_notice.as_ref().unwrap().0;
        assert!(text.contains("profile credential") && text.contains("could not be removed"));
        assert!(!text.contains("SSH"));
        assert!(!text.contains("private-profile"));
        assert!(!text.contains("private-secret-canary"));
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn tunnel_connect_token_cleanup_failure_notices_are_type_neutral() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
        };
        use festerm_secret_store::SecretBytes;

        for mode in ["profile-change", "save-failure", "previous-secret"] {
            let fixture = SessionNameConfigurationFixture::new();
            let store = Arc::new(FailingDeleteStore(MemorySecretStore::new()));
            let old = store.put(&SecretBytes::copy_from_slice(b"old")).unwrap();
            let new = store
                .put(&SecretBytes::copy_from_slice(b"private-secret-canary"))
                .unwrap();
            let profile = Profile::named_dev_tunnel("private-profile", "owned.usw3")
                .unwrap()
                .with_tunnel_connect_credential(old.duplicate_for_transport())
                .unwrap();
            let configuration = Configuration::new(vec![profile.clone()]).unwrap();
            configuration.save_to_path(&fixture.path).unwrap();
            let initial = if mode == "profile-change" {
                Configuration::empty()
            } else {
                configuration
            };
            let mut app = FesTermApp::for_test_with_configuration(initial);
            let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
            app.configuration_reloader = if mode == "save-failure" {
                reloader.with_save_failure_for_test(ConfigurationLoadFailure::Unreadable)
            } else {
                reloader
            };
            let context = egui::Context::default();
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    new.duplicate_for_transport(),
                    store.clone(),
                    app.configuration_reloader.secret_cleanup_failure(),
                    SecretCleanupNotice::ProfilePending,
                    context.clone(),
                )))
                .is_ok());
            app.overlays.pending_password_store = Some(PendingPasswordStore {
                expected_profile: profile,
                receiver,
                profile_id: "private-profile".to_owned(),
                store: store.clone(),
                launch_after_store: None,
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: app.state.active(),
                launch_epoch: app.state.input_ownership_epoch(),
            });
            app.process_pending_password_store(&context);
            let text = &app.overlays.configuration_notice.as_ref().unwrap().0;
            assert!(
                text.contains("credential") && text.contains("Reconcile"),
                "{mode}"
            );
            assert!(
                !text.contains("SSH") && !text.contains("private-profile"),
                "{mode}"
            );
            assert!(!text.contains("private-secret-canary"), "{mode}");
            assert!(store.get(&old).is_ok() && store.get(&new).is_ok(), "{mode}");
        }
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn blocked_tunnel_connect_token_retention_notice_is_type_neutral() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
        };
        use festerm_secret_store::SecretBytes;

        for busy in [false, true] {
            let fixture = SessionNameConfigurationFixture::new();
            let store = Arc::new(MemorySecretStore::new());
            let old = store.put(&SecretBytes::copy_from_slice(b"old")).unwrap();
            let new = store
                .put(&SecretBytes::copy_from_slice(b"private-secret-canary"))
                .unwrap();
            let profile = Profile::named_dev_tunnel("private-profile", "owned.usw3")
                .unwrap()
                .with_tunnel_connect_credential(old.duplicate_for_transport())
                .unwrap();
            let configuration = Configuration::new(vec![profile.clone()]).unwrap();
            configuration.save_to_path(&fixture.path).unwrap();
            let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
            let reloader = if busy {
                reloader.with_save_failure_for_test(ConfigurationLoadFailure::SaveBusy)
            } else {
                let first = reloader
                    .clone()
                    .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
                assert_eq!(
                    first.save_configuration(&configuration),
                    Err(ConfigurationLoadFailure::OutcomeUnknown)
                );
                reloader
            };
            let context = egui::Context::default();
            let mut primary = FesTermApp::for_test_with_configuration(configuration.clone());
            primary.configuration_reloader = reloader;
            let (config, status, reloader, secret_store, documents) =
                primary.shared_application_services();
            let mut secondary = FesTermApp::secondary_window(
                &context,
                config,
                status,
                reloader,
                secret_store,
                documents,
            );
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    new.duplicate_for_transport(),
                    store.clone(),
                    secondary.configuration_reloader.secret_cleanup_failure(),
                    SecretCleanupNotice::ProfilePending,
                    context.clone(),
                )))
                .is_ok());
            secondary.overlays.pending_password_store = Some(PendingPasswordStore {
                expected_profile: profile,
                receiver,
                profile_id: "private-profile".to_owned(),
                store: store.clone(),
                launch_after_store: None,
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: secondary.state.active(),
                launch_epoch: secondary.state.input_ownership_epoch(),
            });
            secondary.process_pending_password_store(&context);
            drop(secondary);
            primary.frame_logic(&context);
            let text = &primary.overlays.configuration_notice.as_ref().unwrap().0;
            assert!(text.contains("candidate profile credential") && text.contains("retained"));
            assert!(!text.contains("SSH"));
            assert!(!text.contains("private-profile"));
            assert!(!text.contains("private-secret-canary"));
            assert!(store.get(&old).is_ok() && store.get(&new).is_ok());
            assert_eq!(
                Configuration::load_from_path(&fixture.path).unwrap(),
                configuration
            );
        }
    }

    #[test]
    fn ssh_panic_after_install_retains_candidate_and_poison_blocks_saves() {
        use crate::configuration_startup::{
            ConfigurationLoadFailure, ConfigurationReloader, SessionNameConfigurationFixture,
        };
        let fixture = SessionNameConfigurationFixture::new();
        let profile = Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24).unwrap();
        let configuration = Configuration::new(vec![profile.clone()]).unwrap();
        configuration.save_to_path(&fixture.path).unwrap();
        let reloader = ConfigurationReloader::from_path_for_test(fixture.path.clone());
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        app.configuration_reloader = reloader.clone().with_panic_after_installation_for_test();
        let store = Arc::new(MemorySecretStore::new());
        let reference = store
            .put(&festerm_secret_store::SecretBytes::copy_from_slice(
                b"fixture",
            ))
            .unwrap();
        let secret = PendingSecret::new(
            reference.duplicate_for_transport(),
            store.clone(),
            reloader.secret_cleanup_failure(),
            SecretCleanupNotice::ProfilePending,
            egui::Context::default(),
        );
        let (sender, receiver) = mpsc::sync_channel(1);
        assert!(sender.send(Ok(secret)).is_ok());
        app.overlays.pending_password_store = Some(PendingPasswordStore {
            expected_profile: profile,
            receiver,
            profile_id: "saved".into(),
            store: store.clone(),
            launch_after_store: None,
            credential_kind: festerm_config::CredentialKind::Password,
            launch_tab: app.state.active(),
            launch_epoch: app.state.input_ownership_epoch(),
        });
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || app.process_pending_password_store(&egui::Context::default())
        ))
        .is_err());
        let installed = Configuration::load_from_path(&fixture.path).unwrap();
        assert!(installed.profile("saved").unwrap().credential_reference() == Some(&reference));
        assert!(store.get(&reference).is_ok());
        assert_eq!(
            reloader.save_configuration(&configuration),
            Err(ConfigurationLoadFailure::ReconciliationRequired)
        );
        assert_eq!(
            Configuration::load_from_path(&fixture.path).unwrap(),
            installed
        );
    }

    #[test]
    fn unresolved_save_blocks_same_frame_update_and_retains_later_credentials() {
        use crate::configuration_startup::{ConfigurationLoadFailure, ConfigurationReloader};
        use festerm_secret_store::{MemorySecretStore, SecretBytes, SecretStore};

        let directory = tempfile::Builder::new()
            .prefix("credential-latch-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let store = Arc::new(MemorySecretStore::new());
        let old = store.put(&SecretBytes::copy_from_slice(b"old")).unwrap();
        let first = store.put(&SecretBytes::copy_from_slice(b"first")).unwrap();
        let later = store.put(&SecretBytes::copy_from_slice(b"later")).unwrap();
        let profile =
            festerm_config::Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24)
                .unwrap()
                .with_credential_reference(old.duplicate_for_transport())
                .unwrap();
        let config = Configuration::new(vec![profile.clone()]).unwrap();
        config.save_to_path(&path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(config.clone());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone())
            .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
        let cleanup_failure = app.configuration_reloader.secret_cleanup_failure();
        let launch_tab = app.state.active();
        let launch_epoch = app.state.input_ownership_epoch();
        let pending = |reference: &festerm_secret_store::SecretReference| {
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    reference.duplicate_for_transport(),
                    store.clone(),
                    cleanup_failure.clone(),
                    SecretCleanupNotice::ProfilePending,
                    egui::Context::default(),
                )))
                .is_ok());
            PendingPasswordStore {
                expected_profile: profile.clone(),
                receiver,
                profile_id: "saved".into(),
                store: store.clone(),
                launch_after_store: Some(StoredCredentialLaunch::Sftp {
                    local_bind: crate::local_bind::ResolvedLocalBind::Automatic,
                }),
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab,
                launch_epoch,
            }
        };
        let tab_count = app.state.tabs().len();
        app.overlays.pending_password_store = Some(pending(&first));
        app.process_pending_password_store(&egui::Context::default());
        let installed = Configuration::load_from_path(&path).unwrap();
        assert!(installed.profile("saved").unwrap().credential_reference() == Some(&first));
        assert!(store.get(&first).is_ok());
        assert!(store.get(&old).is_ok());

        let (shared, status, reloader, secret_store, documents) = app.shared_application_services();
        let mut sibling = FesTermApp::secondary_window(
            &egui::Context::default(),
            shared,
            status,
            reloader,
            secret_store,
            documents,
        );
        sibling.updates = UpdateController::inert_for_test();
        sibling.updates.restore_schedule(true, Some(1_000), None);
        assert!(sibling.updates.poll_schedule(9_999_998));
        sibling.persist_update_check();
        assert_eq!(Configuration::load_from_path(&path).unwrap(), installed);
        assert!(sibling
            .overlays
            .configuration_notice
            .as_ref()
            .unwrap()
            .0
            .contains("blocked"));

        app.updates = UpdateController::inert_for_test();
        app.updates.restore_schedule(true, Some(1_000), None);
        assert!(app.updates.poll_schedule(9_999_999));
        app.persist_update_check();
        assert_eq!(Configuration::load_from_path(&path).unwrap(), installed);
        assert_eq!(app.state.configuration(), &config);
        assert!(app
            .overlays
            .configuration_notice
            .as_ref()
            .unwrap()
            .0
            .contains("blocked"));

        app.overlays.pending_password_store = Some(pending(&first));
        app.process_pending_password_store(&egui::Context::default());
        assert!(store.get(&first).is_ok());
        app.overlays.pending_password_store = Some(pending(&later));
        app.process_pending_password_store(&egui::Context::default());
        assert_eq!(Configuration::load_from_path(&path).unwrap(), installed);
        assert!(store.get(&first).is_ok());
        assert!(store.get(&old).is_ok());
        assert!(store.get(&later).is_ok());
        assert_eq!(app.state.tabs().len(), tab_count);
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::PasswordCredentialSaveFailure(
                ConfigurationLoadFailure::ReconciliationRequired
            )
        );
        let notice = &app.overlays.configuration_notice.as_ref().unwrap().0;
        assert!(notice.contains("retained") && notice.contains("restart"));

        app.take_shared_cleanup_failures();
        app.overlays.configuration_notice = None;
        sibling.overlays.pending_password_store = Some(pending(&later));
        sibling.process_pending_password_store(&egui::Context::default());
        drop(sibling);
        let context = egui::Context::default();
        app.frame_logic(&context);
        assert!(app
            .overlays
            .configuration_notice
            .as_ref()
            .unwrap()
            .0
            .contains("candidate profile credential"));
        assert!(store.get(&later).is_ok());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output = context.run_ui(input.clone(), |ui| app.show_transient_notice(ui.ctx()));
            output.textures_delta.clear();
        }
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text) if text.galley.job.text.contains("candidate profile credential")
        )));
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn unresolved_save_blocks_import_and_retains_later_destination() {
        use crate::configuration_startup::{ConfigurationLoadFailure, ConfigurationReloader};
        let directory = tempfile::Builder::new()
            .prefix("import-latch-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone())
            .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
        let import = crate::tunnel_profile_import::PublicProfileImport::parse(
            &crate::tunnel_profile_import::fixture_json().to_string(),
        )
        .unwrap();
        app.import_public_tunnel_profile(import.clone());
        let installed = Configuration::load_from_path(&path).unwrap();
        let destination = installed
            .profile("server-one")
            .unwrap()
            .as_dev_tunnel()
            .unwrap()
            .destination_file();
        assert!(std::path::Path::new(destination).is_file());
        app.import_public_tunnel_profile(import);
        assert_eq!(Configuration::load_from_path(&path).unwrap(), installed);
        assert!(std::path::Path::new(destination).is_file());
        assert_eq!(
            fs::read_dir(directory.path().join("tunnel-profiles"))
                .unwrap()
                .count(),
            2
        );
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::ProfileSaveFailure(
                ConfigurationLoadFailure::ReconciliationRequired
            )
        );
        assert!(app
            .overlays
            .configuration_notice
            .as_ref()
            .unwrap()
            .0
            .contains("retained"));
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn busy_save_retains_import_destination_and_reports_reconciliation() {
        use crate::configuration_startup::{ConfigurationLoadFailure, ConfigurationReloader};
        let directory = tempfile::Builder::new()
            .prefix("import-busy-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let original = Configuration::empty();
        original.save_to_path(&path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(original.clone());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone())
            .with_save_failure_for_test(ConfigurationLoadFailure::SaveBusy);
        let import = crate::tunnel_profile_import::PublicProfileImport::parse(
            &crate::tunnel_profile_import::fixture_json().to_string(),
        )
        .unwrap();
        app.import_public_tunnel_profile(import);
        assert_eq!(Configuration::load_from_path(&path).unwrap(), original);
        assert_eq!(
            fs::read_dir(directory.path().join("tunnel-profiles"))
                .unwrap()
                .count(),
            1
        );
        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::ProfileSaveFailure(ConfigurationLoadFailure::SaveBusy)
        );
        let notice = &app.overlays.configuration_notice.as_ref().unwrap().0;
        assert!(notice.contains("retained") && notice.contains("reconcile"));
    }

    #[test]
    fn persistence_outcome_credential_save_retains_or_cleans_new_secret() {
        use crate::configuration_startup::{ConfigurationLoadFailure, ConfigurationReloader};
        use festerm_secret_store::{MemorySecretStore, SecretBytes, SecretStore};

        for failure in [
            ConfigurationLoadFailure::Unreadable,
            ConfigurationLoadFailure::OutcomeUnknown,
            ConfigurationLoadFailure::SaveBusy,
        ] {
            let directory = tempfile::Builder::new()
                .prefix("credential-outcome-")
                .tempdir_in(std::env::current_dir().unwrap())
                .unwrap();
            let path = directory.path().join("config.toml");
            let store = Arc::new(MemorySecretStore::new());
            let old = store
                .put(&SecretBytes::copy_from_slice(b"old fixture"))
                .unwrap();
            let new = store
                .put(&SecretBytes::copy_from_slice(b"new fixture"))
                .unwrap();
            let profile =
                festerm_config::Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24)
                    .unwrap()
                    .with_credential_reference(old.duplicate_for_transport())
                    .unwrap();
            let config = Configuration::new(vec![profile.clone()]).unwrap();
            config.save_to_path(&path).unwrap();
            let mut primary = FesTermApp::for_test_with_configuration(config.clone());
            primary.configuration_reloader =
                ConfigurationReloader::from_path_for_test(path.clone())
                    .with_save_failure_for_test(failure);
            let context = egui::Context::default();
            let (configuration, status, reloader, secret_store, documents) =
                primary.shared_application_services();
            let mut app = FesTermApp::secondary_window(
                &context,
                configuration,
                status,
                reloader,
                secret_store,
                documents,
            );
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    new.duplicate_for_transport(),
                    store.clone(),
                    app.configuration_reloader.secret_cleanup_failure(),
                    SecretCleanupNotice::ProfilePending,
                    egui::Context::default(),
                )))
                .is_ok());
            app.overlays.pending_password_store = Some(PendingPasswordStore {
                expected_profile: profile,
                receiver,
                profile_id: "saved".into(),
                store: store.clone(),
                launch_after_store: Some(StoredCredentialLaunch::Sftp {
                    local_bind: crate::local_bind::ResolvedLocalBind::Automatic,
                }),
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: app.state.active(),
                launch_epoch: app.state.input_ownership_epoch(),
            });
            let tabs_before = app.state.tabs().len();
            app.process_pending_password_store(&egui::Context::default());
            assert_eq!(app.state.tabs().len(), tabs_before);
            assert_eq!(app.state.configuration(), &config);
            assert!(store.get(&old).is_ok());
            if failure == ConfigurationLoadFailure::OutcomeUnknown {
                assert!(store.get(&new).is_ok());
                assert!(
                    Configuration::load_from_path(&path)
                        .unwrap()
                        .profile("saved")
                        .unwrap()
                        .credential_reference()
                        == Some(&new)
                );
                assert_eq!(
                    app.secure_storage_feedback,
                    Some(crate::configuration_startup::UNKNOWN_RESOURCE_SAVE_MESSAGE)
                );
                assert!(app.overlays.configuration_notice.is_some());
            } else if failure == ConfigurationLoadFailure::SaveBusy {
                assert!(store.get(&new).is_ok());
                assert_eq!(Configuration::load_from_path(&path).unwrap(), config);
                assert!(
                    app.configuration_reloader
                        .secret_cleanup_failure()
                        .load(Ordering::Acquire)
                        & SecretCleanupNotice::ProfileRetained.bit()
                        != 0
                );
            } else {
                assert!(store.get(&new).is_err());
                assert_eq!(Configuration::load_from_path(&path).unwrap(), config);
                assert!(app.secure_storage_feedback.unwrap().contains("removed"));
            }

            assert!(!app.configuration_status.was_saved());
            if failure == ConfigurationLoadFailure::SaveBusy {
                drop(app);
                primary.frame_logic(&context);
                assert!(primary
                    .overlays
                    .configuration_notice
                    .as_ref()
                    .unwrap()
                    .0
                    .contains("candidate profile credential"));
            }
        }
    }

    #[test]
    fn stale_async_credential_completion_adopts_persisted_preference_overlay() {
        use crate::automation::preferences::Feature;
        use crate::configuration_startup::{
            ConfigurationReloader, SessionNameConfigurationFixture,
        };
        use festerm_secret_store::{MemorySecretStore, SecretBytes, SecretStore};

        let fixture = SessionNameConfigurationFixture::new();
        let profile = Profile::ssh("saved", "example.test", 22, "user", "xterm", 80, 24).unwrap();
        let configuration = Configuration::new(vec![profile.clone()])
            .unwrap()
            .with_interface_settings(
                InterfaceSettings::DEFAULT
                    .with_mcp_enabled(true)
                    .with_javascript_enabled(true),
            )
            .unwrap();
        configuration.save_to_path(&fixture.path).unwrap();
        let context = egui::Context::default();
        let mut primary = FesTermApp::for_test_with_configuration(configuration);
        primary.configuration_reloader =
            ConfigurationReloader::from_path_for_test(fixture.path.clone());
        primary.initialize_automation_preferences();
        let (configuration, status, reloader, secret_store, documents) =
            primary.shared_application_services();
        let mut secondary = FesTermApp::secondary_window(
            &context,
            configuration,
            status,
            reloader,
            secret_store,
            documents,
        );
        primary.toggle_automation_preference_for_test(Feature::Mcp, &context);
        assert!(secondary
            .state
            .configuration()
            .interface_settings()
            .mcp_enabled());

        let store = Arc::new(MemorySecretStore::new());
        let new = store
            .put(&SecretBytes::copy_from_slice(b"fixture"))
            .unwrap();
        let (sender, receiver) = mpsc::sync_channel(1);
        assert!(sender
            .send(Ok(PendingSecret::new(
                new.duplicate_for_transport(),
                store.clone(),
                secondary.configuration_reloader.secret_cleanup_failure(),
                SecretCleanupNotice::ProfilePending,
                context.clone(),
            )))
            .is_ok());
        secondary.overlays.pending_password_store = Some(PendingPasswordStore {
            expected_profile: profile,
            receiver,
            profile_id: "saved".into(),
            store: store.clone(),
            launch_after_store: None,
            credential_kind: festerm_config::CredentialKind::Password,
            launch_tab: secondary.state.active(),
            launch_epoch: secondary.state.input_ownership_epoch(),
        });
        secondary.process_pending_password_store(&context);
        let saved = Configuration::load_from_path(&fixture.path).unwrap();
        assert_eq!(secondary.state.configuration(), &saved);
        assert!(!saved.interface_settings().mcp_enabled());
        assert!(saved.interface_settings().javascript_enabled());
        assert!(saved.profile("saved").unwrap().credential_reference() == Some(&new));
        assert!(store.get(&new).is_ok());
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn stale_tunnel_import_adopts_persisted_preference_overlay() {
        use crate::automation::preferences::Feature;
        use crate::configuration_startup::ConfigurationReloader;

        let directory = tempfile::Builder::new()
            .prefix("import-preference-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let configuration = Configuration::empty()
            .with_interface_settings(
                InterfaceSettings::DEFAULT
                    .with_mcp_enabled(true)
                    .with_javascript_enabled(true),
            )
            .unwrap();
        configuration.save_to_path(&path).unwrap();
        let context = egui::Context::default();
        let mut primary = FesTermApp::for_test_with_configuration(configuration);
        primary.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        primary.initialize_automation_preferences();
        let (configuration, status, reloader, secret_store, documents) =
            primary.shared_application_services();
        let mut secondary = FesTermApp::secondary_window(
            &context,
            configuration,
            status,
            reloader,
            secret_store,
            documents,
        );
        primary.toggle_automation_preference_for_test(Feature::Mcp, &context);
        assert!(secondary
            .state
            .configuration()
            .interface_settings()
            .mcp_enabled());
        let import = crate::tunnel_profile_import::PublicProfileImport::parse(
            &crate::tunnel_profile_import::fixture_json().to_string(),
        )
        .unwrap();
        secondary.import_public_tunnel_profile(import);
        let saved = Configuration::load_from_path(&path).unwrap();
        assert_eq!(secondary.state.configuration(), &saved);
        assert!(!saved.interface_settings().mcp_enabled());
        assert!(saved.interface_settings().javascript_enabled());
        assert!(saved.profile("server-one").is_some());
    }
    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn persistence_outcome_tunnel_import_retains_and_reports_reconciliation() {
        use crate::configuration_startup::{ConfigurationLoadFailure, ConfigurationReloader};
        let directory = tempfile::Builder::new()
            .prefix("import-outcome-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone())
            .with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown);
        let import = crate::tunnel_profile_import::PublicProfileImport::parse(
            &crate::tunnel_profile_import::fixture_json().to_string(),
        )
        .unwrap();
        app.import_public_tunnel_profile(import);
        assert!(app.state.configuration().profiles().is_empty());
        assert!(app.configuration_status.save_outcome_unknown());
        assert_eq!(
            app.secure_storage_feedback,
            Some(crate::configuration_startup::UNKNOWN_RESOURCE_SAVE_MESSAGE)
        );
        assert!(app.overlays.configuration_notice.is_some());
        let saved = Configuration::load_from_path(&path).unwrap();
        let destination = saved
            .profile("server-one")
            .unwrap()
            .as_dev_tunnel()
            .unwrap()
            .destination_file();
        assert!(std::path::Path::new(destination).is_file());
    }

    #[test]
    fn persistence_outcome_session_name_notice_does_not_suggest_blind_retry() {
        use crate::configuration_startup::ConfigurationLoadFailure;
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let context = egui::Context::default();
        for failure in [
            ConfigurationLoadFailure::OutcomeUnknown,
            ConfigurationLoadFailure::ReconciliationRequired,
        ] {
            app.show_session_name_persistence_notice(&context, false, Some(failure));
            let message = app.session_name_notice_for_test().unwrap();
            assert!(message.contains("reconcile"));
            assert!(!message.contains("Retry"));
            if failure == ConfigurationLoadFailure::OutcomeUnknown {
                assert!(message.contains("whether it was saved is unknown"));
            } else {
                assert!(message.contains("blocked before writing"));
            }
        }
        app.show_session_name_persistence_notice(
            &context,
            false,
            Some(ConfigurationLoadFailure::SaveBusy),
        );
        let message = app.session_name_notice_for_test().unwrap();
        assert!(message.contains("blocked before writing"));
        assert!(!message.contains("Retry"));
    }
    use crate::overlay_state::{CloseConsequence, QuitConfirmationPurpose};
    use egui_kittest::{
        kittest::{NodeT, Queryable},
        Harness, SnapshotOptions,
    };

    #[cfg(all(windows, target_arch = "x86_64"))]
    mod session_aging;

    #[test]
    fn background_document_io_leaves_real_frame_idle_until_completion_wake() {
        let parent = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("document-io-fixtures");
        fs::create_dir_all(&parent).unwrap();
        let directory = tempfile::Builder::new()
            .prefix("app-background-")
            .tempdir_in(parent)
            .unwrap();
        let path = directory.path().join("notes.md");
        fs::write(&path, "original\n").unwrap();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let documents = Rc::clone(app.state.documents());
        let id = documents.borrow_mut().open_local(&path).unwrap();
        let context = egui::Context::default();
        for _ in 0..3 {
            context
                .run_ui(egui::RawInput::default(), |_| {})
                .drop_without_applying_deltas();
        }
        let (entered, waiting) = std::sync::mpsc::sync_channel(1);
        let (release, blocked) = std::sync::mpsc::sync_channel(1);
        let (completed, woken) = std::sync::mpsc::sync_channel(1);
        documents
            .borrow_mut()
            .hold_next_background_io_for_test(&context, entered, blocked, completed);
        fs::write(&path, "external longer content\n").unwrap();
        context
            .run_ui(egui::RawInput::default(), |ui| {
                app.check_open_documents(ui.ctx())
            })
            .drop_without_applying_deltas();
        waiting.recv_timeout(Duration::from_secs(10)).unwrap();
        for _ in 0..4 {
            let output = context.run_ui(egui::RawInput::default(), |ui| {
                app.check_open_documents(ui.ctx())
            });
            assert_eq!(
                output.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
                Duration::MAX,
                "the application document-frame path has no poll/debounce repaint timer"
            );
            output.drop_without_applying_deltas();
        }
        assert_eq!(
            documents.borrow().get(id).unwrap().text().text(),
            "original\n"
        );
        assert!(woken.try_recv().is_err());
        release.send(()).unwrap();
        woken.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(context.has_requested_repaint());
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            app.check_open_documents(ui.ctx())
        });
        assert_eq!(
            documents.borrow().get(id).unwrap().text().text(),
            "external longer content\n"
        );
        assert!(output.viewport_output[&egui::ViewportId::ROOT].repaint_delay < Duration::MAX);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn external_document_activation_waits_for_modal_and_error_acknowledgement() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        assert!(!app.document_activation_blocked());
        app.overlays.about_open = true;
        assert!(app.document_activation_blocked());
        app.overlays.about_open = false;
        app.report_document_activation_error("The pending document queue is full.".to_owned());
        assert!(app.document_activation_blocked());
        app.overlays.open_refusal = None;
        assert!(!app.document_activation_blocked());
        app.window_close_accepted = true;
        assert!(app.document_activation_blocked());
    }

    #[test]
    fn recovery_notices_wait_for_the_visible_modal_and_then_arrive_in_order() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let directory = tempfile::Builder::new()
            .prefix("festerm-app-recovery-")
            .tempdir()
            .unwrap();
        let path = directory.path().join("notes.md");
        fs::write(&path, "before\n").unwrap();
        app.overlays.about_open = true;
        let recovery = app.state.induce_recovery_notice_for_test(&path);
        let recovery_display = recovery.display().to_string();
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-second.stage"),
            festerm_document::SaveError::new("Second recovery", "second detail"),
        );
        let mut harness = editor_harness(app);

        assert!(harness.state().overlays.about_open);
        assert!(harness.state().overlays.open_refusal.is_none());

        harness.state_mut().overlays.about_open = false;
        harness.run();
        assert_eq!(
            harness
                .state()
                .overlays
                .open_refusal
                .as_ref()
                .map(|notice| (notice.title.as_deref(), notice.headline.as_str())),
            Some((
                Some("Saving needs manual recovery"),
                "Saving needs manual recovery"
            ))
        );
        assert_eq!(
            harness
                .state()
                .overlays
                .open_refusal
                .as_ref()
                .map(|notice| notice.path.as_str()),
            Some(recovery_display.as_str())
        );

        assert!(harness
            .state_mut()
            .state
            .acknowledge_recovery_notice(&recovery));
        harness.state_mut().overlays.open_refusal = None;
        harness.run();
        assert_eq!(
            harness
                .state()
                .overlays
                .open_refusal
                .as_ref()
                .map(|notice| notice.headline.as_str()),
            Some("Second recovery")
        );
    }

    fn smoke_artifact_directory(name: &str) -> PathBuf {
        let directory = std::env::current_dir()
            .unwrap()
            .join(format!(".festerm-app-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn viewport_close_count(output: &egui::FullOutput) -> usize {
        output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .filter(|command| matches!(command, egui::ViewportCommand::Close))
            .count()
    }

    fn run_frame(ui: &mut egui::Ui, app: &mut FesTermApp) {
        app.frame_logic(ui.ctx());
        app.ui_content(ui);
    }

    fn keyboard_harness() -> (
        Harness<'static, FesTermApp>,
        crate::session_controller::fake::FakeSshSession,
    ) {
        let (app, _, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_ui_state(
                |ui, app: &mut FesTermApp| {
                    run_frame(ui, app);
                    let copied = ui.ctx().output(|output| {
                        output
                            .commands
                            .iter()
                            .filter_map(|command| match command {
                                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                    });
                    if !copied.is_empty() {
                        ui.ctx().data_mut(|data| {
                            let receipts = data.get_temp_mut_or_default::<Vec<String>>(
                                egui::Id::new("owned-keyboard-copy-receipts"),
                            );
                            receipts.extend(copied);
                        });
                    }
                },
                app,
            );
        harness.run();
        (harness, transport)
    }

    #[test]
    fn terminal_file_link_opens_from_production_view_routing() {
        let directory = tempfile::tempdir().unwrap();
        let path = std::fs::canonicalize(directory.path())
            .unwrap()
            .join("report one.md");
        std::fs::write(&path, "# OSC 8 document\n").unwrap();
        let uri = crate::terminal_paths::file_uri_for_test(&path);
        let (mut harness, _) = keyboard_harness();
        let tab_id = harness.state().state.active();
        let session = harness.state_mut().state.session_tab_mut(tab_id).unwrap();
        session.inspector_transport = crate::tabs::InspectorTransport::Local { persistence: None };
        session
            .terminal
            .ingest(format!("\x1b]8;;{uri}\x07OPEN\x1b]8;;\x07").as_bytes());
        harness.run();
        let point = harness
            .state()
            .state
            .session_tab(tab_id)
            .unwrap()
            .view
            .diagnostics()
            .grid_rect
            .unwrap()
            .min
            + egui::vec2(2.0, 2.0);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::COMMAND,
            });
        }
        harness.run();
        assert_ne!(harness.state().state.active(), tab_id);
        assert!(harness.state().state.active_editor_options().is_some());
        assert!(harness.state().state.session_tab(tab_id).is_some());
    }

    #[test]
    fn dpi_only_change_republishes_pty_pixel_geometry_for_an_eligible_local_session() {
        let mut app = FesTermApp::for_test_with_configuration(
            Configuration::empty()
                .with_interface_settings(InterfaceSettings::DEFAULT.with_inline_graphics(true))
                .unwrap(),
        );
        let tab = app.state.place_test_local_session();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .with_pixels_per_point(1.0)
            .build_ui_state(run_frame, app);
        let settled = |harness: &mut Harness<'static, FesTermApp>| {
            harness.run_steps(4);
            thread::sleep(festerm_ui_egui::TERMINAL_RESIZE_DEBOUNCE);
            harness.run_steps(2);
            let session = harness.state().state.session_tab(tab).unwrap();
            let size = session
                .controller
                .resize_probe()
                .generations()
                .last()
                .unwrap()
                .dimensions;
            let dimensions = session.terminal.dimensions();
            assert_eq!(
                (usize::from(size.columns()), usize::from(size.rows())),
                (dimensions.columns(), dimensions.rows())
            );
            size
        };
        let standard = settled(&mut harness);
        harness.set_pixels_per_point(2.0);
        let retina = settled(&mut harness);
        if !crate::inline_graphics::BUILD.is_available() {
            assert_eq!(standard.pixel_width(), None);
            assert_eq!(retina.pixel_width(), None);
            return;
        }
        let (Some(width), Some(height)) = (standard.pixel_width(), standard.pixel_height()) else {
            panic!("an eligible session publishes pixels: {standard:?}");
        };
        assert_eq!(width % standard.columns(), 0);
        assert_eq!(height % standard.rows(), 0);
        let cell = |size: festerm_session::TerminalSize| {
            (
                size.pixel_width().unwrap() / size.columns(),
                size.pixel_height().unwrap() / size.rows(),
            )
        };
        let (cell_width, cell_height) = cell(standard);
        let (retina_width, retina_height) = cell(retina);
        // Device pixels per cell scale with DPI; rounding may differ by one.
        assert!(
            retina_width.abs_diff(cell_width * 2) <= 1,
            "{standard:?} {retina:?}"
        );
        assert!(
            retina_height.abs_diff(cell_height * 2) <= 1,
            "{standard:?} {retina:?}"
        );
    }

    #[test]
    fn profiles_repaints_reuse_the_composition_root_provider_default() {
        for (provider, label) in [
            (
                PersistenceProviderKind::FestermSessiond,
                "Built-in (fesTerm)",
            ),
            (PersistenceProviderKind::Tmux, "tmux"),
            (PersistenceProviderKind::Screen, "GNU screen"),
        ] {
            let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
            app.local_persistence_provider = provider;
            app.state
                .dispatch(AppCommand::OpenProfiles, &egui::Context::default());
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 1000.0))
                .with_max_steps(16)
                .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
            harness.run();
            harness.run_steps(5);
            harness.get_by_label("New Profile").click();
            harness.run();
            harness.get_by_label("Local").click();
            harness.run();
            harness.get_by_label("Keep this session running").click();
            harness.run();
            harness.run_steps(5);
            assert_eq!(
                harness.get_by_label(label).accesskit_node().toggled(),
                Some(accesskit::Toggled::True),
                "repainting Profiles must use the captured default, not rescan the host PATH",
            );
        }
    }

    #[test]
    fn global_open_profiles_drops_gui_sftp_credentials_before_reusing_the_tab_for_another_profile()
    {
        let configuration = Configuration::new(vec![
            festerm_config::Profile::ssh(
                "profile-a",
                "a.example.test",
                22,
                "alice",
                "xterm-256color",
                80,
                24,
            )
            .unwrap(),
            festerm_config::Profile::ssh(
                "profile-b",
                "b.example.test",
                22,
                "bob",
                "xterm-256color",
                80,
                24,
            )
            .unwrap(),
        ])
        .unwrap();
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.dispatch_for_test(AppCommand::OpenProfiles, &context);
        app.dispatch_for_test(
            AppCommand::OpenConfiguredSftpFileManagerProfile {
                profile_id: "profile-a".to_owned(),
            },
            &context,
        );
        let reused_tab = app.state.active();
        let tab_order = app
            .state
            .tabs()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 760.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);

        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .type_text("profile-a-password");
        harness.run();
        harness.get_by_label("Private key").click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::MultilineTextInput)
            .type_text("profile-a-private-key");
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .focus();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .type_text("profile-a-passphrase");
        harness.run();

        let TabContent::SftpFileManagerAuthenticationRequired(tab) =
            &harness.state().state.active_tab().content
        else {
            panic!("profile A should still be on its GUI SFTP authentication form");
        };
        assert_eq!(tab.target.profile_id.as_deref(), Some("profile-a"));
        assert_eq!(
            tab.authentication.sensitive_draft_for_test(),
            (
                "profile-a-password",
                "profile-a-private-key",
                "profile-a-passphrase",
                true,
            )
        );
        let profile_a_widget_ids = tab.authentication.sensitive_widget_ids_for_test();
        for id in profile_a_widget_ids {
            assert!(
                egui::text_edit::TextEditState::load(&harness.ctx, id).is_some(),
                "typing profile A credentials should populate its private widget state"
            );
        }

        harness
            .state_mut()
            .dispatch_chrome_actions(vec![ChromeAction::OpenProfiles], &context);
        assert_eq!(harness.state().state.active(), reused_tab);
        assert_eq!(
            harness
                .state()
                .state
                .tabs()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>(),
            tab_order
        );
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Profiles
        ));
        for id in profile_a_widget_ids {
            assert!(
                egui::text_edit::TextEditState::load(&harness.ctx, id).is_none(),
                "replacing profile A's authentication content must erase its credential undo state"
            );
        }

        harness.state_mut().dispatch_for_test(
            AppCommand::OpenConfiguredSftpFileManagerProfile {
                profile_id: "profile-b".to_owned(),
            },
            &context,
        );
        harness.run();

        assert_eq!(harness.state().state.active(), reused_tab);
        assert_eq!(
            harness
                .state()
                .state
                .tabs()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>(),
            tab_order
        );
        let TabContent::SftpFileManagerAuthenticationRequired(tab) =
            &harness.state().state.active_tab().content
        else {
            panic!("profile B should open in the reused GUI SFTP authentication tab");
        };
        assert_eq!(tab.target.profile_id.as_deref(), Some("profile-b"));
        assert_ne!(
            tab.authentication.sensitive_widget_ids_for_test(),
            profile_a_widget_ids,
            "a replacement authentication form must not reuse profile A's credential widget identities"
        );
        assert!(
            tab.authentication.is_pristine_for_test(),
            "profile B must receive a fresh password/private-key/passphrase draft and default auth mode"
        );
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        let TabContent::SftpFileManagerAuthenticationRequired(tab) =
            &harness.state().state.active_tab().content
        else {
            panic!("profile B should remain on its GUI SFTP authentication form");
        };
        assert!(
            tab.authentication.is_pristine_for_test(),
            "Undo in profile B must not resurrect profile A's credential history"
        );
    }

    #[test]
    fn the_status_bar_names_the_active_tabs_durable_session_only_when_asked() {
        // Feature request #168: off by default, shown for the active tab
        // when enabled, and absent again on a surface that has no durable
        // session -- without touching the session itself.
        let context = egui::Context::default();
        let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        app.state
            .session_tab_mut(tab)
            .expect("the test tab is a session")
            .inspector_transport = crate::tabs::InspectorTransport::Ssh {
            username: "deploy".to_owned(),
            host: "web-1.example.test".to_owned(),
            port: 22,
            local_bind: crate::local_bind::ResolvedLocalBind::Automatic,
            persistence: Some(crate::tabs::InspectorPersistence {
                provider_label: festerm_config::PersistenceProviderKind::Tmux.label(),
                session_name: "deploy-watch".to_owned(),
            }),
        };
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        assert!(
            harness.query_by_label("tmux · deploy-watch").is_none(),
            "the durable-session item must stay off until it is asked for"
        );

        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ToggleDurableSessionInStatusBar, &context);
        harness.run();
        assert!(
            harness.query_by_label("tmux · deploy-watch").is_some(),
            "an attached session must name itself once the preference is on"
        );

        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenLauncher, &context);
        harness.run();
        assert!(
            harness.query_by_label("tmux · deploy-watch").is_none(),
            "an application surface has no durable session to report"
        );
        assert!(
            transport.sent().is_empty(),
            "reporting identity must not send anything to the session"
        );
    }

    fn keyboard_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            modifiers,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
        }
    }

    fn bound_event(action: festerm_config::KeyboardAction) -> egui::Event {
        let (modifiers, key) =
            crate::keyboard::chord(action.default_chord(cfg!(target_os = "macos"))).unwrap();
        keyboard_event(key, modifiers)
    }

    fn keyboard_clipboard_request(harness: &mut Harness<'static, FesTermApp>) -> u64 {
        let context = harness.ctx.clone();
        harness.state_mut().paste_into_active_session(&context);
        egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap()
    }

    fn keyboard_clipboard_reply(context: &egui::Context, token: u64, text: &str) {
        egui_winit::clipboard_requests::complete(
            context,
            egui::ViewportId::ROOT,
            token,
            Some(text.into()),
        );
    }

    fn keyboard_second_session(
        harness: &mut Harness<'static, FesTermApp>,
    ) -> (TabId, crate::session_controller::fake::FakeSshSession) {
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenLauncher, &context);
        let transport = crate::session_controller::fake::FakeSshSession::new([]);
        let tab = harness
            .state_mut()
            .state
            .replace_active_with_test_ssh_session(
                transport.clone(),
                "controlled",
                "second.example.test",
                22,
            );
        (tab, transport)
    }

    #[test]
    fn keyboard_shift_tab_reaches_transport_in_order_without_release_bytes() {
        for alternate in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            let tab = harness.state().state.active();
            if alternate {
                harness
                    .state_mut()
                    .state
                    .session_tab_mut(tab)
                    .unwrap()
                    .terminal
                    .ingest(b"\x1b[?1049h\x1b[?1h\x1b=");
            }
            harness.run();
            harness
                .input_mut()
                .events
                .push(egui::Event::Text("before".into()));
            for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
                harness.input_mut().events.push(egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: Some(egui::Key::Tab),
                    pressed,
                    repeat,
                    modifiers: egui::Modifiers::SHIFT,
                });
            }
            harness
                .input_mut()
                .events
                .push(keyboard_event(egui::Key::Tab, egui::Modifiers::NONE));
            harness
                .input_mut()
                .events
                .push(egui::Event::Text("after".into()));
            harness.step();
            assert_eq!(transport.sent().concat(), b"before\x1b[Z\x1b[Z\tafter");
            assert_eq!(harness.state().state.active(), tab);
        }
    }

    #[test]
    fn keyboard_shift_tab_preserves_control_tab_session_navigation() {
        let (mut harness, first_transport) = keyboard_harness();
        let first = harness.state().state.active();
        let (second, second_transport) = keyboard_second_session(&mut harness);
        harness.run();
        let press_tab = |harness: &mut Harness<'static, FesTermApp>, modifiers| {
            for pressed in [true, false] {
                harness.input_mut().events.push(egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: Some(egui::Key::Tab),
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
            harness.step();
        };
        press_tab(&mut harness, egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
        assert_eq!(harness.state().state.active(), first);
        assert!(first_transport.sent().is_empty());
        assert!(second_transport.sent().is_empty());
        press_tab(&mut harness, egui::Modifiers::SHIFT);
        assert_eq!(first_transport.sent().concat(), b"\x1b[Z");
        press_tab(&mut harness, egui::Modifiers::CTRL);
        assert_eq!(harness.state().state.active(), second);
        press_tab(&mut harness, egui::Modifiers::SHIFT);
        assert_eq!(first_transport.sent().concat(), b"\x1b[Z");
        assert_eq!(second_transport.sent().concat(), b"\x1b[Z");
    }

    #[test]
    fn keyboard_page_keys_reach_transport_and_preserve_clipboard_ordering() {
        for alternate in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            if alternate {
                let tab = harness.state().state.active();
                harness
                    .state_mut()
                    .state
                    .session_tab_mut(tab)
                    .unwrap()
                    .terminal
                    .ingest(b"\x1b[?1049h");
                harness.run();
            }
            for key in [egui::Key::PageUp, egui::Key::PageDown] {
                harness
                    .input_mut()
                    .events
                    .push(keyboard_event(key, egui::Modifiers::NONE));
            }
            harness.step();
            assert_eq!(transport.sent().concat(), b"\x1b[5~\x1b[6~");

            let context = harness.ctx.clone();
            let token = keyboard_clipboard_request(&mut harness);
            for key in [egui::Key::PageUp, egui::Key::PageDown] {
                harness
                    .input_mut()
                    .events
                    .push(keyboard_event(key, egui::Modifiers::NONE));
            }
            harness.step();
            assert_eq!(transport.sent().concat(), b"\x1b[5~\x1b[6~");
            keyboard_clipboard_reply(&context, token, "controlled-marker");
            harness.run();
            assert_eq!(
                transport.sent().concat(),
                b"\x1b[5~\x1b[6~controlled-marker\x1b[5~\x1b[6~"
            );
        }
    }

    #[test]
    fn keyboard_ready_clipboard_precedes_current_frame_enter_and_text() {
        for (event, suffix) in [
            (
                keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
                "\r",
            ),
            (egui::Event::Text("following".into()), "following"),
        ] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let token = keyboard_clipboard_request(&mut harness);
            keyboard_clipboard_reply(&context, token, "controlled-marker");
            harness.input_mut().events.push(event);
            harness.step();
            assert_eq!(
                transport.sent().concat(),
                format!("controlled-marker{suffix}").as_bytes()
            );
        }
    }

    #[test]
    fn keyboard_unresolved_paste_orders_same_batch_and_later_session_input() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let tab = harness.state().state.active();
        let mut bindings = festerm_config::KeyboardBindings::default();
        bindings.set(
            festerm_config::KeyboardAction::Paste,
            Some("Ctrl+Shift+F8".into()),
        );
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness.state_mut().state.dispatch(
            AppCommand::SetInputRecording { tab, enabled: true },
            &context,
        );
        harness.input_mut().events.extend([
            keyboard_event(
                egui::Key::F8,
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            ),
            egui::Event::Text("controlled-following-token".into()),
            keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
        ]);
        harness.step();
        assert!(transport.sent().is_empty());
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("later".into()));
        harness.step();
        assert!(transport.sent().is_empty());
        let report = harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .input_recorder
            .lock()
            .unwrap()
            .report();
        assert!(report.contains("queued-clipboard"));
        assert!(!report.contains("controlled-following-token"));
        let token =
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap();
        keyboard_clipboard_reply(&context, token, "controlled-marker");
        harness.step();
        assert_eq!(
            transport.sent().concat(),
            b"controlled-markercontrolled-following-token\rlater"
        );
    }

    #[test]
    fn keyboard_cancelled_or_failed_clipboard_never_releases_following_input() {
        for cause in ["read-failed", "generation", "switch", "recovery"] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let tab = harness.state().state.active();
            let token = keyboard_clipboard_request(&mut harness);
            harness.input_mut().events.extend([
                egui::Event::Text("held-secret".into()),
                keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
            ]);
            harness.step();
            assert!(transport.sent().is_empty());
            let mut other = None;
            match cause {
                "read-failed" => {
                    egui_winit::clipboard_requests::complete(
                        &context,
                        egui::ViewportId::ROOT,
                        token,
                        None,
                    );
                    harness
                        .input_mut()
                        .events
                        .push(keyboard_event(egui::Key::Enter, egui::Modifiers::NONE));
                }
                "generation" => {
                    harness
                        .state_mut()
                        .state
                        .session_tab_mut(tab)
                        .unwrap()
                        .controller
                        .advance_lifecycle_generation();
                    keyboard_clipboard_reply(&context, token, "stale");
                    harness
                        .input_mut()
                        .events
                        .push(egui::Event::Text("old-generation".into()));
                }
                "switch" => {
                    other = Some(keyboard_second_session(&mut harness).1);
                    keyboard_clipboard_reply(&context, token, "stale");
                }
                _ => harness.input_mut().events.push(keyboard_event(
                    egui::Key::F12,
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                )),
            }
            harness.step();
            assert!(transport.sent().is_empty(), "{cause}");
            assert!(other.is_none_or(|transport| transport.sent().is_empty()));
            assert!(
                harness
                    .state()
                    .overlays
                    .transient_notice
                    .as_ref()
                    .is_some_and(|(message, _)| message.contains("not sent")
                        && !message.contains("held-secret")),
                "{cause}"
            );
            assert!(harness.state().clipboard_paste.is_none());
        }
    }

    #[test]
    fn keyboard_same_batch_recovery_cancels_unencoded_following_input() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let mut bindings = festerm_config::KeyboardBindings::default();
        bindings.set(
            festerm_config::KeyboardAction::Paste,
            Some("Ctrl+Shift+F8".into()),
        );
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness.input_mut().events.extend([
            keyboard_event(
                egui::Key::F8,
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            ),
            egui::Event::Text("not-for-settings".into()),
            keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
            keyboard_event(
                egui::Key::F12,
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            ),
        ]);
        harness.step();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
        assert!(transport.sent().is_empty());
        assert!(harness.state().overlays.transient_notice.is_some());
        assert!(harness.state().clipboard_paste.is_none());
    }

    #[test]
    fn keyboard_confirmation_opening_frame_holds_unseen_prompt_input() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
        harness.input_mut().events.extend([
            egui::Event::Text("following".into()),
            keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
        ]);
        harness.step();
        assert!(transport.sent().is_empty());
        assert!(harness.state().overlays.pending_paste.is_some());
        harness.run();
        harness.get_by_label("Paste").click();
        harness.run();
        assert_eq!(
            transport.sent().concat(),
            b"controlled-one\rcontrolled-twofollowing\r"
        );
    }

    #[test]
    fn keyboard_inactive_markdown_chord_cannot_cancel_paste_confirmation() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let mut bindings = festerm_config::KeyboardBindings::default();
        // Exercise the non-macOS default collision on every host.
        bindings.set(
            festerm_config::KeyboardAction::MarkdownFind,
            Some("Ctrl+F".into()),
        );
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
        harness.input_mut().events.extend([
            keyboard_event(egui::Key::F, egui::Modifiers::CTRL),
            keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
        ]);
        harness.step();
        assert!(transport.sent().is_empty());
        assert!(harness.state().overlays.pending_paste.is_some());
        harness.run();
        harness.get_by_label("Paste").click();
        harness.run();
        assert_eq!(
            transport.sent().concat(),
            b"controlled-one\rcontrolled-two\x06\r"
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn keyboard_inactive_document_default_waits_behind_unresolved_paste() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let token = keyboard_clipboard_request(&mut harness);
        harness.input_mut().events.push(bound_event(
            festerm_config::KeyboardAction::OpenMarkdownFile,
        ));
        harness.step();
        assert!(transport.sent().is_empty());
        assert_eq!(harness.state().clipboard_paste.unwrap().token, token);
        assert!(harness.state().overlays.markdown_file_picker.is_none());
        keyboard_clipboard_reply(&context, token, "controlled-marker");
        harness.step();
        assert_eq!(transport.sent().concat(), b"controlled-marker\x0f");
    }

    #[test]
    fn keyboard_unbound_global_and_missing_tab_cannot_cancel_paste_confirmation() {
        for action in [
            festerm_config::KeyboardAction::SettingsHotkey,
            festerm_config::KeyboardAction::Quick9,
        ] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let mut bindings = festerm_config::KeyboardBindings::default();
            let event = if action == festerm_config::KeyboardAction::SettingsHotkey {
                bindings.set(action, Some(String::new()));
                bound_event(action)
            } else {
                bindings.set(action, Some("Ctrl+G".into()));
                keyboard_event(egui::Key::G, egui::Modifiers::CTRL)
            };
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
            let token = keyboard_clipboard_request(&mut harness);
            keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
            harness.input_mut().events.extend([
                event,
                keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
            ]);
            harness.step();
            assert!(transport.sent().is_empty(), "{action:?}");
            assert!(
                harness.state().overlays.pending_paste.is_some(),
                "{action:?}"
            );
            harness.run();
            harness.get_by_label("Paste").click();
            harness.run();
            let suffix: &[u8] = if action == festerm_config::KeyboardAction::Quick9 {
                b"\x07\r"
            } else if cfg!(target_os = "macos") {
                b"\r"
            } else {
                b"\x13\r"
            };
            assert_eq!(
                transport.sent().concat(),
                [b"controlled-one\rcontrolled-two".as_slice(), suffix].concat()
            );
        }
    }

    #[test]
    fn keyboard_applicable_globals_and_recovery_cancel_clipboard_barriers() {
        for ready in [false, true] {
            for action in ["settings", "switch", "palette", "recovery"] {
                let (mut harness, first) = keyboard_harness();
                let context = harness.ctx.clone();
                let first_tab = harness.state().state.active();
                let (second_tab, second) = keyboard_second_session(&mut harness);
                harness
                    .state_mut()
                    .state
                    .dispatch(AppCommand::ActivateTab(first_tab), &context);
                let token = keyboard_clipboard_request(&mut harness);
                if ready {
                    keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
                }
                let event = match action {
                    "settings" => bound_event(festerm_config::KeyboardAction::SettingsHotkey),
                    "switch" => bound_event(festerm_config::KeyboardAction::Quick2),
                    "palette" => bound_event(festerm_config::KeyboardAction::CommandPalette),
                    _ => keyboard_event(
                        egui::Key::F12,
                        egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                    ),
                };
                harness
                    .input_mut()
                    .events
                    .extend([egui::Event::Text("discard-with-old-read".into()), event]);
                harness.step();
                assert!(
                    harness.state().clipboard_paste.is_none(),
                    "{ready} {action}"
                );
                assert!(
                    harness.state().overlays.pending_paste.is_none(),
                    "{ready} {action}"
                );
                assert!(
                    first.sent().is_empty() && second.sent().is_empty(),
                    "{ready} {action}"
                );
                match action {
                    "settings" | "recovery" => assert!(matches!(
                        harness.state().state.active_tab().content,
                        TabContent::Settings
                    )),
                    "switch" => assert_eq!(harness.state().state.active(), second_tab),
                    _ => assert!(harness.state().palette.is_open()),
                }
                keyboard_clipboard_reply(&context, token, "stale-response");
                harness.step();
                assert!(
                    first.sent().is_empty() && second.sent().is_empty(),
                    "{ready} {action}"
                );
            }
        }
    }

    #[test]
    fn keyboard_app_repeats_and_releases_do_not_cancel_or_enter_confirmation_buffer() {
        for release in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            // egui derives repeat from its held-key state, not the supplied flag.
            harness
                .input_mut()
                .events
                .push(keyboard_event(egui::Key::J, egui::Modifiers::NONE));
            harness.step();
            assert!(transport.sent().is_empty());
            let mut bindings = festerm_config::KeyboardBindings::default();
            bindings.set(
                festerm_config::KeyboardAction::SettingsHotkey,
                Some("Ctrl+Shift+J".into()),
            );
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
            let token = keyboard_clipboard_request(&mut harness);
            keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
            let mut event =
                keyboard_event(egui::Key::J, egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
            if let egui::Event::Key {
                pressed, repeat, ..
            } = &mut event
            {
                *pressed = !release;
                *repeat = !release;
            }
            harness.input_mut().events.extend([
                event,
                keyboard_event(egui::Key::Enter, egui::Modifiers::NONE),
            ]);
            harness.step();
            assert!(transport.sent().is_empty());
            assert!(harness.state().overlays.pending_paste.is_some());
            harness.run();
            harness.get_by_label("Paste").click();
            harness.run();
            assert_eq!(
                transport.sent().concat(),
                b"controlled-one\rcontrolled-two\r"
            );
        }
    }

    #[test]
    fn keyboard_opening_confirmation_bypass_does_not_bypass_another_modal() {
        let (mut harness, _) = keyboard_harness();
        let context = harness.ctx.clone();
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
        harness.step();
        let app = harness.state_mut();
        app.overlays.pending_paste.as_mut().unwrap().opened_frame = context.cumulative_frame_nr();
        assert!(!app.shortcut_context(&context, true).blocked);
        app.overlays.about_open = true;
        assert!(app.shortcut_context(&context, true).blocked);
        app.overlays.about_open = false;
        assert!(app.shortcut_context(&context, false).blocked);
    }

    #[test]
    fn keyboard_buffered_enter_waits_for_deliberate_paste_confirmation() {
        for confirm in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let token = keyboard_clipboard_request(&mut harness);
            harness
                .input_mut()
                .events
                .push(keyboard_event(egui::Key::Enter, egui::Modifiers::NONE));
            harness.step();
            keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
            harness.run();
            assert!(transport.sent().is_empty());
            assert!(
                harness.state().overlays.pending_paste.is_some(),
                "buffered Enter cannot dismiss or submit the dialog"
            );
            harness
                .get_by_label(if confirm { "Paste" } else { "Cancel" })
                .click();
            // The click driver spans several frames; cancellation reports the
            // discarded input in the existing transient notification.
            for _ in 0..4 {
                harness.step();
            }
            if confirm {
                assert_eq!(
                    transport.sent().concat(),
                    b"controlled-one\rcontrolled-two\r"
                );
            } else {
                assert!(transport.sent().is_empty());
                assert!(harness.state().overlays.transient_notice.is_some());
            }
            assert!(harness.state().overlays.pending_paste.is_none());
        }
    }

    #[test]
    fn keyboard_delayed_paste_cancels_on_tab_generation_and_owner_changes() {
        for change in ["tab", "generation", "inspector", "round-trip", "window"] {
            let (mut harness, first_transport) = keyboard_harness();
            let first = harness.state().state.active();
            let context = harness.ctx.clone();
            let (second, second_transport) = keyboard_second_session(&mut harness);
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::ActivateTab(first), &context);
            harness.run();
            let token = keyboard_clipboard_request(&mut harness);
            match change {
                "tab" => harness
                    .state_mut()
                    .state
                    .dispatch(AppCommand::ActivateTab(second), &context),
                "generation" => harness
                    .state_mut()
                    .state
                    .session_tab_mut(first)
                    .unwrap()
                    .controller
                    .advance_lifecycle_generation(),
                "round-trip" => {
                    harness
                        .state_mut()
                        .state
                        .dispatch(AppCommand::ActivateTab(second), &context);
                    harness
                        .state_mut()
                        .state
                        .dispatch(AppCommand::ActivateTab(first), &context);
                }
                "window" => harness.event(egui::Event::WindowFocused(false)),
                _ => harness
                    .state_mut()
                    .state
                    .dispatch(AppCommand::ToggleSessionInspector, &context),
            }
            keyboard_clipboard_reply(&context, token, "controlled-stale-marker");
            harness.run();
            assert!(harness.state().clipboard_paste.is_none());
            assert!(
                first_transport.sent().is_empty() && second_transport.sent().is_empty(),
                "{change}"
            );
            assert!(harness.state().overlays.pending_paste.is_none());
        }
    }

    #[test]
    fn keyboard_late_or_duplicate_clipboard_callbacks_cannot_fulfil_new_requests() {
        let (mut harness, first_transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let first = keyboard_clipboard_request(&mut harness);
        let replacement = keyboard_clipboard_request(&mut harness);
        assert_ne!(first, replacement);
        keyboard_clipboard_reply(&context, first, "discard-old");
        harness.run();
        assert!(first_transport.sent().is_empty());
        keyboard_clipboard_reply(&context, replacement, "accepted-first");
        harness.run();
        keyboard_clipboard_reply(&context, replacement, "discard-duplicate");
        harness.run();
        assert_eq!(first_transport.sent().concat(), b"accepted-first");
        let cancelled = keyboard_clipboard_request(&mut harness);
        let (_, second_transport) = keyboard_second_session(&mut harness);
        harness.run();
        let second = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, cancelled, "discard-old-session");
        harness.run();
        assert!(second_transport.sent().is_empty());
        assert_eq!(harness.state().clipboard_paste.unwrap().token, second);
        keyboard_clipboard_reply(&context, second, "accepted-second");
        harness.run();
        assert_eq!(second_transport.sent().concat(), b"accepted-second");
    }

    #[test]
    fn keyboard_paired_paste_uses_original_payload_before_same_batch_switch() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, first_transport) = keyboard_harness();
        let first = harness.state().state.active();
        let context = harness.ctx.clone();
        let (second, second_transport) = keyboard_second_session(&mut harness);
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ActivateTab(first), &context);
        harness.run();
        harness.input_mut().events.extend([
            bound_event(A::Paste),
            egui::Event::Paste("controlled-original-clipboard".into()),
            bound_event(A::Quick2),
        ]);
        harness.step();
        assert_eq!(harness.state().state.active(), second);
        assert_eq!(
            first_transport.sent().concat(),
            b"controlled-original-clipboard"
        );
        assert!(second_transport.sent().is_empty());
        assert!(
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT)
                .is_none()
        );
        harness.event(egui::Event::Paste("unauthorized-widget-callback".into()));
        harness.run();
        assert!(second_transport.sent().is_empty());
    }

    #[test]
    fn keyboard_async_shortcut_then_same_batch_switch_cancels_before_native_read() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, first_transport) = keyboard_harness();
        let first = harness.state().state.active();
        let context = harness.ctx.clone();
        let (second, second_transport) = keyboard_second_session(&mut harness);
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ActivateTab(first), &context);
        let mut bindings = festerm_config::KeyboardBindings::default();
        bindings.set(A::Paste, Some("Ctrl+Shift+F8".into()));
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness.run();
        harness.input_mut().events.extend([
            keyboard_event(
                egui::Key::F8,
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            ),
            bound_event(A::Quick2),
        ]);
        harness.step();
        assert_eq!(harness.state().state.active(), second);
        assert!(harness.state().clipboard_paste.is_none());
        assert!(
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT)
                .is_none()
        );
        assert!(first_transport.sent().is_empty() && second_transport.sent().is_empty());
    }

    #[test]
    fn keyboard_multiline_paste_preserves_source_order_in_both_terminal_modes() {
        for bracketed in [false, true] {
            for text in [
                "first\nsecond\nthird\n",
                "first\r\nsecond\r\nthird\r\n",
                "first\rsecond\nthird\r\n",
            ] {
                let (mut harness, transport) = keyboard_harness();
                let context = harness.ctx.clone();
                if bracketed {
                    let tab = harness.state().state.active();
                    harness
                        .state_mut()
                        .state
                        .session_tab_mut(tab)
                        .unwrap()
                        .terminal
                        .ingest(b"\x1b[?2004h");
                }
                let token = keyboard_clipboard_request(&mut harness);
                keyboard_clipboard_reply(&context, token, text);
                harness.run();
                if bracketed {
                    assert!(harness.state().overlays.pending_paste.is_none());
                } else {
                    assert!(transport.sent().is_empty());
                    assert_eq!(
                        harness
                            .state()
                            .overlays
                            .pending_paste
                            .as_ref()
                            .unwrap()
                            .text,
                        "first\nsecond\nthird\n"
                    );
                    harness.get_by_label("Paste").click();
                    harness.run();
                }
                let expected = if bracketed {
                    b"\x1b[200~first\nsecond\nthird\n\x1b[201~".as_slice()
                } else {
                    b"first\rsecond\rthird\r"
                };
                assert_eq!(transport.sent(), vec![expected.to_vec()]);
            }
        }
    }

    #[test]
    fn windows_clipboard_newlines_preserve_multiline_source_order() {
        for (text, expected) in [
            ("", ""),
            ("single line", "single line"),
            ("first\nsecond\nthird", "first\r\nsecond\r\nthird"),
            ("first\r\nsecond\r\nthird", "first\r\nsecond\r\nthird"),
            ("first\rsecond\nthird\r\n", "first\r\nsecond\r\nthird\r\n"),
            ("first\n\nthird", "first\r\n\r\nthird"),
        ] {
            let normalized =
                egui_winit::clipboard::normalize_windows_clipboard_text(text.to_owned());
            assert_eq!(normalized, expected);
            assert_eq!(
                normalized.lines().collect::<Vec<_>>(),
                expected.lines().collect::<Vec<_>>()
            );
            let without_crlf = normalized.replace("\r\n", "");
            assert!(!without_crlf.contains('\r') && !without_crlf.contains('\n'));
            assert_eq!(
                egui_winit::clipboard::normalize_windows_clipboard_text(normalized.clone()),
                normalized
            );
        }
    }

    #[test]
    fn keyboard_identified_paste_preserves_confirmation_and_generation_safety() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "controlled-one\ncontrolled-two");
        harness.run();
        assert!(transport.sent().is_empty());
        assert!(harness.state().overlays.pending_paste.is_some());
        harness.get_by_label("Paste").click();
        harness.run();
        assert_eq!(transport.sent().concat(), b"controlled-one\rcontrolled-two");
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "discard-one\ndiscard-two");
        harness.run();
        let tab = harness.state().state.active();
        harness
            .state_mut()
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .advance_lifecycle_generation();
        harness.run();
        assert!(harness.state().overlays.pending_paste.is_none());
        assert_eq!(transport.sent().concat(), b"controlled-one\rcontrolled-two");
        let token = keyboard_clipboard_request(&mut harness);
        keyboard_clipboard_reply(&context, token, "discard-round\ntrip");
        harness.run();
        keyboard_second_session(&mut harness);
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ActivateTab(tab), &context);
        harness.run();
        assert!(
            harness.state().overlays.pending_paste.is_none(),
            "returning to the origin does not revive a confirmation"
        );
        assert_eq!(transport.sent().concat(), b"controlled-one\rcontrolled-two");
    }

    #[test]
    fn keyboard_native_menu_and_local_gestures_request_identified_clipboard_reads() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .dispatch_native_menu_command(festerm_macos_window::NativeMenuCommand::Paste, &context);
        let token =
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap();
        keyboard_clipboard_reply(&context, token, "native-menu");
        harness.run();
        let grid = harness.get_by_label("Terminal viewport").rect();
        harness.event(egui::Event::PointerMoved(grid.center()));
        harness.event(egui::Event::PointerButton {
            pos: grid.center(),
            button: egui::PointerButton::Middle,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.event(egui::Event::PointerButton {
            pos: grid.center(),
            button: egui::PointerButton::Middle,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        let token =
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap();
        keyboard_clipboard_reply(&context, token, "middle-click");
        harness.run();
        harness.get_by_label("Terminal viewport").click_secondary();
        harness.run();
        harness.get_by_label("Paste").click();
        harness.run();
        let token =
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap();
        keyboard_clipboard_reply(&context, token, "context-menu");
        harness.run();
        assert_eq!(
            transport.sent().concat(),
            b"native-menumiddle-clickcontext-menu"
        );
    }

    #[test]
    fn keyboard_rename_owns_raw_and_semantic_clipboard_without_terminal_delivery() {
        let (mut harness, transport) = keyboard_harness();
        let chip = format!("{} chip", harness.state().chip_view_models().0[0].primary);
        harness.get_by_label(&chip).click_secondary();
        harness.run();
        harness.get_by_label("Rename session").click();
        harness.run();
        assert!(harness.state().rename_restore_tab.is_some());
        for native in [true, false] {
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.run();
            if native {
                harness
                    .input_mut()
                    .events
                    .push(keyboard_event(egui::Key::V, egui::Modifiers::COMMAND));
            }
            harness
                .input_mut()
                .events
                .push(egui::Event::Paste("controlled-rename".into()));
            harness.step();
            assert_eq!(
                harness
                    .get_by_role(accesskit::Role::TextInput)
                    .value()
                    .as_deref(),
                Some("controlled-rename")
            );
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.run();
            for (key, semantic) in [
                (egui::Key::C, egui::Event::Copy),
                (egui::Key::X, egui::Event::Cut),
            ] {
                if native {
                    harness
                        .input_mut()
                        .events
                        .push(keyboard_event(key, egui::Modifiers::COMMAND));
                }
                harness.input_mut().events.push(semantic);
                harness.step();
                assert!(harness
                    .output()
                    .platform_output
                    .commands
                    .iter()
                    .any(|command| matches!(command,
                    egui::OutputCommand::CopyText(text) if text == "controlled-rename")));
            }
            assert_eq!(
                harness
                    .get_by_role(accesskit::Role::TextInput)
                    .value()
                    .as_deref(),
                Some("")
            );
            assert!(transport.sent().is_empty());
        }
        harness
            .input_mut()
            .events
            .push(bound_event(festerm_config::KeyboardAction::SettingsHotkey));
        harness.step();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn keyboard_same_batch_switch_recomputes_terminal_scope_and_recording_target() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, first_transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let first = harness.state().state.active();
        let mut bindings = festerm_config::KeyboardBindings::default();
        bindings.set(A::ClearTerminal, Some("Ctrl+Shift+K".into()));
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &context);
        harness.run();
        harness.input_mut().events.extend([
            bound_event(A::Quick1),
            keyboard_event(egui::Key::K, egui::Modifiers::CTRL | egui::Modifiers::SHIFT),
        ]);
        harness.step();
        assert_eq!(harness.state().state.active(), first);
        assert!(harness.state().overlays.transient_notice.is_some());
        assert!(first_transport.sent().is_empty());
        harness.state_mut().overlays.transient_notice = None;
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenLauncher, &context);
        let second_transport = crate::session_controller::fake::FakeSshSession::new([]);
        let second = harness
            .state_mut()
            .state
            .replace_active_with_test_ssh_session(
                second_transport.clone(),
                "controlled",
                "second.example.test",
                22,
            );
        for tab in [first, second] {
            harness.state_mut().state.dispatch(
                AppCommand::SetInputRecording { tab, enabled: true },
                &context,
            );
        }
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ActivateTab(first), &context);
        harness.run();
        let second_index = harness
            .state()
            .state
            .tabs()
            .iter()
            .position(|tab| tab.id == second)
            .unwrap();
        harness.input_mut().events.extend([
            bound_event(crate::keyboard::QUICK_ACTIONS[second_index]),
            bound_event(A::Copy),
        ]);
        harness.step();
        assert_eq!(harness.state().state.active(), second);
        let report = |tab| {
            harness
                .state()
                .state
                .session_tab(tab)
                .unwrap()
                .controller
                .input_recorder
                .lock()
                .unwrap()
                .report()
        };
        assert!(!report(first).contains("class=Copy terminal selection"));
        assert!(report(second).contains("class=Copy terminal selection"));
        assert!(report(second).contains(&format!("target={} generation=1", second.chip_id())));
        assert!(first_transport.sent().is_empty() && second_transport.sent().is_empty());
    }

    #[test]
    fn keyboard_input_before_a_same_batch_switch_stays_with_original_session() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, transport) = keyboard_harness();
        harness.input_mut().events.extend([
            egui::Event::Text("controlled-before-switch".into()),
            bound_event(A::SettingsHotkey),
        ]);
        harness.run();
        assert_eq!(transport.sent().concat(), b"controlled-before-switch");
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
    }

    #[test]
    fn keyboard_ime_cancellation_by_tab_click_releases_shortcuts_and_recovery() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, transport) = keyboard_harness();
        let chip = format!("{} chip", harness.state().chip_view_models().0[0].primary);
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &context);
        harness.run();
        // The drill-in row sits below this short window's fold.
        harness
            .get_by_role_and_label(accesskit::Role::Button, "Keyboard shortcuts")
            .click_accesskit();
        harness.run();
        harness.get_by_label("Search actions…").click();
        harness.run();
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "controlled-preedit".into(),
            active_range_chars: None,
        }));
        harness.run();
        harness
            .input_mut()
            .events
            .push(bound_event(A::CommandPalette));
        harness.step();
        assert!(
            !harness.state().palette.is_open(),
            "live composition owns shortcuts"
        );
        harness.get_by_label(&chip).click();
        harness.run();
        harness
            .input_mut()
            .events
            .push(bound_event(A::SettingsHotkey));
        harness.step();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
        harness.get_by_label(&chip).click();
        harness.run();
        harness.key_press_modifiers(
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            egui::Key::F12,
        );
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn keyboard_capture_unbind_and_repeat_use_actual_application_dispatch() {
        use festerm_config::KeyboardAction as A;
        let (mut harness, transport) = keyboard_harness();
        let mut bindings = festerm_config::KeyboardBindings::default();
        bindings.set(A::ClearTerminal, Some("Ctrl+Shift+K".into()));
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings.clone()), &context);
        harness.key_down_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::K);
        harness.step();
        assert!(
            transport.sent().is_empty(),
            "captured command must not also encode ^K"
        );
        assert!(harness
            .state()
            .overlays
            .transient_notice
            .as_ref()
            .unwrap()
            .0
            .contains("cleared"));
        harness.state_mut().overlays.transient_notice = None;
        harness.event(egui::Event::Key {
            key: egui::Key::K,
            physical_key: None,
            pressed: true,
            repeat: true,
            modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        });
        harness.step();
        assert!(
            transport.sent().is_empty(),
            "suppressed repeats remain consumed"
        );
        assert!(harness.state().overlays.transient_notice.is_none());
        harness.key_up(egui::Key::K);
        harness.step();
        bindings.set(A::ClearTerminal, Some(String::new()));
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::K);
        harness.run();
        assert_eq!(transport.sent().concat(), b"\x0b");
    }

    #[test]
    fn keyboard_native_menu_counterpart_is_not_dispatched_twice() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let context = egui::Context::default();
        let (modifiers, key) = crate::keyboard::chord(
            festerm_config::KeyboardAction::CommandPalette.default_chord(cfg!(target_os = "macos")),
        )
        .unwrap();
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    modifiers,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            },
            |ui| {
                app.dispatch_native_menu_command(
                    festerm_macos_window::NativeMenuCommand::ToggleCommandPalette,
                    ui.ctx(),
                );
                app.handle_shortcuts(ui.ctx());
            },
        );
        output.textures_delta.clear();
        assert!(
            app.palette.is_open(),
            "native command plus key counterpart must toggle only once"
        );
        app.palette.close();
        app.overlays.about_open = true;
        app.dispatch_native_menu_command(
            festerm_macos_window::NativeMenuCommand::ToggleCommandPalette,
            &context,
        );
        assert!(
            !app.palette.is_open(),
            "blocked menu intent must not be replayed later"
        );
    }

    #[test]
    fn keyboard_native_clipboard_provenance_does_not_leak_paste_or_swallow_control_keys() {
        let (mut harness, transport) = keyboard_harness();
        for (key, semantic) in [
            (egui::Key::C, egui::Event::Copy),
            (egui::Key::X, egui::Event::Cut),
            (
                egui::Key::V,
                egui::Event::Paste("controlled-not-for-terminal".into()),
            ),
        ] {
            harness.input_mut().events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            });
            if !cfg!(target_os = "macos") {
                harness.input_mut().events.push(semantic);
            }
            harness.input_mut().events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            });
        }
        harness.run();
        assert_eq!(transport.sent().concat(), b"\x03\x18\x16");
        harness.event(egui::Event::Copy);
        harness.run();
        assert_eq!(
            transport.sent().concat(),
            b"\x03\x18\x16",
            "explicit Copy is never an interrupt"
        );
        harness.event(egui::Event::Ime(egui::ImeEvent::Commit("é".into())));
        harness.run();
        assert_eq!(transport.sent().concat(), b"\x03\x18\x16\xc3\xa9");
    }

    #[test]
    fn keyboard_recovery_and_widget_focus_block_terminal_delivery() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        harness.state_mut().open_terminal_search(&context);
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::C);
        harness.event(egui::Event::Text("controlled-query".into()));
        harness.run();
        assert!(transport.sent().is_empty());
        harness.key_press_modifiers(
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            egui::Key::F12,
        );
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn keyboard_inspector_recording_controls_do_not_send_widget_input_to_terminal() {
        let (app, _, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 1000.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ToggleSessionInspector, &context);
        harness.run();
        harness.get_by_label("Diagnostics").click();
        harness.run();
        harness.get_by_label("Record input routing").click();
        harness.run();
        let tab = harness.state().state.active();
        assert!(harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .input_recorder
            .lock()
            .unwrap()
            .recording());
        harness.get_by_label("Stop input recording").click();
        harness.run();
        assert!(!harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .input_recorder
            .lock()
            .unwrap()
            .recording());
        harness.get_by_label("Record input routing").click();
        harness.run();
        harness.event(egui::Event::Text("fake-inspector-token".into()));
        harness.event(egui::Event::Paste("fake-inspector-paste".into()));
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(
            transport.sent().is_empty(),
            "foreground widget input must not reach the terminal"
        );
        harness.get_by_label("Clear input recording").click();
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness.state().state.inspector_open());
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn keyboard_copy_of_fake_auth_url_never_submits_or_cancels_waiting_prompt() {
        let (mut harness, transport) = keyboard_harness();
        let tab = harness.state().state.active();
        let context = harness.ctx.clone();
        harness.state_mut().state.dispatch(
            AppCommand::SetInputRecording { tab, enabled: true },
            &context,
        );
        harness
            .state_mut()
            .state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest(b"\x1b[2J\x1b[Hhttps://auth.example.invalid/fake\r\nWaiting for fake token: ");
        harness.step();
        let grid = harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .view
            .diagnostics()
            .grid_rect
            .unwrap();
        let start = grid.left_top() + egui::vec2(2.0, 2.0);
        let end = start + egui::vec2(295.0, 0.0);
        harness.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.event(egui::Event::PointerMoved(end));
        harness.event(egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        assert!(harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .view
            .selection()
            .range()
            .is_some());
        let (modifiers, key) = crate::keyboard::chord(
            festerm_config::KeyboardAction::Copy.default_chord(cfg!(target_os = "macos")),
        )
        .unwrap();
        harness.input_mut().events.push(egui::Event::Key {
            key,
            modifiers,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
        });
        harness.input_mut().events.push(egui::Event::Copy);
        harness.input_mut().events.push(egui::Event::Copy); // Native/toolkit duplicate after selection clearing.
        harness.step();
        assert!(harness.output().platform_output.commands.iter().any(|command| matches!(
            command, egui::OutputCommand::CopyText(text) if text.starts_with("https://auth.example.invalid"))),
            "controlled fixture copy output: {:?}", harness.output().platform_output.commands);
        assert!(
            transport.sent().is_empty(),
            "copy must not emit token input, Enter, EOF, or interrupt"
        );
        harness.key_up(key);
        harness.step();
        harness.event(egui::Event::Copy);
        harness.step();
        assert!(
            transport.sent().is_empty(),
            "an empty-selection menu Copy is also inert"
        );
        harness.event(egui::Event::Text("fake-token-154".into()));
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(
            transport.sent().concat(),
            b"fake-token-154\r",
            "the prompt remains able to accept its token"
        );
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::C);
        harness.step();
        assert!(
            transport.sent().concat().ends_with(b"\x03"),
            "actual Control-C remains available"
        );
        let recorder = harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .input_recorder
            .lock()
            .unwrap();
        let report = recorder.report();
        assert!(report.contains("selection-copied"));
        assert!(report.contains("control-interrupt"));
        assert!(!report.contains("fake-token-154"));
        assert!(!report.contains("auth.example.invalid"));
    }

    #[test]
    fn automation_settings_ui_persists_toggles_and_displays_save_failure() {
        use crate::configuration_startup::{SessionNameConfigurationFixture, TestSaveFailure};

        let file = SessionNameConfigurationFixture::new();
        let configuration = Configuration::empty();
        configuration.save_to_path(&file.path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.set_reloader_for_test(ConfigurationReloader::from_path_for_test(file.path.clone()));
        app.initialize_automation_preferences();
        app.state
            .dispatch(AppCommand::OpenSettings, &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 5200.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness
            .get_by_role_and_label(accesskit::Role::CheckBox, "Enable local MCP (Beta)")
            .click();
        harness.run();
        let settings = Configuration::load_from_path(&file.path).unwrap();
        assert!(settings.interface_settings().mcp_enabled());
        assert!(!settings.interface_settings().javascript_enabled());
        harness
            .get_by_role_and_label(
                accesskit::Role::CheckBox,
                "Enable JavaScript workflows (Beta)",
            )
            .click();
        harness.run();
        let settings = Configuration::load_from_path(&file.path).unwrap();
        assert!(settings.interface_settings().mcp_enabled());
        assert!(settings.interface_settings().javascript_enabled());

        harness
            .state()
            .configuration_reloader
            .fail_next_save_for_test(TestSaveFailure::BeforeWrite);
        harness
            .get_by_role_and_label(accesskit::Role::CheckBox, "Enable local MCP (Beta)")
            .click();
        harness.run();
        assert!(!harness.state().automation_mcp_enabled());
        assert!(!harness.state().automation_javascript_enabled());
        assert!(harness
            .query_by_label_contains("may remain on disk and be read after restart")
            .is_some());
        assert!(Configuration::load_from_path(&file.path)
            .unwrap()
            .interface_settings()
            .mcp_enabled());

        harness
            .get_by_label("Retry saving automation preferences (stay stopped)")
            .click();
        harness.run();
        let settings = Configuration::load_from_path(&file.path).unwrap();
        assert!(!settings.interface_settings().mcp_enabled());
        assert!(settings.interface_settings().javascript_enabled());
        assert!(!harness.state().automation_mcp_enabled());
        assert!(!harness.state().automation_javascript_enabled());
        assert!(harness
            .query_by_label_contains("remain stopped until restart")
            .is_some());
    }

    #[test]
    fn dev_tunnel_profile_save_uses_real_disk_result_without_connecting() {
        for fail in [false, true] {
            let directory = std::env::temp_dir().join(format!(
                "festerm-dtui-save-{}-{:?}-{fail}",
                std::process::id(),
                std::thread::current().id(),
            ));
            fs::create_dir(&directory).unwrap();
            let path = directory.join("config.toml");
            let configuration = Configuration::empty();
            if fail {
                fs::create_dir(&path).unwrap();
            } else {
                fs::write(&path, configuration.to_toml().unwrap()).unwrap();
            }
            let mut app = FesTermApp::for_test_with_configuration(configuration);
            app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
            let profile = festerm_config::Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
            let tab_id = app.state.active();
            let tabs_before = app.state.tabs().len();
            assert_eq!(
                app.save_dev_tunnel_profile(
                    tab_id,
                    egui::Id::new(("save-test", fail)),
                    profile.clone(),
                    &egui::Context::default(),
                ),
                !fail
            );
            assert_eq!(app.state.active(), tab_id);
            assert_eq!(app.state.tabs().len(), tabs_before);
            if fail {
                assert!(path.is_dir());
                assert!(app.state.configuration().profile("owned").is_none());
                assert!(!app.configuration_status.was_saved());
            } else {
                assert_eq!(app.state.configuration().profile("owned"), Some(&profile));
                let saved = Configuration::parse(&fs::read_to_string(&path).unwrap()).unwrap();
                assert_eq!(saved.profile("owned"), Some(&profile));
            }
            fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn keyboard_settings_ui_save_reload_preserves_profiles_and_preferences() {
        let configuration = Configuration::parse("schema_version = 1\n[[profiles]]\nkind = 'local'\nid = 'controlled'\nexecutable = 'controlled-unused'\n[settings]\nstatus_bar_visible = false\nterminal_font = 'julia-mono'\n").unwrap();
        let directory = std::env::current_dir()
            .unwrap()
            .join(format!(".keyboard-save-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        fs::write(&path, configuration.to_toml().unwrap()).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.state
            .dispatch(AppCommand::OpenSettings, &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(752.0, 5200.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness
            .get_by_role_and_label(accesskit::Role::Button, "Keyboard shortcuts")
            .click();
        harness.run();
        harness
            .get_by_role_and_label(accesskit::Role::Button, "New Session")
            .click();
        harness.run();
        harness.get_by_label("Clear binding").click();
        harness.run();
        let loaded = Configuration::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(loaded.profiles(), configuration.profiles());
        assert!(!loaded.interface_settings().status_bar_visible());
        assert_eq!(
            loaded.interface_settings().terminal_font(),
            TerminalFontPreference::JuliaMono
        );
        assert_eq!(
            loaded.interface_settings().keyboard_bindings().effective(
                festerm_config::KeyboardAction::NewSession,
                cfg!(target_os = "macos")
            ),
            ""
        );
        harness.get_by_label("Restore default").click();
        harness.run();
        assert!(Configuration::parse(&fs::read_to_string(&path).unwrap())
            .unwrap()
            .interface_settings()
            .keyboard_bindings()
            .is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn image_budget_settings_ui_save_and_restart_preserve_unrelated_configuration() {
        use festerm_config::ImageMemoryBudgetPreference as Budget;
        let configuration = Configuration::parse("schema_version = 1\n[[profiles]]\nkind = 'local'\nid = 'controlled'\nexecutable = 'controlled-unused'\n[settings]\nstatus_bar_visible = false\n").unwrap();
        let directory = std::env::temp_dir().join(format!(
            "festerm-image-budget-settings-{}-{:?}",
            std::process::id(),
            std::thread::current().id(),
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.state
            .dispatch(AppCommand::OpenSettings, &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(752.0, 5200.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness
            .get_by_role_and_label(accesskit::Role::ComboBox, "Image memory budget")
            .click();
        harness.run();
        harness.get_by_label("128 MiB").click();
        harness.run();
        let loaded = Configuration::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            loaded.interface_settings().image_memory_budget(),
            Budget::MiB128
        );
        assert_eq!(loaded.profiles(), configuration.profiles());
        assert!(!loaded.interface_settings().status_bar_visible());
        assert_eq!(harness.state().image_budget.preference(), Budget::MiB128);
        assert_eq!(harness.state().state.image_memory_budget(), Budget::MiB128);
        assert!(harness.state().configuration_status.was_saved());
        assert_eq!(
            harness.state_mut().take_configuration_broadcast(),
            Some(loaded.clone())
        );
        let restarted = FesTermApp::for_test_with_configuration(loaded);
        assert_eq!(restarted.image_budget.preference(), Budget::MiB128);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn image_budget_live_failed_save_is_not_overwritten_by_stale_sibling_settings() {
        use festerm_config::ImageMemoryBudgetPreference as Budget;
        let context = egui::Context::default();
        let mut first = FesTermApp::for_test_with_configuration(Configuration::empty());
        let mut sibling = FesTermApp::for_test_with_configuration(Configuration::empty());
        first.image_budget =
            crate::markdown_images::ImageMemoryBudget::for_context(&context, Budget::MiB512);
        sibling.image_budget =
            crate::markdown_images::ImageMemoryBudget::for_context(&context, Budget::MiB512);
        first.set_image_memory_budget(Budget::MiB64, &context);
        assert!(!first.configuration_status.was_saved());
        assert!(first.take_configuration_broadcast().is_none());
        assert_eq!(
            first
                .state
                .configuration()
                .interface_settings()
                .image_memory_budget(),
            Budget::MiB512
        );
        assert_eq!(sibling.state.image_memory_budget(), Budget::MiB512);
        assert_eq!(
            sibling.current_interface_settings().image_memory_budget(),
            Budget::MiB64
        );
        sibling.adopt_broadcast_configuration(Configuration::empty());
        assert_eq!(sibling.image_budget.preference(), Budget::MiB64);
        sibling
            .state
            .dispatch(AppCommand::ToggleStatusBar, &context);
        sibling.persist_interface_settings();
        assert_eq!(first.image_budget.preference(), Budget::MiB64);
        let committed = Configuration::empty()
            .with_interface_settings(
                InterfaceSettings::DEFAULT.with_image_memory_budget(Budget::MiB256),
            )
            .unwrap();
        let active = sibling.state.active();
        sibling.adopt_broadcast_configuration(committed);
        assert_eq!(sibling.state.active(), active);
        assert_eq!(sibling.state.image_memory_budget(), Budget::MiB256);
        assert_eq!(first.image_budget.preference(), Budget::MiB256);
    }

    #[test]
    fn image_budget_reset_confirmation_restores_the_live_default_and_preserves_admitted_storage() {
        use festerm_config::ImageMemoryBudgetPreference as Budget;
        let configuration = Configuration::empty()
            .with_interface_settings(
                InterfaceSettings::DEFAULT.with_image_memory_budget(Budget::MiB2048),
            )
            .unwrap();
        let app = FesTermApp::for_test_with_configuration(configuration);
        let retained = app.image_budget.reserve(600 * 1024 * 1024, None).unwrap();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(752.0, 600.0))
            .build_ui_state(
                |ui, app: &mut FesTermApp| app.show_settings_reset_confirmation(ui.ctx(), false),
                app,
            );
        harness
            .state_mut()
            .request_reset_all_settings(&egui::Context::default());
        harness.run();
        harness.get_by_label("Reset").click();
        harness.run();
        assert_eq!(harness.state().image_budget.preference(), Budget::MiB512);
        assert_eq!(harness.state().state.image_memory_budget(), Budget::MiB512);
        assert!(harness.state().image_budget.is_over_budget());
        assert!(harness.state().image_budget.reserve(1, None).is_err());
        assert_eq!(
            harness.state().image_budget.usage_for_test(),
            (600 * 1024 * 1024, 0)
        );
        drop(retained);
        assert!(!harness.state().image_budget.is_over_budget());
        assert!(harness.state().image_budget.reserve(1, None).is_ok());
    }

    #[test]
    fn paste_policy_normalizes_endings_and_counts_trailing_lines_exactly() {
        let normalized = normalize_paste_line_endings("first\r\nsecond\rthird\n");

        assert_eq!(normalized, "first\nsecond\nthird\n");
        assert_eq!(paste_line_count(&normalized), 4);
        assert_eq!(normalized.chars().count(), 19);
    }

    #[test]
    fn paste_preview_is_bounded_and_escapes_non_whitespace_controls() {
        let text = format!("one\ttwo\u{0007}\n{}", "x".repeat(900));
        let (preview, shown_lines, shown_characters) = bounded_paste_preview(&text);

        assert!(preview.starts_with("one\ttwo\\u{0007}\n"));
        assert_eq!(shown_lines, 2);
        assert_eq!(shown_characters, PASTE_PREVIEW_CHARACTER_LIMIT);
        assert!(shown_characters < text.chars().count());
    }

    #[test]
    fn wake_monitor_signal_drives_a_liveness_pass_and_then_clears_itself() {
        // No real wake monitor is installed by `for_test_with_live_session`
        // (that only happens via `install_wake_monitor`, called from the
        // real composition root); this simulates the OS-thread callback
        // firing directly, the same way any of the three platform monitors
        // would signal it.
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.wake_requested.store(true, Ordering::Release);

        app.check_wake_monitor_signal();

        assert!(!app.wake_requested.load(Ordering::Acquire));

        // A second pass with nothing pending is a harmless no-op.
        app.check_wake_monitor_signal();
    }

    #[test]
    fn close_confirmation_states_transport_specific_consequence() {
        assert!(CloseConsequence::TerminateLocalProcess
            .message()
            .contains("local process"));
        assert!(CloseConsequence::DisconnectSsh
            .message()
            .contains("SSH connection"));
        assert!(CloseConsequence::ClosePowerShell
            .message()
            .contains("PowerShell runspace"));
    }

    #[test]
    fn confirmation_width_preserves_margins_at_minimum_window_size() {
        assert_eq!(confirmation_width(360.0, 440.0), 328.0);
        assert_eq!(confirmation_width(360.0, 360.0), 328.0);
        assert_eq!(confirmation_width(900.0, 440.0), 440.0);
    }

    fn dialog_style_sizes() -> [egui::Vec2; 3] {
        [
            egui::vec2(752.0, 516.0),
            egui::vec2(360.0, 516.0),
            egui::vec2(360.0, 240.0),
        ]
    }

    fn dialog_style_harness(app: FesTermApp, size: egui::Vec2) -> Harness<'static, FesTermApp> {
        let mut harness = Harness::builder()
            .with_size(size)
            .with_max_steps(16)
            .build_ui_state(
                |ui, app: &mut FesTermApp| {
                    let rect = ui.ctx().content_rect();
                    let mut root = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("dialog_style_full_root")
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    root.set_clip_rect(rect);
                    app.ui_content(&mut root);
                },
                app,
            );
        harness.ctx.set_theme(egui::ThemePreference::Dark);
        harness.ctx.set_visuals(theme::default_visuals());
        harness
            .ctx
            .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
        harness.run_steps(4);
        harness
    }

    #[test]
    fn window_edge_cursor_survives_the_complete_app_frame_and_respects_viewport_guards() {
        let app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let mut harness = dialog_style_harness(app, egui::vec2(800.0, 600.0));
        let cases = [
            (egui::pos2(1.0, 1.0), egui::CursorIcon::ResizeNorthWest),
            (egui::pos2(799.0, 1.0), egui::CursorIcon::ResizeNorthEast),
            (egui::pos2(1.0, 599.0), egui::CursorIcon::ResizeSouthWest),
            (egui::pos2(799.0, 599.0), egui::CursorIcon::ResizeSouthEast),
            (egui::pos2(400.0, 1.0), egui::CursorIcon::ResizeNorth),
            (egui::pos2(400.0, 599.0), egui::CursorIcon::ResizeSouth),
            (egui::pos2(1.0, 300.0), egui::CursorIcon::ResizeWest),
            (egui::pos2(799.0, 300.0), egui::CursorIcon::ResizeEast),
        ];
        for (point, expected) in cases {
            harness.event(egui::Event::PointerMoved(point));
            harness.run();
            assert_eq!(
                harness.output().platform_output.cursor_icon,
                expected,
                "final full-frame output at {point:?}"
            );
            assert!(
                !harness
                    .output()
                    .viewport_output
                    .values()
                    .any(|output| output
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::BeginResize(_)))),
                "hover cannot begin resizing"
            );
        }
        let resize = |icon| cases.iter().any(|(_, expected)| *expected == icon);
        harness.event(egui::Event::PointerMoved(egui::pos2(400.0, 300.0)));
        harness.run();
        assert!(
            !resize(harness.output().platform_output.cursor_icon),
            "interior widgets retain their own cursor"
        );
        for fullscreen in [false, true] {
            let viewport = harness
                .input_mut()
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default();
            viewport.fullscreen = Some(fullscreen);
            viewport.maximized = Some(!fullscreen);
            harness.event(egui::Event::PointerMoved(egui::pos2(400.0, 1.0)));
            harness.run();
            assert!(
                !resize(harness.output().platform_output.cursor_icon),
                "maximized/fullscreen has no resize border"
            );
        }
    }

    fn assert_style_modal_inside_root(harness: &Harness<'_, FesTermApp>, id: &str) {
        let root = harness.ctx.content_rect();
        let modal = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new(id)))
            .expect("the modal is present");
        assert!(
            root.contains_rect(modal),
            "{id}: {modal:?} outside {root:?}"
        );
    }

    fn assert_style_action_inside_root(harness: &Harness<'_, FesTermApp>, label: &str) {
        let action = harness
            .query_all_by_label(label)
            .last()
            .expect("the modal action is present")
            .rect();
        assert!(
            harness.ctx.content_rect().contains_rect(action),
            "{label}: {action:?}"
        );
        assert!(
            action.height() >= 24.0 && action.width() >= 24.0,
            "{label}: {action:?}"
        );
        let (clip, text_rect) = harness
            .output()
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                (text.galley.job.text == label).then_some((
                    shape.clip_rect,
                    text.galley.rect.translate(text.pos.to_vec2()),
                ))
            })
            .next_back()
            .expect("the action label is painted");
        let visible = action.intersect(clip);
        assert!(
            clip.contains_rect(text_rect),
            "{label}: text clipped by {clip:?}"
        );
        assert!(clip.contains(action.center()));
        assert!(
            visible.width() >= 24.0 && visible.height() >= 24.0,
            "{label}: {action:?} loses its minimum visible click target to {clip:?}"
        );
    }

    fn assert_style_modal_action(harness: &Harness<'_, FesTermApp>, modal: &str, label: &str) {
        assert_style_action_inside_root(harness, label);
        let area = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new(modal)))
            .unwrap();
        let text_rect = harness
            .output()
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                (text.galley.job.text == label)
                    .then_some(text.galley.rect.translate(text.pos.to_vec2()))
            })
            .next_back()
            .unwrap();
        let action = harness
            .query_all_by_label(label)
            .find(|node| node.rect().contains(text_rect.center()) && node.rect().height() >= 24.0)
            .expect("the painted action belongs to its accessible modal control");
        assert!(
            area.contains_rect(action.rect()),
            "{label}: {:?}",
            action.rect()
        );
        if label == "Save" && modal == "text_editor_save_as" {
            let response = crate::save_as::save_response(&harness.ctx)
                .expect("the Save As widget response is present");
            let filename = harness
                .ctx
                .read_response(egui::Id::new("save_as_file_name"))
                .unwrap();
            assert_eq!(response.layer_id, filename.layer_id);
            assert_eq!(response.rect, action.rect());
            assert!(area.contains_rect(response.interact_rect));
            assert!(response.interact_rect.width() >= 24.0);
            assert!(response.interact_rect.height() >= 24.0);
        }
    }

    #[test]
    fn about_actions_stay_inside_the_full_root_with_licenses_and_update_disclosures() {
        for size in dialog_style_sizes() {
            for packaged in [false, true] {
                let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
                app.overlays.about_open = true;
                app.overlays.about_licenses_open = true;
                if packaged {
                    app.updates = UpdateController::ready_to_install_for_test();
                }
                let mut harness = dialog_style_harness(app, size);
                assert_style_modal_inside_root(&harness, "fesTerm about dialog");
                for label in [
                    "Copy Version Information",
                    "Hide Licenses",
                    "Restart in Safe Mode…",
                    "Close",
                ] {
                    assert_style_modal_action(&harness, "fesTerm about dialog", label);
                }
                harness.get_by_label(AI_AUTHORSHIP_SUMMARY);
                harness.get_by_label(AI_AUTHORSHIP_DETAIL);
                harness.get_by_label_contains("Crash reports and logs are not uploaded.");
                if packaged {
                    harness.get_by_label_contains(
                        "No profile, session, terminal, device, or configuration data is sent.",
                    );
                    assert_style_modal_action(
                        &harness,
                        "fesTerm about dialog",
                        "Install and Restart",
                    );
                } else {
                    assert!(harness.query_by_label("Check for Updates").is_none());
                }
                harness.query_all_by_label("Close").last().unwrap().click();
                harness.step();
                assert!(!harness.state().overlays.about_open);
                assert!(!harness.state().overlays.about_licenses_open);
            }
        }
    }

    #[test]
    fn safety_dialogs_fit_the_full_root_and_keep_cancel_safe_with_long_targets() {
        for size in dialog_style_sizes() {
            for purpose in ["close", "paste", "update", "reset"] {
                let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
                let context = egui::Context::default();
                app.state.dispatch(
                    AppCommand::RenameTab(
                        tab,
                        "synthetic-staging-with-a-long-stable-identity".to_owned(),
                    ),
                    &context,
                );
                let (modal, confirm) = match purpose {
                    "close" => {
                        set_confirm_session_close(&mut app, &context, true);
                        app.request_close_tab(tab, &context);
                        ("close_session_confirmation", "Close Session")
                    }
                    "paste" => {
                        let text = "printf 'owned Unicode λ fixture'\n".repeat(200);
                        app.handle_paste_request(tab, text, None, &context);
                        ("paste_confirmation", "Paste")
                    }
                    "update" => {
                        app.updates = UpdateController::ready_to_install_for_test();
                        app.request_update_install();
                        ("quit_confirmation", "Install and Restart")
                    }
                    "reset" => {
                        app.state.dispatch(AppCommand::ToggleChipLayout, &context);
                        app.request_reset_all_settings(&context);
                        ("reset_all_settings_confirmation", "Reset")
                    }
                    _ => unreachable!(),
                };
                let mut harness = dialog_style_harness(app, size);
                assert_style_modal_inside_root(&harness, modal);
                assert_style_action_inside_root(&harness, "Cancel");
                assert_style_action_inside_root(&harness, confirm);
                assert!(harness.get_by_label("Cancel").is_focused());
                let before = transport.sent();
                let selection = harness
                    .state()
                    .state
                    .session_tab(tab)
                    .unwrap()
                    .view
                    .selection()
                    .clone();

                let outside = egui::pos2(2.0, 2.0);
                harness.event(egui::Event::PointerMoved(outside));
                harness.event(egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.event(egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.step();
                assert!(
                    harness.state().overlays.blocks_terminal_input(),
                    "outside clicks do not dismiss a safety decision"
                );
                harness.key_press(egui::Key::Enter);
                harness.step();
                assert!(harness.state().state.session_tab(tab).is_some());
                assert!(!harness.state().quit_confirmed);
                assert!(!harness.state().update_restart_authorized);
                assert_eq!(transport.sent(), before);
                assert_eq!(
                    harness
                        .state()
                        .state
                        .session_tab(tab)
                        .unwrap()
                        .view
                        .selection(),
                    &selection
                );
            }
        }
    }

    #[test]
    fn narrow_confirmation_layout_preserves_escape_and_stale_generation_safety() {
        for paste in [false, true] {
            for stale in [false, true] {
                let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
                let context = egui::Context::default();
                if paste {
                    app.handle_paste_request(
                        tab,
                        "owned first\nowned second\n".repeat(200),
                        None,
                        &context,
                    );
                } else {
                    set_confirm_session_close(&mut app, &context, true);
                    app.request_close_tab(tab, &context);
                }
                let mut harness = dialog_style_harness(app, egui::vec2(360.0, 240.0));
                let before = transport.sent();
                if stale {
                    harness
                        .state_mut()
                        .state
                        .session_tab_mut(tab)
                        .unwrap()
                        .controller
                        .advance_lifecycle_generation();
                } else {
                    harness.key_press(egui::Key::Escape);
                }
                harness.step();
                assert!(harness.state().overlays.pending_close.is_none());
                assert!(harness.state().overlays.pending_paste.is_none());
                assert_eq!(harness.state().state.active(), tab);
                assert_eq!(transport.sent(), before);
                harness.event(egui::Event::Text("z".to_owned()));
                harness.run_steps(2);
                assert_eq!(
                    transport.sent().concat(),
                    b"z",
                    "viable terminal focus must return without an extra click"
                );
            }
        }
    }

    #[test]
    fn dirty_document_confirmation_wraps_actions_without_changing_the_save_default() {
        for size in dialog_style_sizes() {
            let (mut app, terminal, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
            let context = egui::Context::default();
            app.state
                .session_tab_mut(terminal)
                .unwrap()
                .terminal
                .ingest(b"owned history snapshot\r\n");
            app.state
                .dispatch(AppCommand::OpenTerminalHistoryInEditor, &context);
            let editor = app.state.active();
            let document = app.state.active_document().unwrap();
            app.request_close_tab(editor, &context);
            let mut harness = dialog_style_harness(app, size);
            assert_style_modal_inside_root(&harness, "document_close_confirmation");
            assert_style_action_inside_root(&harness, "Cancel");
            assert_style_action_inside_root(&harness, "Discard changes");
            let save = harness
                .query_all_by_label("Save")
                .find(|save| save.is_focused())
                .expect("Save remains the default");
            assert!(harness.ctx.content_rect().contains_rect(save.rect()));
            assert!(save.rect().height() >= 24.0);
            harness.key_press(egui::Key::Escape);
            harness.step();
            assert!(harness.state().overlays.pending_document_close.is_none());
            assert_eq!(harness.state().state.active(), editor);
            assert!(harness
                .state()
                .state
                .documents()
                .borrow()
                .get(document)
                .unwrap()
                .text()
                .is_dirty());
            assert!(transport.sent().is_empty());
        }
    }

    struct DialogStyleFixture(PathBuf);

    impl DialogStyleFixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let directory = std::env::current_dir()
                .unwrap()
                .join("target")
                .join("ui-style-fixtures")
                .join(format!(
                    "style-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ))
                .join("synthetic-project-with-a-long-directory-name");
            fs::create_dir_all(&directory).unwrap();
            fs::write(directory.join("NOTES.md"), "# Owned fixture\n").unwrap();
            Self(directory)
        }
    }

    impl Drop for DialogStyleFixture {
        fn drop(&mut self) {
            fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn save_as_nested_panels_preserve_the_short_sheet_paint_clip() {
        let fixture = DialogStyleFixture::new();
        let source = fixture.0.join("SOURCE.md");
        fs::write(&source, "# Synthetic source\n").unwrap();
        for size in dialog_style_sizes() {
            for show_details in [false, true] {
                let (mut app, _, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
                let context = egui::Context::default();
                if show_details {
                    app.state
                        .dispatch(AppCommand::ToggleShowSessionDetails, &context);
                }
                app.open_save_as_for_gallery(
                    source.clone(),
                    fixture.0.clone(),
                    "NOTES.md".to_owned(),
                    &context,
                );
                let mut harness = dialog_style_harness(app, egui::vec2(752.0, 516.0));
                harness.get_by_label("NOTES.md");
                harness.set_size(size);
                harness.run_steps(3);
                let area = harness
                    .ctx
                    .memory(|memory| memory.area_rect(egui::Id::new("text_editor_save_as")))
                    .unwrap();
                let name = harness.get_by_role_and_label(accesskit::Role::TextInput, "File name");
                assert!(
                    area.contains_rect(name.rect()),
                    "{size:?}: {:?}",
                    name.rect()
                );
                assert_style_modal_action(&harness, "text_editor_save_as", "Save");
                assert_style_modal_action(&harness, "text_editor_save_as", "Cancel");
                let mut table_text_seen = false;
                for shape in &harness.output().shapes {
                    let egui::Shape::Text(text) = &shape.shape else {
                        continue;
                    };
                    if !["Name", "Size", "Modified", "NOTES.md"]
                        .contains(&text.galley.job.text.as_str())
                    {
                        continue;
                    }
                    table_text_seen = true;
                    let visible = shape
                        .clip_rect
                        .intersect(harness.ctx.content_rect())
                        .intersect(text.galley.rect.translate(text.pos.to_vec2()));
                    assert!(
                        !visible.is_positive() || area.contains_rect(visible),
                        "{size:?}, details={show_details}: {} paints {visible:?} outside {area:?}",
                        text.galley.job.text
                    );
                }
                assert!(table_text_seen);
                assert!(transport.sent().is_empty());
                assert_eq!(fs::read_to_string(&source).unwrap(), "# Synthetic source\n");
                assert_eq!(
                    fs::read_to_string(fixture.0.join("NOTES.md")).unwrap(),
                    "# Owned fixture\n"
                );
            }
        }
    }

    #[test]
    fn deep_open_picker_keeps_initial_path_and_filter_visible_without_losing_ancestors() {
        let fixture = DialogStyleFixture::new();
        let directory = fixture
            .0
            .join("documentation")
            .join("architecture")
            .join("decisions")
            .join("release-review");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("NOTES.md"), "# Owned deep fixture\n").unwrap();
        for size in dialog_style_sizes() {
            for show_details in [false, true] {
                for missing in [false, true] {
                    let target = if missing {
                        directory.join("missing-owned-folder")
                    } else {
                        directory.clone()
                    };
                    let ancestors = crate::sftp_file_manager::breadcrumb_segments(
                        &festerm_ssh::SftpPath::local(&target),
                    );
                    let (mut app, _, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
                    if show_details {
                        app.state.dispatch(
                            AppCommand::ToggleShowSessionDetails,
                            &egui::Context::default(),
                        );
                    }
                    let mut picker =
                        MarkdownFilePicker::new_for_test(target, egui::Context::default());
                    picker.complete_pending_for_test();
                    app.overlays.markdown_file_picker = Some(picker);
                    let mut harness = dialog_style_harness(app, egui::vec2(752.0, 516.0));
                    let expected = if missing {
                        "Could not load the folder."
                    } else {
                        "NOTES.md"
                    };
                    harness.get_by_label(expected);
                    harness.set_size(size);
                    harness.run_steps(3);
                    let path = harness
                        .get_by_role_and_label(accesskit::Role::TextInput, "File or folder path");
                    assert!(harness.ctx.content_rect().contains_rect(path.rect()));
                    let area = harness
                        .ctx
                        .memory(|memory| memory.area_rect(egui::Id::new("markdown_file_picker")))
                        .unwrap();
                    assert!(path.rect().top() <= area.top() + 128.0,
                "deep breadcrumbs must not push the initial path field below the toolbar: {:?} in {area:?}",
                path.rect());
                    assert_eq!(
                        harness
                            .query_all_by_role(accesskit::Role::TextInput)
                            .count(),
                        2
                    );
                    let fields = harness
                        .query_all_by_role(accesskit::Role::TextInput)
                        .map(|field| field.rect())
                        .collect::<Vec<_>>();
                    for field in fields {
                        assert!(area.contains_rect(field), "{size:?}: {:?}", field);
                        {
                            let position = field.center();
                            harness.event(egui::Event::PointerMoved(position));
                            for pressed in [true, false] {
                                harness.event(egui::Event::PointerButton {
                                    pos: position,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE,
                                });
                            }
                            harness.run_steps(2);
                            assert!(
                                harness
                                    .query_all_by_role(accesskit::Role::TextInput)
                                    .find(|node| node.rect() == field)
                                    .unwrap()
                                    .is_focused(),
                                "{size:?}: the existing input does not accept pointer focus at {position:?}"
                            );
                        }
                    }
                    assert_style_modal_inside_root(&harness, "markdown_file_picker");
                    assert_style_modal_action(&harness, "markdown_file_picker", "Cancel");
                    if missing {
                        let (clip, text_rect) = harness
                            .output()
                            .shapes
                            .iter()
                            .find_map(|shape| {
                                let egui::Shape::Text(text) = &shape.shape else {
                                    return None;
                                };
                                (text.galley.job.text == expected).then_some((
                                    shape.clip_rect,
                                    text.galley.rect.translate(text.pos.to_vec2()),
                                ))
                            })
                            .expect("the initial folder error is painted");
                        assert!(
                            clip.contains_rect(text_rect),
                            "{size:?}: error clipped by {clip:?}"
                        );
                        assert!(area.contains_rect(text_rect));
                    } else {
                        assert!(
                            harness.output().shapes.iter().any(|shape| {
                                let egui::Shape::Text(text) = &shape.shape else {
                                    return false;
                                };
                                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                                text.galley.job.text == expected
                                    && shape.clip_rect.contains_rect(bounds)
                                    && area.contains_rect(bounds)
                            }),
                            "{size:?}, details={show_details}: the initial file row must visibly paint"
                        );
                        if size == egui::vec2(360.0, 240.0) {
                            harness.get_by_label("Sort").click();
                            harness.step();
                            harness.get_by_label("Modified").click();
                            harness.step();
                        }
                    }
                    if size == egui::vec2(360.0, 516.0) {
                        harness.get_by_label(&ancestors.last().unwrap().label);
                        harness
                            .get_by_label(&ancestors.last().unwrap().label)
                            .hover();
                        harness.event(egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(if missing { 260.0 } else { 120.0 }, 0.0),
                            phase: egui::TouchPhase::Move,
                            modifiers: egui::Modifiers::NONE,
                        });
                        harness.run_steps(30);
                        let ancestor = harness.get_by_label("architecture");
                        assert!(harness
                            .ctx
                            .content_rect()
                            .contains(ancestor.rect().center()));
                        ancestor.click();
                        harness.step();
                        harness
                            .state_mut()
                            .overlays
                            .markdown_file_picker
                            .as_mut()
                            .unwrap()
                            .complete_pending_for_test();
                        harness.step();
                        harness.get_by_label("decisions");
                        assert_eq!(
                            harness
                                .state()
                                .overlays
                                .markdown_file_picker
                                .as_ref()
                                .unwrap()
                                .current_directory(),
                            Some(directory.parent().unwrap().parent().unwrap().to_path_buf())
                        );
                    }
                    assert!(transport.sent().is_empty());
                    assert_eq!(
                        fs::read_to_string(directory.join("NOTES.md")).unwrap(),
                        "# Owned deep fixture\n"
                    );
                }
            }
        }
    }

    #[test]
    fn file_picker_sheets_fit_the_full_root_and_cancel_without_retargeting() {
        let fixture = DialogStyleFixture::new();
        for size in dialog_style_sizes() {
            for show_details in [false, true] {
                for save_as in [false, true] {
                    for missing in [false, true] {
                        let (mut app, tab, transport) =
                            FesTermApp::for_test_with_fake_ssh_session([]);
                        let directory = if missing {
                            fixture
                                .0
                                .join("missing-owned-folder-with-an-actionable-error")
                        } else {
                            fixture.0.clone()
                        };
                        let context = egui::Context::default();
                        if show_details {
                            app.state
                                .dispatch(AppCommand::ToggleShowSessionDetails, &context);
                        }
                        let modal = if save_as {
                            let mut picker = crate::save_as::SaveAsPicker::new_for_test(
                                directory,
                                "NOTES.md".to_owned(),
                                context,
                            );
                            picker.complete_pending_for_test();
                            app.overlays.save_as_picker = Some(picker);
                            "text_editor_save_as"
                        } else {
                            let mut picker = MarkdownFilePicker::new_for_test(directory, context);
                            picker.complete_pending_for_test();
                            app.overlays.markdown_file_picker = Some(picker);
                            "markdown_file_picker"
                        };
                        let mut harness = dialog_style_harness(app, size);
                        let expected = if missing {
                            "Could not load the folder."
                        } else {
                            "NOTES.md"
                        };
                        harness.get_by_label(expected);
                        assert_style_modal_inside_root(&harness, modal);
                        assert_style_modal_action(&harness, modal, "Cancel");
                        let cancel_rect = harness.get_by_label("Cancel").rect();
                        harness.get_by_label("Cancel").click();
                        harness.step();
                        assert!(harness.state().overlays.save_as_picker.is_none());
                        assert!(
                            harness.state().overlays.markdown_file_picker.is_none(),
                            "{size:?}, details={show_details}, missing={missing}, cancel={cancel_rect:?}, modal={:?}, cancel text shapes={:?}",
                            harness.ctx.memory(|memory| memory.area_rect(egui::Id::new(modal))),
                            harness.output().shapes.iter().filter_map(|shape| {
                                let egui::Shape::Text(text) = &shape.shape else { return None; };
                                (text.galley.job.text == "Cancel").then_some((shape.clip_rect, text.pos))
                            }).collect::<Vec<_>>()
                        );
                        assert_eq!(harness.state().state.active(), tab);
                        assert!(transport.sent().is_empty());
                        assert_eq!(
                            fs::read_to_string(fixture.0.join("NOTES.md")).unwrap(),
                            "# Owned fixture\n"
                        );
                        harness.event(egui::Event::Text("z".to_owned()));
                        harness.run_steps(2);
                        assert_eq!(transport.sent().concat(), b"z");
                    }
                }
            }
        }
    }

    #[test]
    fn resetting_already_default_interface_settings_needs_no_confirmation() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.request_reset_all_settings(&context);

        assert!(app.overlays.pending_settings_reset.is_none());
        assert_eq!(app.state.interface_settings(), InterfaceSettings::DEFAULT);
    }

    #[test]
    fn resetting_changed_interface_settings_is_safe_by_default_and_confirmed_deliberately() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state.dispatch(AppCommand::ToggleChipLayout, &context);
        app.state.dispatch(AppCommand::ToggleStatusBar, &context);
        assert_ne!(app.state.interface_settings(), InterfaceSettings::DEFAULT);

        app.request_reset_all_settings(&context);
        assert!(app.overlays.pending_settings_reset.is_some());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 400.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());

        harness.get_by_label("Cancel").click();
        harness.step();
        assert!(harness.state().overlays.pending_settings_reset.is_none());
        assert_ne!(
            harness.state().state.interface_settings(),
            InterfaceSettings::DEFAULT
        );

        harness.state_mut().request_reset_all_settings(&context);
        harness.step();
        harness.get_by_label("Reset").click();
        harness.step();
        assert!(harness.state().overlays.pending_settings_reset.is_none());
        assert_eq!(
            harness.state().state.interface_settings(),
            InterfaceSettings::DEFAULT
        );
    }

    #[test]
    fn native_termination_confirmation_defaults_to_cancel_and_escape_never_launches() {
        use crate::overlay_state::PendingNativeTerminationConfirmation;
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state
            .dispatch(AppCommand::ToggleShowResumableSessions, &context);
        let pending = PendingNativeTerminationConfirmation {
            session: crate::discovery::NativeSession::fixture(
                festerm_sessiond::UnattachedSession {
                    name: "owned-test-session".into(),
                    pid: 123,
                    endpoint: "owned-test-endpoint".into(),
                    created_at_unix_ms: 456,
                    shell: "owned-test-shell".into(),
                    arguments: Vec::new(),
                    working_directory: None,
                },
            ),
            cancel_focus_requested: false,
        };
        app.overlays.pending_native_termination = Some(pending.clone());
        assert!(app.overlays.blocks_terminal_input());
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());
        harness.get_by_label("Cancel").click();
        harness.step();
        assert!(harness
            .state()
            .overlays
            .pending_native_termination
            .is_none());
        assert!(!harness.state().state.native_termination_pending());
        harness.state_mut().overlays.pending_native_termination = Some(pending);
        harness.step();
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness
            .state()
            .overlays
            .pending_native_termination
            .is_none());
        assert!(!harness.state().state.native_termination_pending());
    }

    #[cfg(unix)]
    #[test]
    fn original_local_take_back_reviews_cancel_stale_and_two_backend_roundtrips() {
        use festerm_session::{Session, SessionLifecycle};
        use festerm_sessiond::{PersistentSession, UnattachedSession};
        use std::io::{Read, Write};
        use std::os::unix::{fs::PermissionsExt, net::UnixListener};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc, Arc,
        };

        // Existing sessiond admission/recovery wire, with owned socket/registry.
        // No real shell, user data, environment routing or external service.
        let fixture = tempfile::Builder::new()
            .prefix(".takeback-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let endpoint = fixture
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
            + "/socket";
        let listener = UnixListener::bind(&endpoint).unwrap();
        listener.set_nonblocking(true).unwrap();
        let registry = fixture.path().join("registry.json");
        let write_registry =
            |attached: bool| {
                std::fs::write(&registry, serde_json::to_vec(&serde_json::json!({
                "sessions": {"takeback": {
                    "name":"takeback", "pid":std::process::id(), "socket":endpoint,
                    "created_at_unix_ms":123, "attached":attached,
                    "protocol_version":3,
                    "snapshot_schema_version":festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION
                }}
            })).unwrap()).unwrap();
                std::fs::set_permissions(&registry, std::fs::Permissions::from_mode(0o600))
                    .unwrap();
            };
        write_registry(false);
        let admissions = Arc::new(AtomicUsize::new(0));
        let observed = Arc::clone(&admissions);
        let (displace, commands) = mpsc::channel();
        let (adopted, adoption) = mpsc::channel();
        let server = std::thread::spawn(move || {
            for (index, takeover) in [false, true, true].into_iter().enumerate() {
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < deadline,
                                "takeback admission {} stalled (takeover={takeover})",
                                index + 1
                            );
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                eprintln!(
                    "takeback admission {} accepted (takeover={takeover})",
                    index + 1
                );
                // The listener polls nonblocking; the accepted protocol stream
                // must be blocking before bounded read_exact on every platform.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut request = [0; festerm_sessiond::ADMISSION_BYTES];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(
                    festerm_sessiond::decode_admission_header(&request),
                    Some((takeover, festerm_sessiond::AttachKind::Local))
                );
                observed.fetch_add(1, Ordering::SeqCst);
                stream.write_all(&[1]).unwrap();
                let mut terminal =
                    festerm_core::Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap())
                        .unwrap();
                terminal.ingest(b"original");
                stream
                    .write_all(&festerm_sessiond::encode_recovery_snapshot(&terminal).unwrap())
                    .unwrap();
                loop {
                    let mut header = [0; 9];
                    stream.read_exact(&mut header).unwrap();
                    assert_eq!(&header[..4], b"FSD1");
                    let mut payload =
                        vec![0; u32::from_be_bytes(header[5..9].try_into().unwrap()) as usize];
                    stream.read_exact(&mut payload).unwrap();
                    if header[4] == 4 {
                        break;
                    }
                }
                eprintln!("takeback admission {} recovery adopted", index + 1);
                adopted.send(()).unwrap();
                commands.recv_timeout(Duration::from_secs(10)).unwrap();
                stream
                    .write_all(&festerm_sessiond::encode_server_stolen_frame())
                    .unwrap();
            }
        });
        let native = PersistentSession::resume_unattached_in(
            &UnattachedSession {
                name: "takeback".into(),
                pid: std::process::id(),
                endpoint: endpoint.clone(),
                created_at_unix_ms: 123,
                shell: String::new(),
                arguments: Vec::new(),
                working_directory: None,
            },
            fixture.path(),
            festerm_session::noop_session_event_notifier(),
        )
        .unwrap();
        let native_id = native.id();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let tab = app.state.place_take_back_fixture(native);
        let context = egui::Context::default();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        let pump = |h: &mut egui_kittest::Harness<'_, FesTermApp>, adopted: bool, phase: &str| {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut adoption_observed = false;
            loop {
                // Real eframe updates pump/adopt independently of UI redraws.
                // The fixture uses a no-op notifier, so run that owner boundary
                // explicitly even when kittest has no new repaint request.
                h.state_mut().pump_all_sessions(&context);
                h.step();
                let controller = &h.state().state.session_tab(tab).unwrap().controller;
                let Some(ApplicationSession::Persistent(native)) = controller.session() else {
                    panic!("{phase}: original persistent session disappeared");
                };
                let backend = native.lifecycle();
                let ready = if adopted {
                    adoption_observed |= adoption.try_recv().is_ok();
                    adoption_observed
                        && matches!(backend, SessionLifecycle::Running)
                        && matches!(controller.lifecycle(), Some(SessionLifecycle::Running))
                } else {
                    // A previous transport's cached Displaced event alone must
                    // not let the next review race the actual backend transition.
                    matches!(&backend, SessionLifecycle::Disconnected(error)
                        if error.message() == festerm_sessiond::DISPLACED_REASON)
                        && native.reconnect_available()
                        && matches!(controller.lifecycle(),
                            Some(SessionLifecycle::Disconnected(error))
                            if error.message() == festerm_sessiond::DISPLACED_REASON)
                };
                if ready {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "{phase}: takeback transition stalled; admissions={}, adoption={adoption_observed}, backend={backend:?}, controller={:?}, reconnect_available={}",
                    admissions.load(Ordering::SeqCst),
                    controller.lifecycle(),
                    native.reconnect_available()
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let confirm_take_back = |h: &mut egui_kittest::Harness<'_, FesTermApp>, phase: &str| {
            let before = h
                .state()
                .state
                .session_tab(tab)
                .unwrap()
                .controller
                .lifecycle_generation();
            h.get_by_label("Take back").click();
            // Process the rendered confirmation before waiting for the backend.
            h.step();
            assert!(
                h.state().overlays.pending_native_takeover.is_none(),
                "{phase}: confirmation click was not consumed"
            );
            assert_eq!(
                h.state()
                    .state
                    .session_tab(tab)
                    .unwrap()
                    .controller
                    .lifecycle_generation(),
                before + 1,
                "{phase}: confirmation did not queue one takeback; feedback={:?}",
                h.state().secure_storage_feedback
            );
        };
        pump(&mut harness, true, "initial admission/adoption");
        write_registry(true);
        displace.send(()).unwrap();
        pump(&mut harness, false, "first displacement before Cancel");
        let count = harness.state().state.tabs().len();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ReconnectSession(tab), &context);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());
        harness.get_by_label("Cancel").click();
        harness.step();
        assert_eq!(admissions.load(Ordering::SeqCst), 1);
        // Confirm from the original tab restores it through local admission.
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ReconnectSession(tab), &context);
        harness.run();
        let crate::overlay_state::NativeTakeoverSelection::OriginalView(mut dropped) = harness
            .state()
            .overlays
            .pending_native_takeover
            .as_ref()
            .unwrap()
            .selection
            .clone()
        else {
            panic!("original view review");
        };
        dropped.tab = crate::tabs::TabId::next_for_test();
        assert!(harness
            .state_mut()
            .state
            .confirm_local_take_back(&dropped)
            .is_err());
        assert_eq!(
            admissions.load(Ordering::SeqCst),
            1,
            "dropped view cannot attach"
        );
        confirm_take_back(&mut harness, "first reviewed takeback");
        pump(&mut harness, true, "first takeback admission/adoption");
        assert_eq!(harness.state().state.active(), tab);
        assert_eq!(harness.state().state.tabs().len(), count);
        assert_eq!(
            harness
                .state()
                .state
                .session_tab(tab)
                .unwrap()
                .controller
                .session()
                .unwrap()
                .id(),
            native_id
        );
        displace.send(()).unwrap();
        pump(
            &mut harness,
            false,
            "second displacement before stale review",
        );
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ReconnectSession(tab), &context);
        harness.run();
        harness
            .state_mut()
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .advance_lifecycle_generation();
        harness.get_by_label("Take back").click();
        harness.step();
        assert_eq!(
            admissions.load(Ordering::SeqCst),
            2,
            "stale review cannot attach"
        );
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ReconnectSession(tab), &context);
        harness.run();
        confirm_take_back(&mut harness, "second reviewed takeback");
        pump(&mut harness, true, "second takeback admission/adoption");
        assert_eq!(admissions.load(Ordering::SeqCst), 3);
        displace.send(()).unwrap();
        pump(
            &mut harness,
            false,
            "final displacement before ordinary reconnect",
        );
        // Explicit takebacks never change the stored ordinary reconnect policy.
        let session = harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .session()
            .unwrap();
        session.try_reconnect().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !matches!(session.lifecycle(), SessionLifecycle::Disconnected(error)
            if error.message().contains("attached elsewhere"))
        {
            assert!(
                Instant::now() < deadline,
                "ordinary reconnect did not refuse occupied generation: {:?}",
                session.lifecycle()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(admissions.load(Ordering::SeqCst), 3);
        server.join().unwrap();
    }

    #[test]
    fn native_takeover_confirmation_defaults_to_cancel_and_escape_never_attaches() {
        use crate::overlay_state::{NativeTakeoverSelection, PendingNativeTakeoverConfirmation};

        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state
            .dispatch(AppCommand::ToggleShowResumableSessions, &context);
        let original = app.state.active();
        let pending = PendingNativeTakeoverConfirmation {
            selection: NativeTakeoverSelection::Discovered(
                crate::discovery::NativeSession::fixture(festerm_sessiond::UnattachedSession {
                    name: "selected".into(),
                    pid: 123,
                    endpoint: "endpoint".into(),
                    created_at_unix_ms: 456,
                    shell: "shell".into(),
                    arguments: Vec::new(),
                    working_directory: None,
                }),
            ),
            cancel_focus_requested: false,
        };
        app.overlays.pending_native_takeover = Some(pending.clone());
        assert!(app.overlays.blocks_terminal_input());
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());
        harness.get_by_label("Cancel").click();
        harness.step();
        assert!(harness.state().overlays.pending_native_takeover.is_none());
        assert_eq!(harness.state().state.active(), original);

        harness.state_mut().overlays.pending_native_takeover = Some(pending);
        harness.step();
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness.state().overlays.pending_native_takeover.is_none());
        assert_eq!(harness.state().state.active(), original);
        assert!(harness.state().state.resume_error.is_none());
    }

    #[test]
    fn selecting_an_unavailable_terminal_font_keeps_one_stable_fallback_generation() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.terminal_font_generation = festerm_ui_egui::install_terminal_fonts(&context);
        app.effective_terminal_font = TerminalFontFamily::JetBrainsMono;
        let previous = app.terminal_font_generation;

        app.state.dispatch(
            AppCommand::SetTerminalFont(TerminalFontPreference::JuliaMono),
            &context,
        );
        app.reinstall_terminal_font(&context);

        assert_eq!(app.terminal_font_generation, previous);
        assert_eq!(
            app.state.interface_settings().terminal_font(),
            TerminalFontPreference::JuliaMono
        );
        assert_eq!(
            app.font_downloads.active(),
            TerminalFontPreference::JetBrainsMono
        );
        assert!(app.font_downloads.failed());
    }

    fn await_preferred_font(app: &mut FesTermApp, context: &egui::Context) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.font_downloads.active() != app.state.terminal_font() {
            app.reinstall_terminal_font(context);
            assert!(
                !app.font_downloads.failed(),
                "{:?}",
                app.font_downloads.status()
            );
            assert!(
                Instant::now() < deadline,
                "cached font worker did not complete"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn restored_optional_font_reconciles_without_reselection_or_preference_changes() {
        let context = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let configuration = Configuration::parse(
            "schema_version = 1\n[settings]\nterminal_font = 'julia-mono'\nterminal_ligatures = false\nemoji_presentation = 'monochrome'\n",
        ).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let saved = app.state.interface_settings();
        app.font_downloads = crate::font_downloads::FontDownloads::cached_for_test(
            directory.path(),
            TerminalFontPreference::JuliaMono,
        );
        app.reinstall_terminal_font(&context);
        assert_eq!(
            app.font_downloads.active(),
            TerminalFontPreference::JetBrainsMono
        );
        let fallback_generation = app.terminal_font_generation;
        await_preferred_font(&mut app, &context);
        assert_eq!(app.state.interface_settings(), saved);
        assert_eq!(
            app.terminal_font_set().family(),
            TerminalFontFamily::JuliaMono
        );
        assert_ne!(app.terminal_font_generation, fallback_generation);
        assert!(app
            .font_downloads
            .status()
            .unwrap()
            .contains("available offline"));
    }

    #[test]
    fn failed_optional_font_can_retry_without_losing_the_saved_family() {
        let context = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("font-store");
        std::fs::write(&root, b"not a directory").unwrap();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state.dispatch(
            AppCommand::SetTerminalFont(TerminalFontPreference::IosevkaTerm),
            &context,
        );
        let saved = app.state.interface_settings();
        app.font_downloads = crate::font_downloads::FontDownloads::with_root(Some(root.clone()));
        app.reinstall_terminal_font(&context);
        let deadline = Instant::now() + Duration::from_secs(15);
        while !app.font_downloads.failed() {
            app.reinstall_terminal_font(&context);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.state.interface_settings(), saved);
        assert_eq!(
            app.font_downloads.active(),
            TerminalFontPreference::JetBrainsMono
        );
        std::fs::remove_file(&root).unwrap();
        let _ = crate::font_downloads::FontDownloads::cached_for_test(
            &root,
            TerminalFontPreference::IosevkaTerm,
        );
        app.state.dispatch(AppCommand::OpenSettings, &context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1400.0, 5200.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness.get_by_label("Retry font download").click();
        harness.step();
        let context = harness.ctx.clone();
        await_preferred_font(harness.state_mut(), &context);
        assert_eq!(harness.state().state.interface_settings(), saved);
        assert_eq!(
            harness.state().font_downloads.active(),
            TerminalFontPreference::IosevkaTerm
        );
    }

    #[test]
    fn shared_context_windows_keep_successful_font_installed_while_a_sibling_is_pending_or_fails() {
        let context = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let family = TerminalFontPreference::MapleMono;
        let mut successful = FesTermApp::for_test_with_fake_ssh_session([]).0;
        let mut lagging = FesTermApp::for_test_with_fake_ssh_session([]).0;
        for app in [&mut successful, &mut lagging] {
            app.state
                .dispatch(AppCommand::SetTerminalFont(family), &context);
            app.terminal_fonts_installed = true;
        }
        festerm_ui_egui::reconcile_terminal_font_preference(&context, terminal_font_family(family));
        let (fallback, fallback_generation) =
            festerm_ui_egui::terminal_font_installation(&context).unwrap();
        assert_eq!(fallback, TerminalFontFamily::JetBrainsMono);
        for app in [&mut successful, &mut lagging] {
            app.effective_terminal_font = fallback;
            app.terminal_font_generation = fallback_generation;
            app.apply_terminal_font_policy();
        }
        successful.font_downloads =
            crate::font_downloads::FontDownloads::cached_for_test(directory.path(), family);
        let (pending, completion) = crate::font_downloads::FontDownloads::pending_for_test(family);
        lagging.font_downloads = pending;

        let deadline = Instant::now() + Duration::from_secs(15);
        while successful.font_downloads.active() != family {
            successful.reinstall_terminal_font(&context);
            lagging.reinstall_terminal_font(&context);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let installed = festerm_ui_egui::terminal_font_installation(&context).unwrap();
        assert_eq!(installed.0, TerminalFontFamily::MapleMono);
        assert_eq!(successful.terminal_font_set().family(), installed.0);
        assert_eq!(lagging.terminal_font_set().family(), installed.0);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(752.0, 516.0),
            )),
            ..Default::default()
        };
        for _ in 0..4 {
            lagging.reinstall_terminal_font(&context);
            successful.reinstall_terminal_font(&context);
            assert_eq!(
                festerm_ui_egui::terminal_font_installation(&context).unwrap(),
                installed,
                "a pending sibling must not reinstall fallback"
            );
            let mut output = context.run_ui(input.clone(), |ui| lagging.ui_content(ui));
            output.textures_delta.clear();
            let session = lagging
                .state
                .session_tab(lagging.state.active())
                .expect("test window retains its terminal");
            assert!(
                session.view.diagnostics().calculated_dimensions.is_some(),
                "the pending window must continue painting its terminal"
            );
        }

        completion
            .send(Err("deterministic failure".into()))
            .unwrap();
        lagging.reinstall_terminal_font(&context);
        assert!(lagging.font_downloads.failed());
        assert_eq!(
            festerm_ui_egui::terminal_font_installation(&context).unwrap(),
            installed,
            "a failed sibling must not replace a successful installation"
        );
        assert_eq!(lagging.terminal_font_set().family(), installed.0);
        assert!(!lagging.terminal_font_download_failed());
        assert!(lagging
            .terminal_font_download_status()
            .unwrap()
            .contains("available offline"));
    }

    /// Puts the close-confirmation preference in a known state rather than
    /// inheriting whatever the current default happens to be, so a test says
    /// which behaviour it is exercising.
    fn set_confirm_session_close(app: &mut FesTermApp, context: &egui::Context, confirm: bool) {
        if app.state.interface_settings().confirm_session_close() != confirm {
            app.state
                .dispatch(AppCommand::ToggleConfirmSessionClose, context);
        }
        assert_eq!(
            app.state.interface_settings().confirm_session_close(),
            confirm
        );
    }

    #[test]
    fn live_close_confirmation_asks_when_the_preference_is_on() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        set_confirm_session_close(&mut app, &context, true);
        app.request_close_tab(tab, &context);
        assert!(app.overlays.pending_close.is_some());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 516.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());

        harness.key_press(egui::Key::Enter);
        harness.step();
        assert!(harness.state().overlays.pending_close.is_some());
        assert_eq!(harness.state().state.active(), tab);

        harness.get_by_label("Close Session").click();
        harness.step();
        assert!(harness.state().overlays.pending_close.is_none());
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));
    }

    fn app_with_powershell_tab(context: &egui::Context) -> (FesTermApp, TabId) {
        let configuration = Configuration::new(vec![festerm_config::Profile::powershell(
            "ps",
            "win.example.test",
            5986,
            "alice",
        )
        .expect("PowerShell profile is valid")])
        .expect("configuration is valid");
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.state.dispatch(
            AppCommand::OpenConfiguredPowerShellProfile {
                profile_id: "ps".to_owned(),
            },
            context,
        );
        let tab = app.state.active();
        (app, tab)
    }

    #[test]
    fn discovery_action_guard_rejects_stale_owners_and_caps_only_new_workers() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state.dispatch(AppCommand::OpenEnterprise, &context);
        let old_owner = app.state.active();
        app.state.dispatch(AppCommand::OpenRemoteSessions, &context);
        let current_owner = app.state.active();
        assert_ne!(old_owner, current_owner);
        assert!(!app.auxiliary_action_allowed(old_owner, true));
        assert!(app.overlays.transient_notice.is_some());
        let handles: Vec<_> = (0..32).map(|_| app.retire_powershell_for_test()).collect();
        assert!(!app.auxiliary_action_allowed(current_owner, true));
        assert!(app.auxiliary_action_allowed(current_owner, false));
        for handle in handles {
            handle.finish_for_test();
        }
        app.state.drain_background_tabs(&context);
        assert!(app.auxiliary_action_allowed(current_owner, true));
        app.powershell_shutdown_started = Some(Instant::now());
        assert!(!app.auxiliary_action_allowed(current_owner, true));
    }

    #[test]
    fn powershell_password_save_links_only_unchanged_saved_profile() {
        use crate::configuration_startup::ConfigurationLoadFailure;

        for scenario in 0..4 {
            let profile =
                Profile::powershell("ps-save", "win.example.test", 5986, "fixture").unwrap();
            let mut harness =
                harness_with_configuration(Configuration::new(vec![profile]).unwrap());
            let directory = tempfile::tempdir().unwrap();
            let reloader =
                ConfigurationReloader::from_path_for_test(directory.path().join("config.toml"));
            harness.state_mut().configuration_reloader = match scenario {
                2 => reloader.with_save_failure_for_test(ConfigurationLoadFailure::Unreadable),
                3 => reloader.with_save_failure_for_test(ConfigurationLoadFailure::OutcomeUnknown),
                _ => reloader,
            };
            let context = egui::Context::default();
            harness.state_mut().store_password_for_profile(
                "ps-save".to_owned(),
                crate::tabs::PasswordToStore::new("fixture-password".to_owned()),
                festerm_ssh::SshSessionOptions::new(),
                None,
                &context,
            );
            let mut pending = harness
                .state_mut()
                .overlays
                .pending_password_store
                .take()
                .unwrap();
            let outcome = pending
                .receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            let reference = outcome
                .as_ref()
                .unwrap()
                .reference()
                .duplicate_for_transport();
            let store = Arc::clone(&pending.store);
            let (sender, receiver) = mpsc::sync_channel(1);
            sender.send(outcome).unwrap();
            pending.receiver = receiver;
            harness.state_mut().overlays.pending_password_store = Some(pending);
            if scenario == 1 {
                harness.state_mut().state.replace_configuration(
                    Configuration::new(vec![Profile::powershell(
                        "ps-save",
                        "different.example.test",
                        5986,
                        "fixture",
                    )
                    .unwrap()])
                    .unwrap(),
                );
            }
            harness.state_mut().process_pending_password_store(&context);
            let saved = harness
                .state()
                .state
                .configuration()
                .profile("ps-save")
                .unwrap();
            if scenario == 0 {
                assert!(saved.credential_reference().is_some());
                assert!(store.get(&reference).is_ok());
                assert!(!harness
                    .state()
                    .state
                    .configuration()
                    .to_toml()
                    .unwrap()
                    .contains("fixture-password"));
                let broadcast = harness
                    .state_mut()
                    .take_configuration_broadcast()
                    .expect("credential save must reach sibling windows");
                assert!(broadcast
                    .profile("ps-save")
                    .unwrap()
                    .credential_reference()
                    .is_some_and(|saved| saved == &reference));
            } else {
                assert!(saved.credential_reference().is_none());
                if scenario == 3 {
                    assert!(store.get(&reference).is_ok());
                    assert_eq!(
                        harness.state().secure_storage_feedback,
                        Some(crate::configuration_startup::UNKNOWN_RESOURCE_SAVE_MESSAGE)
                    );
                } else {
                    assert!(store.get(&reference).is_err());
                }
                assert!(harness.state_mut().take_configuration_broadcast().is_none());
            }
            assert!(matches!(
                harness.state().state.active_tab().content,
                TabContent::Launcher
            ));
        }
    }

    #[test]
    fn powershell_command_editor_is_not_terminal_input_surface() {
        let context = egui::Context::default();
        let (app, _) = app_with_powershell_tab(&context);

        assert!(!app.terminal_surface_owns_input());
        assert!(!app.terminal_owns_input());
        let shortcuts = app.shortcut_context(&context, false);
        assert!(!shortcuts.terminal_input);
        assert!(!shortcuts.allows(festerm_config::KeyboardAction::Copy));
        assert!(!shortcuts.allows(festerm_config::KeyboardAction::Paste));
    }

    #[test]
    fn powershell_close_confirmation_covers_active_work_without_terminal_shutdown() {
        let context = egui::Context::default();
        let (mut app, tab) = app_with_powershell_tab(&context);
        set_confirm_session_close(&mut app, &context, true);
        let TabContent::PowerShell(powershell) = &mut app.state.active_tab_mut().content else {
            panic!("expected active PowerShell tab");
        };
        powershell.set_state_for_test(crate::powershell::PowerShellState::Running);

        app.request_close_tab(tab, &context);

        let pending = app
            .overlays
            .pending_close
            .as_ref()
            .expect("running PowerShell needs close confirmation");
        assert_eq!(pending.consequence, CloseConsequence::ClosePowerShell);
        assert_eq!(app.state.live_session_counts().powershell, 1);
    }

    #[test]
    fn escape_cancels_live_close_without_closing_session() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        set_confirm_session_close(&mut app, &context, true);
        app.request_close_tab(tab, &context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness.state().overlays.pending_close.is_none());
        assert_eq!(harness.state().state.active(), tab);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));
    }

    #[test]
    fn disabled_close_confirmation_closes_live_session_immediately() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        set_confirm_session_close(&mut app, &context, false);

        app.request_close_tab(tab, &context);

        assert!(app.overlays.pending_close.is_none());
        assert!(matches!(
            app.state.active_tab().content,
            TabContent::Launcher
        ));
    }

    #[test]
    fn closing_with_no_live_sessions_needs_no_quit_confirmation() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.evaluate_close_request(&context);

        assert!(app.overlays.pending_quit.is_none());
    }

    #[test]
    fn closing_with_a_live_session_shows_aggregate_quit_confirmation() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);

        app.evaluate_close_request(&context);

        let pending = app.overlays.pending_quit.expect("should be pending");
        assert_eq!(pending.counts.local, 1);
        assert_eq!(pending.counts.ssh, 0);
        assert_eq!(pending.counts.serial, 0);
    }

    /// Closing an additional window (ADR 0033) ends only that window's own
    /// sessions, which is exactly what the "confirm before closing a live
    /// session" preference governs - so with the preference off the window
    /// closes without interrupting the user, the same way its tabs do.
    #[test]
    fn closing_a_secondary_window_honours_the_close_confirmation_preference() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.role = WindowRole::Secondary;
        set_confirm_session_close(&mut app, &context, false);

        app.evaluate_close_request(&context);

        assert!(app.overlays.pending_quit.is_none());
    }

    /// With the preference on, an additional window still confirms - but as
    /// a window close, not as quitting the application, which would misstate
    /// what the user is about to lose.
    #[test]
    fn closing_a_secondary_window_confirms_as_a_window_rather_than_a_quit() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.role = WindowRole::Secondary;
        set_confirm_session_close(&mut app, &context, true);

        app.evaluate_close_request(&context);

        assert!(app
            .overlays
            .pending_quit
            .is_some_and(|pending| pending.purpose == QuitConfirmationPurpose::CloseWindow));
    }

    /// The primary window's close quits the application and discards every
    /// window's work at once, which no per-session preference was asked
    /// about, so it keeps confirming regardless.
    #[test]
    fn closing_the_primary_window_confirms_even_with_the_preference_off() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.state
            .dispatch(AppCommand::ToggleConfirmSessionClose, &context);

        app.evaluate_close_request(&context);

        assert!(app
            .overlays
            .pending_quit
            .is_some_and(|pending| pending.purpose == QuitConfirmationPurpose::Quit));
    }

    #[test]
    fn native_smoke_close_bypasses_live_session_quit_confirmation() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.native_smoke = Some(NativeWindowSmoke::finished_for_test());

        app.evaluate_close_request(&context);

        assert!(app.overlays.pending_quit.is_none());
    }

    #[test]
    fn native_smoke_missing_primary_tab_fails_explicitly_and_closes() {
        let directory = smoke_artifact_directory("native-smoke-missing-primary");
        let result_path = directory.join("result.txt");
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.native_smoke = Some(NativeWindowSmoke::running_for_test(result_path.clone()));

        let mut output = context.run_ui(egui::RawInput::default(), |context| {
            app.drive_native_smoke(context);
        });

        assert_eq!(viewport_close_count(&output), 1);
        assert_eq!(
            fs::read_to_string(&result_path).unwrap(),
            "status=fail\ndetail=native smoke primary tab was not created; startup did not select the controlled smoke fixture\n"
        );

        output.textures_delta.clear();
        let mut repeated_output = context.run_ui(egui::RawInput::default(), |context| {
            app.drive_native_smoke(context);
        });
        assert_eq!(
            viewport_close_count(&repeated_output),
            0,
            "finished smoke must not request a second close"
        );
        assert_eq!(
            fs::read_to_string(&result_path).unwrap(),
            "status=fail\ndetail=native smoke primary tab was not created; startup did not select the controlled smoke fixture\n"
        );

        repeated_output.textures_delta.clear();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn native_smoke_timeout_still_fails_and_closes_when_primary_tab_is_missing() {
        let directory = smoke_artifact_directory("native-smoke-timeout-without-primary");
        let result_path = directory.join("result.txt");
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.native_smoke = Some(NativeWindowSmoke::timed_out_for_test(result_path.clone()));

        let mut output = context.run_ui(egui::RawInput::default(), |context| {
            app.drive_native_smoke(context);
        });

        assert_eq!(viewport_close_count(&output), 1);
        let result = fs::read_to_string(&result_path).unwrap();
        assert!(result.starts_with("status=fail\n"));
        assert!(
            result.contains("detail=timeout while in AwaitInitialOutput; focus=false"),
            "unexpected timeout result: {result}"
        );

        output.textures_delta.clear();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_second_close_request_does_not_reopen_the_quit_confirmation() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);

        app.evaluate_close_request(&context);
        app.overlays
            .pending_quit
            .as_mut()
            .unwrap()
            .cancel_focus_requested = true;
        app.evaluate_close_request(&context);

        // Still the same pending confirmation (focus flag untouched by a
        // second, redundant close-requested event), not a fresh one.
        assert!(
            app.overlays
                .pending_quit
                .expect("should still be pending")
                .cancel_focus_requested
        );
    }

    #[test]
    fn window_close_during_update_consent_preserves_live_sessions() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::ready_to_install_for_test();
        app.request_update_install();

        app.evaluate_close_request(&context);
        let mut output = context.end_pass();

        assert!(app
            .overlays
            .pending_quit
            .is_some_and(|pending| { pending.purpose == QuitConfirmationPurpose::InstallUpdate }));
        assert!(output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, egui::ViewportCommand::CancelClose)));
        output.textures_delta.clear();
    }

    #[test]
    fn cancelled_recovery_close_never_marks_the_window_as_accepted() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-recovery.stage"),
            festerm_document::SaveError::new("Recovery required", "Recover the retained bytes."),
        );
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);

        let mut output = context.run_ui(input, |ui| app.frame_logic(ui.ctx()));

        assert!(!app.window_close_accepted);
        assert!(output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, egui::ViewportCommand::CancelClose)));
        output.textures_delta.clear();
    }

    #[test]
    fn escape_cancels_one_modal_without_acknowledging_a_new_recovery_notice() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.overlays.pending_settings_reset =
            Some(crate::overlay_state::PendingSettingsResetConfirmation {
                cancel_focus_requested: false,
            });
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-recovery.stage"),
            festerm_document::SaveError::new("Recovery required", "Recover the retained bytes."),
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 520.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);

        harness.key_press(egui::Key::Escape);
        harness.step();

        assert!(harness.state().overlays.pending_settings_reset.is_none());
        assert!(harness
            .state()
            .overlays
            .open_refusal
            .as_ref()
            .is_some_and(crate::overlay_state::OpenRefusalNotice::requires_acknowledgement));
        assert!(harness.state().state.has_recovery_notices());
    }

    #[test]
    fn window_close_waits_for_explicit_recovery_notice_acknowledgement() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-recovery.stage"),
            festerm_document::SaveError::new("Recovery required", "Recover the retained bytes."),
        );
        app.quit_confirmed = true;

        app.evaluate_close_request(&context);
        let mut output = context.end_pass();
        assert!(output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, egui::ViewportCommand::CancelClose)));
        output.textures_delta.clear();

        app.overlays.open_refusal = app.state.take_open_refusal_notice();
        app.report_document_activation_error("A later activation failed.".to_owned());
        assert_eq!(
            app.overlays
                .open_refusal
                .as_ref()
                .and_then(|notice| notice.acknowledgement_path.as_deref())
                .map(std::path::PathBuf::as_path),
            Some(std::path::Path::new("/tmp/.festerm-save-recovery.stage"))
        );
        assert!(app.overlays.blocks_terminal_input_except_paste());
        app.evaluate_close_request(&context);
        let mut output = context.end_pass();
        assert!(output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, egui::ViewportCommand::CancelClose)));
        output.textures_delta.clear();
    }

    #[test]
    fn aggregate_quit_confirmation_is_safe_by_default_and_confirmed_deliberately() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.evaluate_close_request(&context);
        assert!(app.overlays.pending_quit.is_some());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 516.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());

        harness.key_press(egui::Key::Enter);
        harness.step();
        assert!(harness.state().overlays.pending_quit.is_some());
        assert!(!harness.state().quit_confirmed);

        harness.get_by_label("Quit fesTerm").click();
        harness.step();
        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(harness.state().quit_confirmed);
    }

    #[test]
    fn aggregate_quit_confirmation_accepts_accessibility_activation() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.evaluate_close_request(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 516.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness.get_by_label("Quit fesTerm").click_accesskit();
        harness.run();
        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(harness.state().quit_confirmed);
    }

    #[test]
    fn aggregate_quit_confirmation_accepts_accessibility_cancel() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.evaluate_close_request(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 516.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness.get_by_label("Cancel").click_accesskit();
        harness.run();
        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(!harness.state().quit_confirmed);
        assert!(harness.state().state.session_tab(tab).is_some());
    }

    /// A directory with one Markdown file in it, opened in an editor tab, with
    /// the application ready to render.
    fn app_with_open_editor(
        context: &egui::Context,
        contents: &str,
    ) -> (FesTermApp, std::path::PathBuf, std::path::PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "festerm-dirty-close-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("NOTES.md");
        std::fs::write(&path, contents).unwrap();

        // These tests are about closing, saving, and chip state. The editor
        // outline is on by default and debounces its Markdown parse behind a
        // repaint while typing settles, which the harness cannot tell from a
        // runaway repaint; the outline has its own tests, and this is not
        // what these are measuring.
        let configuration = Configuration::empty()
            .with_interface_settings(
                festerm_config::InterfaceSettings::DEFAULT
                    .with_editor(festerm_config::EditorSettings::DEFAULT.with_outline(false)),
            )
            .expect("settings are valid");
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.state
            .dispatch(AppCommand::OpenTextEditor { path: path.clone() }, context);
        (app, directory, path)
    }

    fn editor_harness(app: FesTermApp) -> Harness<'static, FesTermApp> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 640.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness
    }

    /// Types into the editor body through real key events, which is the only
    /// way a test can be sure the path the user takes is the path that dirties
    /// the document.
    fn type_into_editor(harness: &mut Harness<'static, FesTermApp>, text: &str) {
        switch_editor_to_edit(harness);
        let body = harness.get_by_role(egui::accesskit::Role::MultilineTextInput);
        body.focus();
        body.type_text(text);
        harness.run();
    }

    /// Markdown opens in Preview, because it is opened to be read (ADR 0034
    /// §4). A test that wants to type presses Edit first, the way a reader
    /// does.
    fn switch_editor_to_edit(harness: &mut Harness<'static, FesTermApp>) {
        if harness
            .query_all_by_role(egui::accesskit::Role::MultilineTextInput)
            .next()
            .is_some()
        {
            return;
        }
        harness
            .query_all_by_label("Edit")
            .next()
            .expect("the Edit segment of the mode control")
            .click();
        harness.run();
    }

    /// The chip's accessible name, which is where a screen reader hears the
    /// state the shape is showing (ADR 0034 §8).
    fn chip_name(harness: &Harness<'static, FesTermApp>, file: &str) -> String {
        harness
            .query_all_by_label_contains(file)
            .filter_map(|node| node.accesskit_node().label())
            .find(|label| label.ends_with("chip"))
            .unwrap_or_else(|| panic!("no chip for {file}"))
    }

    fn active_document_text(app: &FesTermApp) -> String {
        let document = app
            .state
            .active_document()
            .expect("an editor must be active");
        let documents = app.state.documents().clone();
        let registry = documents.borrow();
        registry
            .get(document)
            .expect("active document stays open")
            .text()
            .text()
            .to_owned()
    }

    #[test]
    fn save_as_opens_a_destination_sheet_from_the_toolbar() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);

        harness.get_by_label("Save As\u{2026}").click();
        harness.run();

        assert!(
            harness.state().overlays.save_as_picker.is_some(),
            "the toolbar's Save As has to be the way to a destination, not a dead control"
        );
        assert!(
            harness.query_by_label("File name").is_some(),
            "and the sheet has to be on screen with somewhere to type the name"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn saving_to_a_new_destination_moves_the_view_onto_the_file_it_wrote() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "beta");

        let destination = directory.join("COPY.md");
        let confirmed = crate::document_store::observe_destination(&destination).unwrap();
        harness.state_mut().state.dispatch(
            AppCommand::SaveTextDocumentTo {
                path: destination.clone(),
                destination: confirmed,
            },
            &context,
        );
        harness.run();

        assert!(
            std::fs::read_to_string(&destination)
                .unwrap()
                .contains("beta"),
            "the typing has to reach the file the user chose"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "alpha\n",
            "and must not reach the one they saved away from"
        );
        assert_eq!(
            chip_name(&harness, "COPY.md"),
            "COPY.md, saved chip",
            "the view follows the file it wrote, clean, under its new name"
        );
        assert!(
            harness.query_by_label_contains("NOTES.md").is_none(),
            "and nothing is left behind claiming to be the old file"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn the_chip_says_its_state_in_its_accessible_name() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);

        assert_eq!(chip_name(&harness, "NOTES.md"), "NOTES.md, saved chip");

        type_into_editor(&mut harness, "typed");

        assert_eq!(
            chip_name(&harness, "NOTES.md"),
            "NOTES.md, unsaved chip",
            "the state has to be in the name, not only in the shape"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_file_changed_underneath_turns_the_chip_into_a_conflict() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");

        fs::write(&path, "somebody else\n").unwrap();
        let documents = harness.state().state.documents().clone();
        let id = documents
            .borrow()
            .find_local(&path)
            .expect("the open document");
        documents.borrow_mut().refresh(id);
        harness.run();

        assert_eq!(
            chip_name(&harness, "NOTES.md"),
            "NOTES.md, in conflict chip",
            "a conflict is its own state, not a louder kind of unsaved"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Types into the editor body with vi keys live, the way a reader does:
    /// a plain `Event::Text` per character, not a synthesised command.
    fn vi_type_in_app(harness: &mut Harness<'static, FesTermApp>, keys: &str) {
        for character in keys.chars() {
            harness
                .input_mut()
                .events
                .push(egui::Event::Text(character.to_string()));
            harness.run();
        }
    }

    /// Runs an ex command the long way round: `:` in the body, then the line
    /// typed into the command area, then Return.
    fn run_editor_command(harness: &mut Harness<'static, FesTermApp>, command: &str) {
        vi_type_in_app(harness, ":");
        let field = harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("the command area's field");
        field.focus();
        harness.run();
        harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("the command area's field")
            .type_text(command);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        harness.run();
    }

    #[test]
    fn a_file_that_cannot_be_opened_says_so_instead_of_doing_nothing() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let binary = directory.join("image.bin");
        std::fs::write(&binary, [0u8, 1, 2, 3, 0, 255]).unwrap();
        let mut harness = editor_harness(app);

        harness.state_mut().state.dispatch(
            AppCommand::OpenTextEditor {
                path: binary.clone(),
            },
            &context,
        );
        harness.run();

        assert!(
            harness.state().overlays.open_refusal.is_some(),
            "a refusal the user never sees is the same as a click that missed"
        );
        assert!(
            harness
                .query_all_by_label_contains("image.bin")
                .next()
                .is_some(),
            "and it has to name the file that was refused"
        );
        assert!(
            harness
                .query_by_label_contains("This file appears to be binary")
                .is_some(),
            "in the words the document layer already has for it"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn quitting_with_a_bang_throws_the_changes_away_without_asking() {
        let context = egui::Context::default();
        let (mut app, directory, path) = app_with_open_editor(&context, "alpha\n");
        app.state.dispatch(
            AppCommand::SetEditorSettings(
                festerm_config::EditorSettings::default().with_vi_keys(true),
            ),
            &context,
        );
        // Reopened so the view picks up vi keys the way the next view a
        // reader opens would.
        let tab = app.state.active();
        app.state.dispatch(AppCommand::CloseTab(tab), &context);
        app.state
            .dispatch(AppCommand::OpenTextEditor { path: path.clone() }, &context);
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");

        run_editor_command(&mut harness, "q!");

        assert!(
            harness.state().overlays.pending_document_close.is_none(),
            "the exclamation mark is the confirmation; asking again ignores it"
        );
        assert!(
            harness.query_by_label_contains("NOTES.md").is_none(),
            "the view has to be gone"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "alpha\n",
            "and the typing must not have reached the file"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn the_next_editor_opens_the_way_the_last_one_was_set_up() {
        let context = egui::Context::default();
        let (mut app, directory, path) = app_with_open_editor(&context, "# Title\n\nalpha\n");
        app.state.dispatch(
            AppCommand::SetEditorSettings(
                festerm_config::EditorSettings::default()
                    .with_outline(true)
                    .with_line_numbers(false),
            ),
            &context,
        );
        assert!(
            app.state.interface_settings().editor().outline(),
            "the choice has to reach the settings that get written out"
        );

        let second = directory.join("OTHER.md");
        std::fs::write(&second, "# Other\n").unwrap();
        app.state
            .dispatch(AppCommand::OpenTextEditor { path: second }, &context);
        let harness = editor_harness(app);

        let options = harness
            .state()
            .state
            .active_editor_options()
            .expect("the new editor view");
        assert!(
            options.outline && !options.line_numbers,
            "a new view starts out the way the reader last left one"
        );
        assert!(
            harness.query_all_by_label_contains("Other").count() >= 1,
            "and the outline rail is actually on screen beside the text"
        );
        let _ = std::fs::remove_dir_all(&directory);
        let _ = path;
    }

    #[test]
    fn closing_a_clean_editor_asks_nothing_and_forgets_the_document() {
        let context = egui::Context::default();
        let (mut app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let tab = app.state.active();

        app.request_close_tab(tab, &context);

        assert!(app.overlays.pending_document_close.is_none());
        assert!(
            app.state.documents().borrow().is_empty(),
            "the last view going is what forgets the document"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn closing_the_final_view_of_a_dirty_document_asks_first() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");

        let tab = harness.state().state.active();
        harness.state_mut().request_close_tab(tab, &context);
        harness.run();

        let pending = harness
            .state()
            .overlays
            .pending_document_close
            .clone()
            .expect("the final view of a dirty document is asked about");
        assert_eq!(pending.title, "NOTES.md");
        assert!(
            pending.origin.ends_with("NOTES.md"),
            "the prompt names the fully qualified origin: {}",
            pending.origin
        );
        // Named in the prompt itself, not only in the state behind it.
        harness.get_by_label("Save changes to NOTES.md?");
        assert!(
            harness.query_all_by_label(pending.origin.as_str()).count() > 0,
            "the prompt shows where the file lives"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn closing_one_of_two_views_of_a_dirty_document_asks_nothing() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "# alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");

        // A second view of the same document, which is what Duplicate view opens.
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenAnotherEditorView, &context);
        harness.run();
        let editor_tab = harness
            .state()
            .state
            .tabs()
            .iter()
            .find(|tab| matches!(tab.content, TabContent::TextEditor(_)))
            .expect("the editor tab is still open")
            .id;

        harness.state_mut().request_close_tab(editor_tab, &context);
        harness.run();

        assert!(
            harness.state().overlays.pending_document_close.is_none(),
            "closing one of two views takes nothing away"
        );
        let documents = harness.state().state.documents().borrow();
        assert_eq!(documents.len(), 1, "the document outlives the view");
        let id = documents.find_local(&path).expect("still open");
        assert!(
            documents.get(id).unwrap().text().is_dirty(),
            "and it still holds what was typed"
        );
        drop(documents);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn the_dirty_close_prompt_focuses_save_and_escape_cancels() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        let tab = harness.state().state.active();
        harness.state_mut().request_close_tab(tab, &context);
        harness.run();

        // Save is the default action and is what the Return key reaches.
        assert!(
            harness
                .query_all_by_label("Save")
                .any(|save| save.is_focused()),
            "Save is focused, so Return saves rather than discarding"
        );

        harness.key_press(egui::Key::Escape);
        harness.step();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert!(
            harness
                .state()
                .state
                .tabs()
                .iter()
                .any(|open| open.id == tab),
            "cancelling leaves the tab open"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "alpha\n",
            "and writes nothing"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn saving_from_the_dirty_close_prompt_writes_the_file_and_closes_the_tab() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        let tab = harness.state().state.active();
        harness.state_mut().request_close_tab(tab, &context);
        harness.run();

        // Return, because Save is the focused action.
        harness.key_press(egui::Key::Enter);
        harness.step();
        harness.run();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "alpha\ntyped");
        assert!(
            !harness
                .state()
                .state
                .tabs()
                .iter()
                .any(|open| open.id == tab),
            "the tab closes once the write succeeded"
        );
        assert!(harness.state().state.documents().borrow().is_empty());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A dialog that creeps taller every frame ends with its question off the
    /// top of the screen and only its buttons left, which is how this one was
    /// found.
    #[test]
    fn the_dirty_close_prompt_keeps_the_size_it_opened_at() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1850.0, 1270.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        type_into_editor(&mut harness, "typed");
        let tab = harness.state().state.active();
        harness.state_mut().request_close_tab(tab, &context);
        harness.step();
        harness.step();

        let settled = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new("document_close_confirmation")))
            .expect("the prompt is on screen");
        for _ in 0..10 {
            harness.step();
        }
        let later = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::new("document_close_confirmation")))
            .expect("the prompt is still on screen");

        assert_eq!(
            settled, later,
            "the prompt is the same size ten frames after it opened"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn discarding_from_the_dirty_close_prompt_closes_without_writing() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        let tab = harness.state().state.active();
        harness.state_mut().request_close_tab(tab, &context);
        harness.run();

        harness.get_by_label("Discard changes").click();
        harness.step();
        harness.run();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "alpha\n",
            "discarding writes nothing"
        );
        assert!(!harness
            .state()
            .state
            .tabs()
            .iter()
            .any(|open| open.id == tab));
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn quitting_with_unsaved_text_asks_about_the_document_before_anything_else() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");

        assert!(!harness.state_mut().evaluate_close_request(&context));
        harness.run();

        let pending = harness
            .state()
            .overlays
            .pending_document_close
            .clone()
            .expect("a quit asks about unsaved text");
        assert_eq!(pending.title, "NOTES.md");
        assert_eq!(
            pending.then,
            crate::overlay_state::AfterDocumentClose::ResumeClose(QuitConfirmationPurpose::Quit),
            "answering it resumes the quit rather than ending there"
        );
        assert!(!harness.state().quit_confirmed);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn quitting_refuses_a_dirty_document_that_has_multiple_views() {
        let context = egui::Context::default();
        let (mut app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let document = app.state.active_document().unwrap();
        app.state
            .documents()
            .borrow_mut()
            .get_mut(document)
            .unwrap()
            .text_mut()
            .sync_from_view("unsaved\n")
            .unwrap();
        app.state
            .dispatch(AppCommand::OpenAnotherEditorView, &context);
        assert_eq!(
            app.state
                .documents()
                .borrow()
                .get(document)
                .unwrap()
                .views(),
            2
        );

        assert!(!app.evaluate_close_request(&context));

        assert_eq!(
            app.open_refusal_headline_for_test(),
            Some("Quitting is waiting for unsaved documents")
        );
        assert!(!app.window_close_accepted);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn powershell_cleanup_is_not_authorized_by_a_deferred_document_close() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        let handle = harness.state_mut().retire_powershell_for_test();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let mut output = context.run_ui(input, |ui| harness.state_mut().frame_logic(ui.ctx()));
        output.textures_delta.clear();
        assert!(!harness.state().window_close_requested());
        assert!(harness.state().overlays.pending_document_close.is_some());
        assert!(harness.state().powershell_shutdown_started.is_none());
        assert!(!handle.close_requested_for_test());
        assert!(output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::CancelClose)));
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness.state().window_close_requested());
        assert!(!handle.close_requested_for_test());
        handle.finish_for_test();
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_saved_document_is_no_longer_asked_about_when_quitting() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        harness.get_by_label("Save").click();
        harness.run();

        harness.state_mut().evaluate_close_request(&context);
        harness.run();

        assert!(
            harness.state().overlays.pending_document_close.is_none(),
            "nothing is unsaved, so nothing is asked"
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn escape_cancels_the_aggregate_quit_confirmation_without_quitting() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.evaluate_close_request(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(!harness.state().quit_confirmed);
    }

    #[derive(Debug)]
    struct FakeDroppedFile(std::path::PathBuf);

    impl egui::DroppedFile for FakeDroppedFile {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("test file drops are never read".to_owned())
        }
    }

    fn simulate_file_drop(context: &egui::Context, paths: &[&str]) {
        context.input_mut(|input| {
            for path in paths {
                input
                    .raw
                    .dropped_files
                    .push(std::sync::Arc::new(FakeDroppedFile(path.into())));
            }
        });
    }

    #[test]
    fn pending_paste_and_file_drop_hold_the_automation_fence_until_cancelled() {
        let context = egui::Context::default();
        let (mut app, tab, _) = FesTermApp::for_test_with_fake_ssh_session([]);
        let ime = Arc::new(festerm_session::AutomationEpoch::new());
        ime.transition(true);
        app.set_automation_ime_epoch(&ime);

        let fence = app
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .capture_automation_input_fence()
            .unwrap();
        app.handle_paste_request(tab, "one\ntwo".to_owned(), None, &context);
        assert!(app.overlays.pending_paste.is_some());
        {
            let _guard = festerm_session::automation_admission_lock().unwrap();
            assert!(!fence.is_current());
        }
        assert!(app
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .capture_automation_input_fence()
            .is_none());
        app.cancel_paste_confirmation();

        let session = app.state.session_tab_mut(tab).unwrap();
        assert!(session
            .controller
            .capture_automation_input_fence()
            .is_some());
        session.inspector_transport = InspectorTransport::Local { persistence: None };
        simulate_file_drop(&context, &["/tmp/file.txt"]);
        app.handle_dropped_files(&context);
        assert!(app.overlays.pending_file_drop.is_some());
        assert!(app
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .capture_automation_input_fence()
            .is_none());
        app.cancel_file_drop_confirmation();
        assert!(app
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .capture_automation_input_fence()
            .is_some());
    }

    #[test]
    fn dropping_a_file_on_a_live_local_session_stages_a_bounded_preview() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        simulate_file_drop(&context, &["/tmp/example.txt"]);

        app.handle_dropped_files(&context);

        let pending = app
            .overlays
            .pending_file_drop
            .expect("should stage a preview");
        assert_eq!(pending.tab, tab);
        assert_eq!(pending.text, "/tmp/example.txt");
        assert_eq!(pending.path_count, 1);
    }

    #[test]
    fn dropping_multiple_files_preserves_drop_order_space_joined() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        simulate_file_drop(&context, &["/tmp/b.txt", "/tmp/a.txt"]);

        app.handle_dropped_files(&context);

        let pending = app
            .overlays
            .pending_file_drop
            .expect("should stage a preview");
        assert_eq!(pending.text, "/tmp/b.txt /tmp/a.txt");
        assert_eq!(pending.path_count, 2);
    }

    #[test]
    fn dropping_a_file_on_launcher_is_rejected_with_a_transient_notice() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        simulate_file_drop(&context, &["/tmp/example.txt"]);

        app.handle_dropped_files(&context);

        assert!(app.overlays.pending_file_drop.is_none());
        assert!(app.overlays.transient_notice.is_some());
    }

    #[test]
    fn file_drop_confirmation_is_safe_by_default_and_confirmed_deliberately() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        simulate_file_drop(&context, &["/tmp/example.txt"]);
        app.handle_dropped_files(&context);
        assert!(app.overlays.pending_file_drop.is_some());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(440.0, 400.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Cancel").is_focused());

        harness.key_press(egui::Key::Enter);
        harness.step();
        assert!(harness.state().overlays.pending_file_drop.is_some());

        harness.get_by_label("Insert Path").click();
        harness.step();
        assert!(harness.state().overlays.pending_file_drop.is_none());
        // Confirming routes the path text through the same `Paste` input
        // path as an ordinary paste; verifying overlay/session identity
        // stays intact here (rather than asserting on real PTY echo
        // timing, which content assertions elsewhere in this file avoid
        // for the same reason) is the deterministic part of this contract.
        assert_eq!(harness.state().state.active(), tab);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));
    }

    #[test]
    fn escape_cancels_file_drop_without_inserting_anything() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        simulate_file_drop(&context, &["/tmp/example.txt"]);
        app.handle_dropped_files(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness.state().overlays.pending_file_drop.is_none());
    }

    #[test]
    fn open_terminal_search_opens_find_bar_and_focuses_query() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.open_terminal_search(&context);
        assert!(app.state.session_tab_mut(tab).unwrap().search.is_open());

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        assert!(harness.get_by_label("Find:").is_focused());
    }

    #[test]
    fn terminal_search_finds_and_navigates_matches() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        {
            let session = app.state.session_tab_mut(tab).unwrap();
            session
                .terminal
                .ingest(b"alpha line\r\nbeta line\r\nalpha again\r\n");
        }
        app.open_terminal_search(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness.get_by_label("Find:").type_text("alpha");
        harness.run();

        {
            let search = &harness
                .state_mut()
                .state
                .session_tab_mut(tab)
                .unwrap()
                .search;
            assert_eq!(search.match_count(), 2);
            assert_eq!(search.current_position(), Some(1));
        }

        harness.get_by_label("\u{2193}").click();
        harness.step();
        assert_eq!(
            harness
                .state_mut()
                .state
                .session_tab_mut(tab)
                .unwrap()
                .search
                .current_position(),
            Some(2)
        );
    }

    #[test]
    fn escape_closes_terminal_search_and_restores_terminal_focus() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.open_terminal_search(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(!harness
            .state_mut()
            .state
            .session_tab_mut(tab)
            .unwrap()
            .search
            .is_open());
    }

    #[test]
    fn find_in_terminal_palette_command_opens_the_find_bar() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        const FIND_IN_TERMINAL: u64 = 15;
        app.dispatch_palette_selection(FIND_IN_TERMINAL, &context);
        assert!(app.state.session_tab_mut(tab).unwrap().search.is_open());
    }

    #[test]
    fn open_terminal_history_in_editor_palette_command_creates_an_immutable_snapshot() {
        let context = egui::Context::default();
        let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        {
            let session = app.state.session_tab_mut(tab).unwrap();
            session.terminal.ingest("alpha\r\nbeta".as_bytes());
        }

        const OPEN_TERMINAL_HISTORY_IN_EDITOR: u64 = 17;
        let expected = app
            .state
            .session_tab(tab)
            .unwrap()
            .terminal
            .text_snapshot()
            .text()
            .to_owned();
        app.dispatch_palette_selection(OPEN_TERMINAL_HISTORY_IN_EDITOR, &context);

        assert!(matches!(
            app.state.active_tab().content,
            TabContent::TextEditor(_)
        ));
        assert_eq!(active_document_text(&app), expected);
        assert!(
            transport.sent().is_empty(),
            "opening a snapshot must not write to the live terminal"
        );

        app.state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest(b"\r\ngamma");
        assert_eq!(
            active_document_text(&app),
            expected,
            "later terminal output must not mutate the frozen snapshot"
        );
    }

    #[test]
    fn save_terminal_history_as_palette_command_opens_save_as_for_an_untitled_snapshot() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest("alpha\r\nbeta".as_bytes());

        const SAVE_TERMINAL_HISTORY_AS: u64 = 24;
        app.dispatch_palette_selection(SAVE_TERMINAL_HISTORY_AS, &context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::TextEditor(_)
        ));
        assert!(harness.state().overlays.save_as_picker.is_some());
        let document = harness
            .state()
            .state
            .active_document()
            .expect("snapshot editor is active");
        let documents = harness.state().state.documents().clone();
        let registry = documents.borrow();
        let open = registry.get(document).unwrap();
        assert!(matches!(
            open.origin(),
            festerm_document::DocumentOrigin::Untitled(_)
        ));
        assert!(open.text().is_dirty());
    }

    #[test]
    fn terminal_history_save_as_escape_preserves_snapshot_and_allows_reopening() {
        for focus_file_name in [false, true] {
            let context = egui::Context::default();
            let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
            let directory = tempfile::Builder::new()
                .prefix("festerm-history-save-as-escape-")
                .tempdir()
                .unwrap();
            app.overlays.save_as_directory = Some(directory.path().to_path_buf());
            let history = (1..=200)
                .map(|row| format!("Owned synthetic terminal history row {row:03}"))
                .collect::<Vec<_>>()
                .join("\r\n");
            app.state
                .session_tab_mut(tab)
                .unwrap()
                .terminal
                .ingest(history.as_bytes());
            let expected = app
                .state
                .session_tab(tab)
                .unwrap()
                .terminal
                .text_snapshot()
                .text()
                .to_owned();
            assert_eq!(expected.lines().count(), 200);
            const SAVE_TERMINAL_HISTORY_AS: u64 = 24;
            app.dispatch_palette_selection(SAVE_TERMINAL_HISTORY_AS, &context);

            let mut harness = Harness::builder()
                .with_size(egui::vec2(752.0, 516.0))
                .with_max_steps(16)
                .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
            harness.run();
            let snapshot_tab = harness.state().state.active();
            let document = harness.state().state.active_document().unwrap();
            assert!(harness.state().overlays.save_as_picker.is_some());
            if focus_file_name {
                harness.get_by_label("File name").focus();
                harness.run();
                assert!(harness.get_by_label("File name").is_focused());
            }

            harness.key_press(egui::Key::Escape);
            harness.run();

            assert!(
                harness.state().overlays.save_as_picker.is_none(),
                "Escape must dismiss Save As, including with the name field focused"
            );
            assert_eq!(harness.state().state.active(), snapshot_tab);
            assert_eq!(harness.state().state.active_document(), Some(document));
            assert_eq!(active_document_text(harness.state()), expected);
            harness.get_by_label("Save As\u{2026}").click();
            harness.run();
            assert!(harness.state().overlays.save_as_picker.is_some());
            harness.get_by_label("Cancel").click();
            harness.run();
            assert!(harness.state().overlays.save_as_picker.is_none());
            assert_eq!(active_document_text(harness.state()), expected);
            let documents = harness.state().state.documents().clone();
            let registry = documents.borrow();
            let open = registry.get(document).unwrap();
            assert!(matches!(
                open.origin(),
                festerm_document::DocumentOrigin::Untitled(_)
            ));
            assert!(open.text().is_dirty());
            assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
            assert!(transport.sent().is_empty());
        }
    }

    #[test]
    fn terminal_history_save_as_escape_cancels_pending_dirty_close() {
        let context = egui::Context::default();
        let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        let directory = tempfile::Builder::new()
            .prefix("festerm-history-close-save-as-escape-")
            .tempdir()
            .unwrap();
        app.overlays.save_as_directory = Some(directory.path().to_path_buf());
        app.state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest(b"Owned frozen terminal history");
        const OPEN_TERMINAL_HISTORY_IN_EDITOR: u64 = 17;
        app.dispatch_palette_selection(OPEN_TERMINAL_HISTORY_IN_EDITOR, &context);
        let snapshot_tab = app.state.active();
        let mut harness = editor_harness(app);
        harness
            .state_mut()
            .request_close_tab(snapshot_tab, &context);
        harness.run();
        harness
            .query_all_by_label("Save")
            .find(|save| save.is_focused())
            .expect("the dirty-close Save action should be focused")
            .click();
        harness.run();
        assert!(harness
            .state()
            .overlays
            .pending_document_close_after_save_as
            .is_some());
        assert!(harness.state().overlays.save_as_picker.is_some());

        harness.key_press(egui::Key::Escape);
        harness.run();

        assert!(harness.state().overlays.save_as_picker.is_none());
        assert!(harness
            .state()
            .overlays
            .pending_document_close_after_save_as
            .is_none());
        assert_eq!(harness.state().state.active(), snapshot_tab);
        assert_eq!(
            active_document_text(harness.state()),
            "Owned frozen terminal history"
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn oversized_terminal_history_snapshot_refuses_without_mutating_tabs_or_documents() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest(&vec![b'x'; 65 * 1024 + 1]);

        const OPEN_TERMINAL_HISTORY_IN_EDITOR: u64 = 17;
        app.dispatch_palette_selection(OPEN_TERMINAL_HISTORY_IN_EDITOR, &context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.step();

        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));
        assert_eq!(harness.state().state.tabs().len(), 1);
        assert_eq!(harness.state().state.documents().borrow().len(), 0);
        assert!(harness.state().overlays.save_as_picker.is_none());
        let notice = harness
            .state()
            .overlays
            .transient_notice
            .as_ref()
            .expect("the refusal must be surfaced")
            .0
            .clone();
        assert!(notice.starts_with("Cannot snapshot terminal history."));
        assert!(notice.contains("64 KB editor limit"));
    }

    #[test]
    fn saving_an_untitled_snapshot_from_dirty_close_continues_through_save_as() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        let directory = smoke_artifact_directory("snapshot-close-save");
        app.overlays.save_as_directory = Some(directory.clone());
        app.state
            .session_tab_mut(tab)
            .unwrap()
            .terminal
            .ingest("alpha\r\nbeta".as_bytes());
        const OPEN_TERMINAL_HISTORY_IN_EDITOR: u64 = 17;
        app.dispatch_palette_selection(OPEN_TERMINAL_HISTORY_IN_EDITOR, &context);
        let snapshot_tab = app.state.active();

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness
            .state_mut()
            .request_close_tab(snapshot_tab, &context);
        harness.run();
        harness
            .query_all_by_label("Save")
            .find(|save| save.is_focused())
            .expect("the dirty-close Save action should be focused")
            .click();
        harness.run();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert!(harness
            .state()
            .overlays
            .pending_document_close_after_save_as
            .is_some());
        assert!(harness.state().overlays.save_as_picker.is_some());

        harness
            .query_all_by_label("Save")
            .last()
            .expect("the Save As sheet should expose a Save action")
            .click();
        harness.run();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert!(harness
            .state()
            .overlays
            .pending_document_close_after_save_as
            .is_none());
        assert!(harness.state().overlays.save_as_picker.is_none());
        assert_eq!(harness.state().state.active(), tab);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));

        let entries: Vec<_> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries.len(), 1, "the snapshot should be written once");
        assert_eq!(fs::read_to_string(&entries[0]).unwrap(), "alpha\nbeta");
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn disconnected_terminal_history_can_still_open_in_editor() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        {
            let session = app.state.session_tab_mut(tab).unwrap();
            session.terminal.ingest("retained\r\nhistory".as_bytes());
            session.controller.set_lifecycle_for_test(
                festerm_session::SessionLifecycle::Disconnected(
                    festerm_session::SessionError::new(
                        festerm_session::SessionErrorKind::Output,
                        "link dropped",
                    ),
                ),
            );
        }

        app.state
            .dispatch(AppCommand::OpenTerminalHistoryInEditor, &context);

        assert!(matches!(
            app.state.active_tab().content,
            TabContent::TextEditor(_)
        ));
        assert!(active_document_text(&app).contains("retained"));
        assert!(active_document_text(&app).contains("history"));
    }

    fn sample_port_forwards() -> Vec<SshPortForwardRuntime> {
        vec![
            SshPortForwardRuntime::new(
                SshPortForwardDirection::Local,
                "127.0.0.1",
                15432,
                "db.internal",
                5432,
                SshPortForwardSource::Profile,
                SshPortForwardState::Active,
                None,
            ),
            SshPortForwardRuntime::new(
                SshPortForwardDirection::Remote,
                "127.0.0.1",
                18080,
                "127.0.0.1",
                8080,
                SshPortForwardSource::Ephemeral,
                SshPortForwardState::Failed,
                Some("remote bind denied".to_owned()),
            ),
        ]
    }

    #[test]
    fn disconnected_overlay_reconnects_the_same_tab_through_application_command() {
        let (app, tab, session) = FesTermApp::for_test_with_fake_ssh_session([
            festerm_session::SessionEvent::Output(b"retained content".to_vec()),
            festerm_session::SessionEvent::Lifecycle(
                festerm_session::SessionLifecycle::Disconnected(
                    festerm_session::SessionError::new(
                        festerm_session::SessionErrorKind::Output,
                        "test disconnect",
                    ),
                ),
            ),
        ]);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(run_frame, app);
        harness.run();
        harness.get_by_label("Open Diagnostics");
        let generation = harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .controller
            .lifecycle_generation();
        harness.get_by_label("Reconnect").click();
        harness.run();
        assert_eq!(harness.state().state.active(), tab);
        assert_eq!(
            session.operations(),
            vec![crate::session_controller::fake::FakeSshOperation::Reconnect]
        );
        assert_eq!(
            harness
                .state()
                .state
                .session_tab(tab)
                .unwrap()
                .controller
                .lifecycle_generation(),
            generation + 1
        );
        assert!(harness.query_by_label("Reconnect").is_none());
        assert!(harness.get_by_label("Terminal viewport").is_focused());
        assert!(harness
            .state()
            .state
            .session_tab(tab)
            .unwrap()
            .terminal
            .row_text(0)
            .expect("first terminal row")
            .contains("retained content"));
    }

    #[test]
    fn native_recovery_disconnect_guidance_is_visible_beside_reconnect_and_resume() {
        for inspector_open in [false, true] {
            let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([
                festerm_session::SessionEvent::Output(b"retained native history".to_vec()),
                festerm_session::SessionEvent::Lifecycle(
                    festerm_session::SessionLifecycle::Disconnected(
                        festerm_session::SessionError::new(
                            festerm_session::SessionErrorKind::Output,
                            festerm_sessiond::RECOVERY_RETRY_MESSAGE,
                        ),
                    ),
                ),
            ]);
            app.state.session_tab_mut(tab).unwrap().inspector_transport =
                InspectorTransport::Local {
                    persistence: Some(crate::tabs::InspectorPersistence {
                        provider_label: "fesTerm native",
                        session_name: "owned-recovery-fixture".to_owned(),
                    }),
                };
            if inspector_open {
                app.state.dispatch(
                    AppCommand::ToggleSessionInspector,
                    &egui::Context::default(),
                );
            }
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 800.0))
                .with_max_steps(16)
                .build_ui_state(run_frame, app);
            harness.run();
            assert_eq!(
                harness
                    .query_all_by_label(festerm_sessiond::RECOVERY_RETRY_MESSAGE)
                    .count(),
                if inspector_open { 2 } else { 1 },
                "guidance must be visible without opening Diagnostics"
            );
            assert!(harness
                .query_by_label("Copy redacted routing report")
                .is_none());
            for guidance in harness.query_all_by_label(festerm_sessiond::RECOVERY_RETRY_MESSAGE) {
                assert!(guidance.rect().left() >= 0.0);
                assert!(guidance.rect().right() <= 900.0);
                assert!(guidance.rect().bottom() <= 800.0);
            }
            harness
                .get_by_label(if inspector_open {
                    "Resume"
                } else {
                    "Reconnect"
                })
                .click();
            harness.run();
            assert_eq!(harness.state().state.active(), tab);
            assert_eq!(
                transport.operations(),
                vec![crate::session_controller::fake::FakeSshOperation::Reconnect]
            );
            assert_eq!(
                harness
                    .query_all_by_label(festerm_sessiond::RECOVERY_RETRY_MESSAGE)
                    .count(),
                0
            );
            assert!(harness
                .state()
                .state
                .session_tab(tab)
                .unwrap()
                .terminal
                .row_text(0)
                .unwrap()
                .contains("retained native history"));
        }
    }

    #[test]
    fn native_recovery_primary_ui_does_not_promote_raw_disconnect_details() {
        let message = format!(
            "{}; diagnostic-only detail",
            festerm_sessiond::RECOVERY_RETRY_MESSAGE
        );
        let (mut app, tab, _) =
            FesTermApp::for_test_with_fake_ssh_session([festerm_session::SessionEvent::Lifecycle(
                festerm_session::SessionLifecycle::Disconnected(
                    festerm_session::SessionError::new(
                        festerm_session::SessionErrorKind::Output,
                        &message,
                    ),
                ),
            )]);
        app.state.session_tab_mut(tab).unwrap().inspector_transport = InspectorTransport::Local {
            persistence: Some(crate::tabs::InspectorPersistence {
                provider_label: "fesTerm native",
                session_name: "owned-recovery-fixture".to_owned(),
            }),
        };
        app.state.dispatch(
            AppCommand::ToggleSessionInspector,
            &egui::Context::default(),
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 800.0))
            .build_ui_state(run_frame, app);
        harness.run();
        assert!(harness.query_by_label(&message).is_none());
        assert!(harness
            .query_by_label(festerm_sessiond::RECOVERY_RETRY_MESSAGE)
            .is_none());
        harness.get_by_label("The connection has been lost.");
        harness.get_by_label("Resume");
    }

    #[test]
    fn opening_the_port_forward_manager_shows_an_empty_state() {
        let context = egui::Context::default();
        let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([]);

        app.open_port_forward_manager(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        assert!(harness.query_by_label("Port Forward Manager").is_some());
        assert!(harness
            .query_by_label("No live port forwards yet.")
            .is_some());
        assert_eq!(
            session.operations(),
            vec![crate::session_controller::fake::FakeSshOperation::Query]
        );
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn port_forward_modal_preserves_pixels_focus_and_close_with_shared_painting() {
        use crate::software_background::{
            set_picker_backdrops_enabled, set_picker_frames_enabled, PanelTestProbe,
        };
        use egui_kittest::wgpu::{create_render_state, default_wgpu_setup, WgpuTestRenderer};

        for scale in [1.0, 2.0] {
            for width in [900.0, 480.0, 360.0] {
                let state = create_render_state(default_wgpu_setup(), Default::default());
                let probe = std::cell::OnceCell::new();
                let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([]);
                app.open_port_forward_manager(&egui::Context::default());
                let mut harness = Harness::builder()
                    .with_size(egui::vec2(width, 700.0))
                    .with_pixels_per_point(scale)
                    .renderer(WgpuTestRenderer::from_render_state(state.clone()))
                    .build_ui_state(
                        |ui, app: &mut FesTermApp| {
                            ui.ctx().all_styles_mut(|style| {
                                style.animation_time = 0.0;
                                style.visuals.text_cursor.blink = false;
                            });
                            probe.get_or_init(|| PanelTestProbe::install(ui.ctx(), &state));
                            app.ui_content(ui);
                        },
                        app,
                    );
                set_picker_backdrops_enabled(&harness.ctx, false);
                set_picker_frames_enabled(&harness.ctx, false);
                harness.run();
                let focused = harness.ctx.memory(|memory| memory.focused());
                let before = probe.get().unwrap().paints();
                let ordinary = harness.render().unwrap();
                let ordinary_paints = probe.get().unwrap().paints() - before;
                set_picker_backdrops_enabled(&harness.ctx, true);
                set_picker_frames_enabled(&harness.ctx, true);
                harness.run();
                let before = probe.get().unwrap().paints();
                let optimized = harness.render().unwrap();
                assert_eq!(ordinary, optimized, "width={width}, scale={scale}");
                assert_eq!(focused, harness.ctx.memory(|memory| memory.focused()));
                assert_eq!(
                    probe.get().unwrap().paints() - before,
                    ordinary_paints + if width >= 480.0 { 2 } else { 1 },
                    "width={width}, scale={scale}"
                );
                if width == 360.0 {
                    harness.key_press(egui::Key::Escape);
                } else {
                    harness.query_all_by_label("Close").last().unwrap().click();
                }
                harness.run();
                assert!(harness.state().overlays.port_forward_manager.is_none());
                assert_eq!(
                    session.operations(),
                    vec![crate::session_controller::fake::FakeSshOperation::Query]
                );
            }
        }
    }

    #[test]
    fn port_forward_manager_renders_runtime_snapshots_and_failure_details() {
        let context = egui::Context::default();
        let (mut app, _tab, _session) = FesTermApp::for_test_with_fake_ssh_session([
            festerm_session::SessionEvent::PortForwardsUpdated(sample_port_forwards()),
        ]);
        app.open_port_forward_manager(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(run_frame, app);
        harness.run();

        for label in [
            "127.0.0.1:15432",
            "db.internal:5432",
            "Profile",
            "Active",
            "127.0.0.1:18080",
            "127.0.0.1:8080",
            "Ephemeral",
            "Failed",
            "remote bind denied",
        ] {
            assert!(
                harness.query_by_label(label).is_some(),
                "expected {label:?} in overlay"
            );
        }
        assert!(harness.query_by_label("2 active forwards").is_none());
        assert!(harness.query_by_label("1 active forward").is_some());
    }

    fn oversized_forward_profile_configuration() -> (Configuration, String) {
        let forwards = (1..=129)
            .map(|port| {
                festerm_config::SshPortForwardConfiguration::new(
                    ConfigPortForwardDirection::Remote,
                    "127.0.0.1",
                    port,
                    "127.0.0.1",
                    9000,
                )
                .unwrap()
            })
            .collect();
        let ssh = Profile::ssh(
            "forwarded",
            "127.0.0.1",
            9,
            "fixture",
            "xterm-256color",
            80,
            24,
        )
        .unwrap()
        .as_ssh()
        .unwrap()
        .clone()
        .with_port_forwards(forwards)
        .unwrap();
        let profile = Profile::Ssh(ssh);
        let id = profile.identifier().to_owned();
        let configuration = Configuration::new(vec![profile]).unwrap();
        (configuration, id)
    }

    #[test]
    fn credential_free_saved_profile_forward_inventory_refusal_is_visible() {
        let (configuration, id) = oversized_forward_profile_configuration();
        assert!(configuration
            .profile(&id)
            .unwrap()
            .as_ssh()
            .unwrap()
            .credential_reference()
            .is_none());
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let prior_tab = app.state.active();
        app.start_configured_ssh_profile(id.clone(), &egui::Context::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run_steps(3);
        assert!(harness.query_by_label(
            "This saved SSH profile has more than 128 port-forward mappings; reduce them before launching."
        ).is_some(), "credential-free profile refusal must be visible");
        assert_eq!(harness.state().state.active(), prior_tab);
        assert_eq!(
            harness
                .state()
                .state
                .configuration()
                .profile(&id)
                .unwrap()
                .as_ssh()
                .unwrap()
                .port_forwards()
                .len(),
            129
        );
    }

    #[test]
    fn stored_password_profile_forward_inventory_limit_is_visible_and_preserves_configuration() {
        let (configuration, id) = oversized_forward_profile_configuration();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let prior_tab = app.state.active();
        app.start_stored_password_profile(id.clone(), &egui::Context::default());
        assert_eq!(app.secure_storage_feedback, Some(
            "This saved SSH profile has more than 128 port-forward mappings; reduce them before launching.",
        ));
        assert_eq!(app.state.active(), prior_tab);
        assert_eq!(
            app.state
                .configuration()
                .profile(&id)
                .unwrap()
                .as_ssh()
                .unwrap()
                .port_forwards()
                .len(),
            129
        );
    }

    #[test]
    fn port_forward_manager_inventory_refusal_is_visible_and_preserves_the_draft() {
        let context = egui::Context::default();
        let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([]);
        session.set_add_port_forward_error(festerm_ssh::SshPortForwardRequestError::InventoryFull);
        app.open_port_forward_manager(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        {
            let manager = harness
                .state_mut()
                .overlays
                .port_forward_manager
                .as_mut()
                .unwrap();
            manager.draft.bind_port = "15432".to_owned();
            manager.draft.destination_host = "db.internal".to_owned();
            manager.draft.destination_port = "5432".to_owned();
        }
        harness.run();
        harness.get_by_label("Add live forward").click();
        harness.run();
        let message = festerm_ssh::SshPortForwardRequestError::InventoryFull.to_string();
        assert!(harness.query_by_label(&message).is_some());
        let manager = harness
            .state()
            .overlays
            .port_forward_manager
            .as_ref()
            .unwrap();
        assert_eq!(manager.draft.bind_port, "15432");
        assert_eq!(manager.draft.destination_host, "db.internal");
        assert_eq!(manager.draft.destination_port, "5432");
        assert_eq!(
            session.operations(),
            vec![crate::session_controller::fake::FakeSshOperation::Query]
        );
    }

    #[test]
    fn port_forward_row_widget_identity_survives_removing_an_earlier_mapping() {
        let context = egui::Context::default();
        let rows = sample_port_forwards();
        let render = |rows: &[SshPortForwardRuntime]| {
            let mut ids = Vec::new();
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                for forward in rows {
                    FesTermApp::with_port_forward_row(ui, forward, |ui| {
                        ids.push(ui.button("Remove").id);
                    });
                }
            });
            output.textures_delta.clear();
            ids
        };
        let before = render(&rows);
        let after = render(&rows[1..]);
        assert_eq!(&before[1..], after.as_slice());
    }

    #[test]
    fn port_forward_manager_submit_dispatches_an_add_request() {
        let context = egui::Context::default();
        let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([]);
        app.open_port_forward_manager(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        {
            let manager = harness
                .state_mut()
                .overlays
                .port_forward_manager
                .as_mut()
                .expect("overlay should stay open");
            manager.draft.bind_port = "15432".to_owned();
            manager.draft.destination_host = "db.internal".to_owned();
            manager.draft.destination_port = "5432".to_owned();
        }
        harness.run();
        harness.get_by_label("Add live forward").click();
        harness.run();

        assert_eq!(
            session.operations(),
            vec![
                crate::session_controller::fake::FakeSshOperation::Query,
                crate::session_controller::fake::FakeSshOperation::Add {
                    direction: SshPortForwardDirection::Local,
                    bind_host: "127.0.0.1".to_owned(),
                    bind_port: 15432,
                    destination_host: "db.internal".to_owned(),
                    destination_port: 5432,
                },
            ]
        );
    }

    #[test]
    fn port_forward_manager_remove_dispatches_a_remove_request() {
        let context = egui::Context::default();
        let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([
            festerm_session::SessionEvent::PortForwardsUpdated(vec![
                sample_port_forwards()[0].clone()
            ]),
        ]);
        app.open_port_forward_manager(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(run_frame, app);
        harness.run();
        harness
            .get_by_label("Remove forward 127.0.0.1:15432")
            .click();
        harness.run();

        assert_eq!(
            session.operations(),
            vec![
                crate::session_controller::fake::FakeSshOperation::Query,
                crate::session_controller::fake::FakeSshOperation::Remove {
                    direction: SshPortForwardDirection::Local,
                    bind_host: "127.0.0.1".to_owned(),
                    bind_port: 15432,
                },
            ]
        );
    }

    #[test]
    fn port_forward_manager_shortcut_and_palette_entry_open_the_overlay() {
        let context = egui::Context::default();
        let (app, _tab, _session) = FesTermApp::for_test_with_fake_ssh_session([]);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.key_press_modifiers(
            ApplicationShortcut::PortForwardManager.chord().unwrap().0,
            ApplicationShortcut::PortForwardManager.chord().unwrap().1,
        );
        harness.run();
        assert!(harness.query_by_label("Port Forward Manager").is_some());

        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label("Port Forward Manager").is_none());

        let items = harness.state().palette_items();
        assert!(items
            .iter()
            .any(|item| item.label == "Manage Port Forwards…"));
        harness.state_mut().dispatch_palette_selection(16, &context);
        harness.run();
        assert!(harness.query_by_label("Port Forward Manager").is_some());
    }

    #[test]
    fn port_forward_manager_is_gated_to_live_ssh_tabs_only() {
        let context = egui::Context::default();
        let (app, _tab) = FesTermApp::for_test_with_live_session(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        let items = harness.state().palette_items();
        assert!(
            items
                .iter()
                .all(|item| item.label != "Manage Port Forwards…"),
            "non-SSH tabs must not advertise the port-forward manager"
        );
        harness.key_press_modifiers(
            ApplicationShortcut::PortForwardManager.chord().unwrap().0,
            ApplicationShortcut::PortForwardManager.chord().unwrap().1,
        );
        harness.run();
        assert!(harness.query_by_label("Port Forward Manager").is_none());
    }

    #[test]
    fn disconnecting_clears_the_port_forward_manager_list() {
        let context = egui::Context::default();
        let (mut app, _tab, session) = FesTermApp::for_test_with_fake_ssh_session([
            festerm_session::SessionEvent::PortForwardsUpdated(sample_port_forwards()),
        ]);
        app.open_port_forward_manager(&context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(run_frame, app);
        harness.run();
        assert!(harness.query_by_label("127.0.0.1:15432").is_some());

        session.push_event(festerm_session::SessionEvent::Lifecycle(
            festerm_session::SessionLifecycle::Disconnected(festerm_session::SessionError::new(
                festerm_session::SessionErrorKind::Spawn,
                "network lost",
            )),
        ));
        harness.run();

        assert!(harness.query_by_label("127.0.0.1:15432").is_none());
        assert!(harness
            .query_by_label(
                "Port forwarding is available only while this SSH session is connected."
            )
            .is_some());
    }

    #[test]
    fn focus_mode_is_explicit_terminal_only_and_escape_does_not_exit() {
        let context = egui::Context::default();
        let (app, tab) = FesTermApp::for_test_with_live_session(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.state_mut().dispatch_palette_selection(6, &context);
        harness.step();
        assert!(harness.state().focus_mode);
        assert_eq!(harness.state().state.active(), tab);
        assert!(harness.query_by_label("Local Shell chip").is_none());
        assert!(harness.query_by_label_contains("Focus Mode ·").is_some());

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(harness.state().focus_mode, "Escape belongs to the terminal");

        harness.state_mut().dispatch_palette_selection(6, &context);
        harness.step();
        assert!(!harness.state().focus_mode);
        assert!(harness.query_by_label("Local Shell chip").is_some());

        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenLauncher, &context);
        harness.state_mut().focus_mode = true;
        harness.step();
        assert!(!harness.state().focus_mode);
    }

    #[test]
    fn chip_marks_only_a_background_session_with_unread_output() {
        let context = egui::Context::default();
        let (mut app, first) = FesTermApp::for_test_with_live_session(&context);
        app.state.dispatch(AppCommand::StartLocalSession, &context);
        let second = app.state.active();

        if let Some(session) = app.state.session_tab_mut(first) {
            session.has_new_output_since_active = true;
        }
        if let Some(session) = app.state.session_tab_mut(second) {
            session.has_new_output_since_active = true;
        }
        let (chips, active_chip) = app.chip_view_models();
        let first_chip = chips
            .iter()
            .find(|chip| chip.id != active_chip)
            .expect("expected a background chip");
        let second_chip = chips
            .iter()
            .find(|chip| chip.id == active_chip)
            .expect("expected the active chip");
        assert!(
            first_chip.has_unread_output,
            "a flagged background tab must show its unread marker"
        );
        assert!(
            !second_chip.has_unread_output,
            "the active tab's own chip must never show unread output"
        );
        app.state.dispatch(AppCommand::ActivateTab(first), &context);
        let (chips, _) = app.chip_view_models();
        assert!(chips
            .iter()
            .find(|chip| chip.id == ChipId(first.chip_id()))
            .is_some_and(|chip| !chip.has_unread_output));
    }

    fn background_efficiency_fixture(
        session_count: usize,
        context: &egui::Context,
    ) -> (
        FesTermApp,
        Vec<(TabId, crate::session_controller::fake::FakeSshSession)>,
    ) {
        assert!(session_count > 0);
        let (mut app, first, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        let mut sessions = vec![(first, transport)];
        for _ in 1..session_count {
            app.state.dispatch(AppCommand::OpenLauncher, context);
            let transport = crate::session_controller::fake::FakeSshSession::new([]);
            let tab = app.state.replace_active_with_test_ssh_session(
                transport.clone(),
                "controlled",
                "background.example.test",
                22,
            );
            sessions.push((tab, transport));
        }
        for (index, (tab, _)) in sessions.iter().enumerate() {
            app.state.dispatch(
                AppCommand::RenameTab(*tab, format!("synthetic-{index}")),
                context,
            );
        }
        (app, sessions)
    }

    #[test]
    fn frame_keyboard_reads_do_not_snapshot_settings_for_one_or_six_sessions() {
        use festerm_config::{KeyboardAction, KeyboardBindings, KeyboardOverride};
        use festerm_session::SessionEvent;

        for session_count in [1, 6] {
            let context = egui::Context::default();
            let (mut app, sessions) = background_efficiency_fixture(session_count, &context);
            let active = app.state.active();
            let bindings = KeyboardBindings(
                KeyboardAction::ALL
                    .into_iter()
                    .map(|action| KeyboardOverride {
                        action,
                        chord: action.default_chord(cfg!(target_os = "macos")).to_owned(),
                    })
                    .collect(),
            );
            app.adopt_broadcast_configuration(
                Configuration::empty()
                    .with_interface_settings(
                        InterfaceSettings::DEFAULT
                            .with_keyboard_bindings(bindings)
                            .with_default_sftp_local_directory(Some(
                                "synthetic-sftp-directory".to_owned(),
                            )),
                    )
                    .unwrap(),
            );
            for frame in 0..20 {
                for (index, (_, transport)) in sessions.iter().enumerate() {
                    transport.push_event(SessionEvent::Output(
                        format!("\x1b[Hsession-{index}-{frame:02}\x1b[K\x1b[6n").into_bytes(),
                    ));
                }
                let frozen = Instant::now();
                let mut output = context.run_ui(Default::default(), |ui| {
                    app.pump_all_sessions_with_clock(
                        ui.ctx(),
                        crate::session_controller::GLOBAL_INGEST_TIME_BUDGET,
                        || frozen,
                    );
                    app.handle_shortcuts(ui.ctx());
                    app.update_native_menu();
                    let (chips, active_chip) = app.chip_view_models();
                    assert_eq!(chips.len(), session_count);
                    assert_eq!(active_chip, ChipId(active.chip_id()));
                    for (index, chip) in chips.iter().enumerate() {
                        assert_eq!(chip.primary, format!("synthetic-{index}"));
                        assert_eq!(chip.quick_switch_number, Some((index + 1) as u8));
                        assert_eq!(chip.has_unread_output, chip.id != active_chip);
                        assert_eq!(chip.status, ChipStatus::Connected);
                    }
                });
                output.textures_delta.clear();
                for (index, (tab, transport)) in sessions.iter().enumerate() {
                    let session = app.state.session_tab(*tab).unwrap();
                    assert!(session
                        .terminal
                        .row_text(0)
                        .unwrap()
                        .starts_with(&format!("session-{index}-{frame:02}")));
                    assert_eq!(transport.sent().len(), frame + 1);
                    assert_eq!(transport.sent().last().unwrap(), b"\x1b[1;13R");
                }
            }
            assert_eq!(
                app.palette_items()
                    .iter()
                    .filter(|item| item.is_tab)
                    .count(),
                session_count
            );
            assert_eq!(app.native_menu_shortcut_build_count.get(), 1);
            assert_eq!(
                app.state.interface_settings_snapshot_count(),
                0,
                "frame reads must not copy all bindings and unrelated settings"
            );
            assert_eq!(app.state.active(), active);
            let persisted = app.state.interface_settings();
            assert_eq!(app.state.interface_settings_snapshot_count(), 1);
            assert_eq!(persisted.keyboard_bindings(), app.state.keyboard_bindings());
            assert_eq!(
                persisted.default_sftp_local_directory(),
                Some(std::path::Path::new("synthetic-sftp-directory"))
            );
        }
    }

    #[test]
    fn frame_keyboard_reads_preserve_hidden_session_bounded_output_and_lifecycle() {
        use festerm_session::{SessionEvent, SessionLifecycle};
        use festerm_ui_egui::EncodedInputSink;

        let context = egui::Context::default();
        let (mut app, sessions) = background_efficiency_fixture(6, &context);
        let active = app.state.active();
        app.state
            .session_tab_mut(active)
            .unwrap()
            .controller
            .record_encoded_input(b"synthetic-foreground-input");
        for (_, transport) in &sessions {
            for _ in 0..crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE + 1 {
                transport.push_event(SessionEvent::Output(b"x".to_vec()));
            }
            transport.push_event(SessionEvent::Lifecycle(SessionLifecycle::Stopped));
        }
        let mut output = context.run_ui(Default::default(), |ui| app.pump_all_sessions(ui.ctx()));
        output.textures_delta.clear();
        for _ in 0..8 {
            app.pump_all_sessions(&context);
        }
        for (tab, transport) in &sessions {
            let session = app.state.session_tab(*tab).unwrap();
            assert_eq!(
                session.controller.lifecycle(),
                Some(SessionLifecycle::Stopped)
            );
            assert_eq!(
                session.terminal.row_text(0).unwrap().trim_end().len(),
                crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE + 1
            );
            assert_eq!(session.has_new_output_since_active, *tab != active);
            assert!(!session.accepts_typed_input());
            assert_eq!(
                transport.sent().concat(),
                if *tab == active {
                    b"synthetic-foreground-input".as_slice()
                } else {
                    &[]
                }
            );
        }
    }

    #[test]
    fn global_ingest_budget_rotates_busy_sessions_between_updates() {
        use festerm_session::SessionEvent;

        let context = egui::Context::default();
        let (mut app, sessions) = background_efficiency_fixture(2, &context);
        for (_, transport) in &sessions {
            for _ in 0..crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE + 1 {
                transport.push_event(SessionEvent::Output(b"x".to_vec()));
            }
        }

        let first = Instant::now();
        let first_tick = Cell::new(0_u64);
        app.pump_all_sessions_with_clock(&context, Duration::from_millis(2), || {
            let tick = first_tick.get();
            first_tick.set(tick + 1);
            first + Duration::from_millis(tick)
        });
        assert_eq!(
            app.state
                .session_tab(sessions[0].0)
                .unwrap()
                .controller
                .resize_probe()
                .observed_output_bytes(),
            crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE as u64
        );
        assert_eq!(
            app.state
                .session_tab(sessions[1].0)
                .unwrap()
                .controller
                .resize_probe()
                .observed_output_bytes(),
            0
        );

        let second = Instant::now();
        let second_tick = Cell::new(0_u64);
        app.pump_all_sessions_with_clock(&context, Duration::from_millis(2), || {
            let tick = second_tick.get();
            second_tick.set(tick + 1);
            second + Duration::from_millis(tick)
        });
        for (tab, _) in &sessions {
            assert_eq!(
                app.state
                    .session_tab(*tab)
                    .unwrap()
                    .controller
                    .resize_probe()
                    .observed_output_bytes(),
                crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE as u64
            );
        }
    }

    #[test]
    fn multiline_paste_confirms_while_the_ingest_budget_defers_its_target_output() {
        use festerm_session::SessionEvent;

        fn settle(app: &mut FesTermApp, context: &egui::Context) {
            let frozen = Instant::now();
            app.pump_all_sessions_with_clock(context, Duration::from_millis(2), || frozen);
        }
        fn expire_after_one_slice(app: &mut FesTermApp, context: &egui::Context) {
            let start = Instant::now();
            let tick = Cell::new(0_u64);
            app.pump_all_sessions_with_clock(context, Duration::from_millis(2), || {
                let current = tick.get();
                tick.set(current + 1);
                start + Duration::from_millis(current)
            });
        }
        fn bracketed(app: &FesTermApp, tab: TabId) -> bool {
            app.state
                .session_tab(tab)
                .unwrap()
                .terminal
                .modes()
                .bracketed_paste()
        }

        // A busy session exhausts the shared budget before the target's
        // queued mode change is parsed.
        let context = egui::Context::default();
        let (mut app, sessions) = background_efficiency_fixture(2, &context);
        let (target, transport) = sessions[1].clone();
        assert_eq!(app.state.active(), target);
        transport.push_event(SessionEvent::Output(b"\x1b[?2004h".to_vec()));
        settle(&mut app, &context);
        assert!(bracketed(&app, target));
        for _ in 0..crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE {
            sessions[0]
                .1
                .push_event(SessionEvent::Output(b"x".to_vec()));
        }
        transport.push_event(SessionEvent::Output(b"\x1b[?2004l".to_vec()));
        expire_after_one_slice(&mut app, &context);
        assert!(bracketed(&app, target), "the mode change stays deferred");
        app.handle_paste_request(target, "one\ntwo".to_owned(), None, &context);
        assert!(app.overlays.pending_paste.as_ref().unwrap().deferred_output);
        assert!(transport.sent().is_empty());
        app.cancel_paste_confirmation();

        // The target's own slice can also stop before its mode change.
        let (mut app, sessions) = background_efficiency_fixture(1, &context);
        let (target, transport) = sessions[0].clone();
        transport.push_event(SessionEvent::Output(b"\x1b[?2004h".to_vec()));
        settle(&mut app, &context);
        for _ in 0..crate::session_controller::MAX_SESSION_EVENTS_PER_SLICE {
            transport.push_event(SessionEvent::Output(b"x".to_vec()));
        }
        transport.push_event(SessionEvent::Output(b"\x1b[?2004l".to_vec()));
        expire_after_one_slice(&mut app, &context);
        assert!(bracketed(&app, target), "the mode change stays deferred");
        app.handle_paste_request(target, "one\ntwo".to_owned(), None, &context);
        assert!(app.overlays.pending_paste.is_some());
        assert!(transport.sent().is_empty());
        app.cancel_paste_confirmation();

        // Once the target drains, its current mode decides again.
        transport.push_event(SessionEvent::Output(b"\x1b[?2004h".to_vec()));
        settle(&mut app, &context);
        assert!(bracketed(&app, target));
        app.handle_paste_request(target, "one\ntwo".to_owned(), None, &context);
        assert!(app.overlays.pending_paste.is_none());
        assert_eq!(
            transport.sent(),
            vec![b"\x1b[200~one\ntwo\x1b[201~".to_vec()]
        );
    }

    #[test]
    fn frame_keyboard_reads_apply_live_and_broadcast_binding_changes() {
        use festerm_config::KeyboardBindings;

        let context = egui::Context::default();
        let (mut app, sessions) = background_efficiency_fixture(2, &context);
        let first_action = crate::keyboard::QUICK_ACTIONS[0];
        let mut bindings = KeyboardBindings::default();
        bindings.set(first_action, Some("Primary+Shift+1".to_owned()));
        app.state
            .dispatch(AppCommand::SetKeyboardBindings(bindings.clone()), &context);
        assert_eq!(app.chip_view_models().0[0].quick_switch_number, None);
        app.state.dispatch(
            AppCommand::SetKeyboardBindings(KeyboardBindings::default()),
            &context,
        );
        assert_eq!(app.chip_view_models().0[0].quick_switch_number, Some(1));
        app.adopt_broadcast_configuration(
            Configuration::empty()
                .with_interface_settings(
                    InterfaceSettings::DEFAULT.with_keyboard_bindings(bindings.clone()),
                )
                .unwrap(),
        );
        assert_eq!(app.chip_view_models().0[0].quick_switch_number, None);
        let (modifiers, key) = crate::keyboard::chord("Primary+Shift+1").unwrap();
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![keyboard_event(key, modifiers)],
                ..Default::default()
            },
            |ui| app.handle_shortcuts(ui.ctx()),
        );
        output.textures_delta.clear();
        assert_eq!(app.state.active(), sessions[0].0);
        assert!(sessions
            .iter()
            .all(|(_, transport)| transport.sent().is_empty()));
        assert_eq!(app.state.keyboard_bindings(), &bindings);
        assert_eq!(app.state.interface_settings_snapshot_count(), 0);
    }

    #[test]
    fn modest_background_session_output_sets_the_new_output_flag_via_real_pump() {
        // Regression test for a bug where `pump_all_sessions` gated `has_new_output_since_active`
        // on `SessionController::pump_events`'s own `bool` return value -
        // which only reports whether the bounded per-frame drain hit
        // `MAX_SESSION_EVENTS_PER_SLICE` (a backpressure signal), not "did
        // output arrive". A real local shell's startup banner/prompt is a
        // few dozen bytes across a handful of events - nowhere near that
        // cap - so the flag was essentially never set for ordinary output.
        // Inject output only after the session is in the background, then
        // exercise the real controller and `pump_all_sessions` path rather
        // than racing a shell's startup prompt or manually setting the flag.
        let context = egui::Context::default();
        let (mut app, first, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        app.state.dispatch(AppCommand::OpenLauncher, &context);
        let second_transport = crate::session_controller::fake::FakeSshSession::new([]);
        let second = app.state.replace_active_with_test_ssh_session(
            second_transport,
            "second-user",
            "second.example.test",
            22,
        );
        assert_eq!(app.state.active(), second, "the new session must be active");

        transport.push_event(festerm_session::SessionEvent::Output(
            b"modest background output".to_vec(),
        ));
        app.pump_all_sessions(&context);
        let (chips, _) = app.chip_view_models();
        assert!(
            chips
                .iter()
                .find(|chip| chip.id == ChipId(first.chip_id()))
                .is_some_and(|chip| chip.has_unread_output),
            "a background tab's modest output must set the unread flag"
        );
    }

    #[test]
    fn drained_terminal_output_does_not_request_a_redundant_frame() {
        let context = egui::Context::default();
        let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        for _ in 0..4 {
            let mut output =
                context.run_ui(Default::default(), |ui| app.pump_all_sessions(ui.ctx()));
            output.textures_delta.clear();
        }
        transport.push_event(festerm_session::SessionEvent::Output(
            b"current frame".to_vec(),
        ));
        let mut output = context.run_ui(Default::default(), |ui| {
            app.pump_all_sessions(ui.ctx());
            assert!(app
                .state
                .session_tab(tab)
                .unwrap()
                .terminal
                .row_text(0)
                .unwrap()
                .starts_with("current frame"));
        });
        output.textures_delta.clear();
        assert!(!output.viewport_output[&egui::ViewportId::ROOT]
            .repaint_delay
            .is_zero());

        for _ in 0..10_000 {
            transport.push_event(festerm_session::SessionEvent::Output(b"x".to_vec()));
        }
        let mut output = context.run_ui(Default::default(), |ui| app.pump_all_sessions(ui.ctx()));
        output.textures_delta.clear();
        assert!(
            output.viewport_output[&egui::ViewportId::ROOT]
                .repaint_delay
                .is_zero(),
            "a bounded drain must schedule the remaining events"
        );
    }

    #[test]
    fn pending_terminal_resize_rearms_an_early_frame() {
        use festerm_ui_egui::EncodedInputSink;

        let context = egui::Context::default();
        let (mut app, tab, _) = FesTermApp::for_test_with_fake_ssh_session([]);
        for _ in 0..4 {
            let mut output =
                context.run_ui(Default::default(), |ui| app.pump_all_sessions(ui.ctx()));
            output.textures_delta.clear();
        }
        let controller = &mut app.state.session_tab_mut(tab).unwrap().controller;
        controller.record_terminal_resize(festerm_core::Dimensions::new(80, 24).unwrap());
        controller.record_terminal_resize(festerm_core::Dimensions::new(81, 24).unwrap());
        let mut output = context.run_ui(Default::default(), |ui| app.pump_all_sessions(ui.ctx()));
        output.textures_delta.clear();
        let controller = &app.state.session_tab(tab).unwrap().controller;
        if controller.next_resize_repaint_delay().is_some() {
            assert!(
                output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
                    <= festerm_ui_egui::TERMINAL_RESIZE_DEBOUNCE
            );
        } else {
            assert_eq!(controller.resize_probe().generations().len(), 2);
        }
    }

    #[test]
    fn command_palette_omits_more_actions_entries() {
        let context = egui::Context::default();
        let (app, _tab) = FesTermApp::for_test_with_live_session(&context);
        let items = app.palette_items();
        assert!(
            !items.iter().any(|item| matches!(
                item.label.as_str(),
                "New File"
                    | "Open File…"
                    | "New JavaScript Workflow"
                    | "Open JavaScript Workflow Source…"
                    | "About fesTerm"
                    | "Show Session Inspector"
                    | "Hide Session Inspector"
            )),
            "More actions entries must not be duplicated in the command palette"
        );
    }

    #[test]
    fn command_palette_omits_open_markdown_file() {
        let app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let items = app.palette_items();
        assert!(!items.iter().any(|item| item.label == "Open File…"));
    }

    #[test]
    fn closed_palette_skips_builds_until_open_and_uses_current_state() {
        let context = egui::Context::default();
        let (app, _tab) = FesTermApp::for_test_with_live_session(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);

        harness.run();
        harness.run();
        assert_eq!(
            harness.state().palette_build_count.get(),
            0,
            "closed palettes must not rebuild their item list every frame"
        );

        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &context);
        harness.run();
        assert_eq!(
            harness.state().palette_build_count.get(),
            0,
            "state changes while the palette is closed must stay lazy"
        );

        harness.state_mut().palette.open();
        harness.run();
        assert!(
            harness.state().palette_build_count.get() >= 1,
            "opening the palette should build its items on demand"
        );
        let built_before_probe = harness.state().palette_build_count.get();
        let items = harness.state().palette_items();
        assert!(
            items.iter().any(|item| item.label == "Close Settings"),
            "opening the palette must reflect the latest app state"
        );
        assert_eq!(
            harness.state().palette_build_count.get(),
            built_before_probe + 1,
            "the explicit test probe should be the only extra palette build"
        );
    }

    #[test]
    fn native_menu_shortcuts_rebuild_only_when_their_context_changes() {
        let context = egui::Context::default();
        let (app, _tab) = FesTermApp::for_test_with_live_session(&context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);

        harness.run();
        harness.run();
        assert_eq!(harness.state().native_menu_shortcut_build_count.get(), 1);

        harness.run();
        assert_eq!(
            harness.state().native_menu_shortcut_build_count.get(),
            1,
            "unchanged frames must reuse the cached native shortcut list"
        );

        harness.state_mut().palette.open();
        harness.run();
        assert_eq!(harness.state().native_menu_shortcut_build_count.get(), 2);

        harness.run();
        assert_eq!(
            harness.state().native_menu_shortcut_build_count.get(),
            2,
            "keeping the same menu context should not rebuild shortcuts again"
        );

        harness.state_mut().palette.close();
        harness.run();
        assert_eq!(harness.state().native_menu_shortcut_build_count.get(), 3);

        let bindings = festerm_config::KeyboardBindings(vec![festerm_config::KeyboardOverride {
            action: festerm_config::KeyboardAction::ToggleFocusMode,
            chord: "Primary+Shift+G".to_owned(),
        }]);
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::SetKeyboardBindings(bindings), &context);
        harness.run();
        assert_eq!(
            harness.state().native_menu_shortcut_build_count.get(),
            4,
            "binding changes must invalidate the cached native shortcut list"
        );
    }

    #[test]
    fn the_markdown_picker_chord_works_from_a_non_terminal_surface() {
        let mut harness = harness();
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));

        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        harness.run();

        assert!(
            harness.state().overlays.markdown_file_picker.is_some(),
            "the document-open chord should still work where no terminal owns it"
        );
    }

    /// On Windows/Linux the picker's chord is literally `^O`, which nano
    /// binds to "Write Out". Swallowing it would turn a save into a file
    /// dialog and lose the user's edits, so a focused terminal keeps it.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_focused_terminal_keeps_plain_control_o_for_the_program_inside_it() {
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        assert!(
            matches!(
                harness.state().state.active_tab().content,
                TabContent::Session(_)
            ),
            "this test needs a terminal session focused"
        );

        // How the platform actually reports a held Ctrl on Windows/Linux:
        // egui sets `command` alongside `ctrl`, and it is precisely that
        // overlap which makes `^O` collide with the app's `Cmd/Ctrl+O`
        // binding. Pressing `Modifiers::CTRL` alone would never match the
        // binding and so would pass no matter what this test is guarding.
        let control_o = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        harness.key_press_modifiers(control_o, egui::Key::O);
        harness.run();

        assert!(
            harness.state().overlays.markdown_file_picker.is_none(),
            "Ctrl+O was taken from the terminal, so nano's Write Out would be swallowed"
        );
    }

    /// The macOS chord is `Cmd+O`, which never reaches the terminal, so it
    /// stays available on every surface including a live session.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_macos_markdown_picker_chord_survives_a_focused_terminal() {
        let mut harness = harness();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.step();

        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        harness.run();

        assert!(harness.state().overlays.markdown_file_picker.is_some());
    }

    #[test]
    fn a_picked_file_lands_in_the_surface_that_can_actually_show_it() {
        assert!(matches!(
            picked_file_command(std::path::PathBuf::from("/tmp/notes.md"), None),
            AppCommand::OpenLocalMarkdownFile { .. }
        ));
        assert!(
            matches!(
                picked_file_command(std::path::PathBuf::from("/tmp/README.MARKDOWN"), None),
                AppCommand::OpenLocalMarkdownFile { .. }
            ),
            "an extension is a spelling, not a case"
        );
        assert!(
            matches!(
                picked_file_command(std::path::PathBuf::from("/tmp/relay.toml"), None),
                AppCommand::OpenTextEditor { .. }
            ),
            "a file the viewer cannot render opens in the editor instead"
        );
    }

    #[test]
    fn more_actions_open_markdown_file_opens_the_local_file_picker() {
        let mut harness = harness();
        harness.run();

        harness.get_by_label("More actions").click();
        harness.run();
        harness.get_by_label("Open File…").click();
        harness.run();

        assert!(harness.state().overlays.markdown_file_picker.is_some());
        harness.get_by_label("Open File");
    }

    #[test]
    fn new_file_actions_create_separate_empty_unsaved_documents() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.dispatch_chrome_actions(vec![ChromeAction::NewTextDocument], &context);
        let first = app.state.active_document().expect("first editor document");
        {
            let documents = app.state.documents().clone();
            let registry = documents.borrow();
            let document = registry.get(first).unwrap();
            assert_eq!(document.origin().file_name(), "Untitled-1.txt");
            assert_eq!(document.origin().qualified_label(), "New unsaved file");
            assert_eq!(document.text().text(), "");
            assert!(document.text().is_dirty());
            assert_eq!(
                document.status().auto_save(),
                festerm_document::AutoSaveControl::Unavailable
            );
        }

        app.dispatch_chrome_actions(vec![ChromeAction::NewTextDocument], &context);
        let second = app.state.active_document().expect("second editor document");
        assert_ne!(first, second);
        {
            let documents = app.state.documents().clone();
            let registry = documents.borrow();
            assert_eq!(
                registry.get(second).unwrap().origin().file_name(),
                "Untitled-2.txt"
            );
        }

        app.state.dispatch(AppCommand::SaveTextDocument, &context);
        assert!(
            app.state.take_save_as_request(),
            "the first save of a new file must choose a destination"
        );
    }

    #[test]
    fn saved_sftp_profile_launches_its_configured_surface_mode() {
        let context = egui::Context::default();
        for (gui_mode, expected_gui_surface) in [(true, true), (false, false)] {
            let configuration = Configuration::new(vec![festerm_config::Profile::sftp(
                "files",
                "sftp.example.test",
                22,
                "deploy",
                gui_mode,
            )
            .unwrap()])
            .unwrap();
            let mut app = FesTermApp::for_test_with_configuration(configuration);

            app.start_configured_sftp_profile("files".to_owned(), &context);

            assert_eq!(
                app.state.tabs().iter().any(|tab| matches!(
                    tab.content,
                    TabContent::SftpFileManagerAuthenticationRequired(_)
                )),
                expected_gui_surface
            );
        }
    }

    /// A Markdown viewer tab. Local Markdown opens in the editor now
    /// (ADR 0034 §4), so a viewer is a remote snapshot.
    fn open_remote_markdown_viewer(app: &mut FesTermApp, context: &egui::Context) {
        let source = festerm_markdown::RemoteMarkdownSource::new(
            "sftp.example.test",
            22,
            festerm_markdown::RemoteSourceOwner::username("deploy").unwrap(),
            "SHA256:abc123",
            "/srv/docs/readme.md",
            1,
        )
        .expect("valid remote source fields");
        app.state.dispatch(
            AppCommand::OpenRemoteMarkdownSnapshot {
                source,
                display_path: "/srv/docs/readme.md".to_owned(),
                content: b"# Readme\n".to_vec(),
            },
            context,
        );
    }

    #[test]
    fn markdown_viewer_palette_items_follow_the_active_viewer() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        open_remote_markdown_viewer(&mut app, &context);

        let items = app.palette_items();
        assert!(items.iter().any(|item| item.label == "Reload Markdown"));
        assert!(items
            .iter()
            .any(|item| item.label == "Toggle Preview/Source"));
        assert!(items.iter().any(|item| item.label == "Find in Markdown…"));
        assert!(items
            .iter()
            .any(|item| item.label == "Toggle Markdown Outline"));
    }

    /// A fresh picker starts at the user's home directory (not `/`), and a
    /// later one resumes where the previous one was left.
    #[test]
    fn the_markdown_file_picker_starts_at_home_and_then_resumes_the_last_directory() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        assert_eq!(
            app.markdown_file_picker_start_directory(),
            local_home_directory()
        );

        let remembered = std::env::temp_dir();
        app.overlays.markdown_file_picker_directory = Some(remembered.clone());
        assert_eq!(app.markdown_file_picker_start_directory(), remembered);

        // A directory that has since been deleted must not strand the picker
        // somewhere it cannot list.
        app.overlays.markdown_file_picker_directory =
            Some(remembered.join("festerm-directory-that-does-not-exist"));
        assert_eq!(
            app.markdown_file_picker_start_directory(),
            local_home_directory()
        );
    }

    /// `Ctrl+O` from inside a Markdown viewer retargets that viewer; from any
    /// other surface it opens a new tab.
    #[test]
    fn the_markdown_file_picker_targets_the_active_viewer_only_from_a_viewer() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.open_markdown_file_picker(&context);
        assert_eq!(app.overlays.markdown_file_picker_replaces, None);
        app.close_markdown_file_picker(&context);

        open_remote_markdown_viewer(&mut app, &context);
        let viewer = app.state.active();

        app.open_markdown_file_picker(&context);
        assert_eq!(app.overlays.markdown_file_picker_replaces, Some(viewer));

        // Dismissing the picker must not leave the target armed for the next
        // (possibly unrelated) open.
        app.close_markdown_file_picker(&context);
        assert_eq!(app.overlays.markdown_file_picker_replaces, None);
    }

    #[test]
    fn workflow_picker_requires_opt_in_and_does_not_retarget_the_file_picker() {
        let context = egui::Context::default();
        let mut disabled = FesTermApp::for_test_with_configuration(Configuration::empty());
        disabled.open_workflow_file_picker(&context);
        assert!(disabled.overlays.markdown_file_picker.is_none());

        let configuration = Configuration::empty()
            .with_interface_settings(InterfaceSettings::DEFAULT.with_javascript_enabled(true))
            .unwrap();
        let mut enabled = FesTermApp::for_test_with_configuration(configuration);
        enabled.open_workflow_file_picker(&context);
        assert!(enabled.overlays.workflow_file_picker);
        assert!(enabled.overlays.markdown_file_picker.is_some());
        enabled.adopt_broadcast_configuration(Configuration::empty());
        enabled.show_markdown_file_picker(&context, egui::Rect::NOTHING);
        assert!(enabled.overlays.markdown_file_picker.is_none());
        assert!(!enabled.overlays.workflow_file_picker);
        enabled.open_markdown_file_picker(&context);
        assert!(!enabled.overlays.workflow_file_picker);
    }

    #[test]
    fn workflow_editor_picker_never_queues_capture() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("draft.json");
        std::fs::write(&source, crate::tabs::MINIMAL_JAVASCRIPT_WORKFLOW).unwrap();
        let context = egui::Context::default();
        for configuration in [
            Configuration::empty(),
            Configuration::empty()
                .with_interface_settings(InterfaceSettings::DEFAULT.with_javascript_enabled(true))
                .unwrap(),
        ] {
            let mut app = FesTermApp::for_test_with_configuration(configuration);
            app.open_workflow_editor_file_picker(&context);
            assert!(app.overlays.workflow_editor_file_picker);
            app.finish_workflow_editor_file_pick(source.clone(), &context);

            assert!(matches!(
                &app.state.active_tab().content,
                TabContent::TextEditor(editor) if editor.is_workflow_source()
            ));
            assert!(app.take_automation_command().is_none());
        }
    }

    #[test]
    fn ordinary_json_picker_open_does_not_mark_workflow_source() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("ordinary.json");
        std::fs::write(&source, "{}\n").unwrap();
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.finish_markdown_file_pick(source, None, false, &context);

        assert!(matches!(
            &app.state.active_tab().content,
            TabContent::TextEditor(editor) if !editor.is_workflow_source()
        ));
    }

    #[test]
    fn ordinary_open_recognizes_workflow_named_json_without_authoring_picker() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("draft.workflow.json");
        std::fs::write(&source, crate::tabs::MINIMAL_JAVASCRIPT_WORKFLOW).unwrap();
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.finish_markdown_file_pick(source, None, false, &context);

        assert!(matches!(
            &app.state.active_tab().content,
            TabContent::TextEditor(editor) if editor.is_workflow_source()
        ));
        assert!(app.take_automation_command().is_none());
    }

    #[test]
    fn workflow_authoring_commands_are_not_duplicated_in_the_palette() {
        let app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let labels: Vec<_> = app
            .palette_items()
            .into_iter()
            .map(|item| item.label)
            .collect();
        assert!(!labels
            .iter()
            .any(|label| label == "New JavaScript Workflow"));
        assert!(!labels
            .iter()
            .any(|label| label == "Open JavaScript Workflow Source…"));
    }

    #[test]
    fn the_command_palette_offers_new_window_and_only_requests_it() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let items = app.palette_items();
        assert!(items.iter().any(|item| item.label == "New Window"));

        let tabs_before = app.state.tabs().len();
        app.dispatch_palette_selection(23, &context);

        // Window creation belongs to the composition root, so the palette
        // must not have opened a tab or otherwise changed this window.
        assert_eq!(app.state.tabs().len(), tabs_before);
        assert!(app.take_window_open_request());
        assert!(!app.take_window_open_request(), "the request is one-shot");
    }

    /// macOS users reach New Window from the File menu, which travels a
    /// different path than the palette and must request a window rather than
    /// acting on this one.
    #[test]
    fn the_native_menu_new_window_command_requests_a_window() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        let tabs_before = app.state.tabs().len();
        app.dispatch_native_menu_command(
            festerm_macos_window::NativeMenuCommand::NewWindow,
            &context,
        );

        assert_eq!(app.state.tabs().len(), tabs_before);
        assert!(app.take_window_open_request());
    }

    #[test]
    fn host_setup_palette_entry_opens_profiles_on_the_host_setup_panel() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        assert!(app
            .palette_items()
            .iter()
            .any(|item| item.label == "Dev Tunnel: Set up a host…"));

        app.dispatch_palette_selection(30, &context);

        assert!(matches!(
            app.state.active_tab().content,
            TabContent::Profiles
        ));
        assert_eq!(
            app.state.take_pending_profile_create(),
            Some(crate::tabs::NewProfileKind::HostSetup)
        );
    }

    #[test]
    fn viewing_the_host_setup_script_opens_the_embedded_text_read_only() {
        use festerm_host_setup::HostPlatform;
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        for platform in HostPlatform::ALL {
            app.state
                .dispatch(AppCommand::OpenHostSetupScript { platform }, &context);
            // The editor normalises line endings; the scripts are pinned to LF.
            assert_eq!(
                active_document_text(&app),
                platform.script().replace("\r\n", "\n")
            );
            let document = app.state.active_document().unwrap();
            let documents = app.state.documents().clone();
            let registry = documents.borrow();
            let open = registry.get(document).unwrap();
            assert!(open.read_only());
            assert!(matches!(
                open.origin(),
                festerm_document::DocumentOrigin::Untitled(_)
            ));
        }

        let tabs = app.state.tabs().len();
        app.state.dispatch(
            AppCommand::OpenHostSetupScript {
                platform: HostPlatform::Linux,
            },
            &context,
        );
        assert_eq!(app.state.tabs().len(), tabs, "a second view reuses the tab");
    }

    #[test]
    fn the_native_menu_new_file_command_opens_an_untitled_editor() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());

        app.dispatch_native_menu_command(
            festerm_macos_window::NativeMenuCommand::NewTextDocument,
            &context,
        );

        let document = app.state.active_document().expect("new editor document");
        let documents = app.state.documents().clone();
        let registry = documents.borrow();
        assert_eq!(
            registry.get(document).unwrap().origin().file_name(),
            "Untitled-1.txt"
        );
    }

    /// The persisted workspace is still a single tab list (ADR 0032), so a
    /// second window must not overwrite it with its own tabs.
    #[test]
    fn a_secondary_window_does_not_persist_its_workspace() {
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.configuration_reloader =
            crate::configuration_startup::ConfigurationReloader::from_path_for_test(
                std::path::PathBuf::from("/festerm-nonexistent/config.toml"),
            );
        app.role = WindowRole::Secondary;
        app.configuration_status = ConfigurationStartupStatus::Loaded;
        app.state.dispatch(AppCommand::OpenSettings, &context);

        app.save_workspace(Vec::new(), &mut 1);

        // A real save to that unwritable path would have recorded a failure
        // status and queued a broadcast; a skipped save records neither.
        assert!(app.take_configuration_broadcast().is_none());
        assert!(matches!(
            app.configuration_status,
            ConfigurationStartupStatus::Loaded
        ));
    }

    fn secondary_workspace_configuration() -> Configuration {
        use festerm_config::{WorkspaceConfiguration, WorkspaceTab, WorkspaceWindow};

        let workspace = WorkspaceConfiguration::with_windows(
            vec![
                WorkspaceTab::settings("primary-settings").unwrap(),
                WorkspaceTab::ssh_session("primary-ssh", "remote").unwrap(),
            ],
            Some("primary-settings".to_owned()),
            vec![WorkspaceWindow::new(
                vec![
                    WorkspaceTab::launcher("secondary-launcher").unwrap(),
                    WorkspaceTab::profiles("secondary-profiles").unwrap(),
                ],
                Some("secondary-profiles".to_owned()),
                None,
            )],
        )
        .unwrap();
        let profile = Profile::ssh("remote", "example.test", 22, "user", "xterm", 80, 24).unwrap();
        Configuration::new_with_workspace(vec![profile], workspace)
            .unwrap()
            .with_interface_settings(InterfaceSettings::DEFAULT.with_compact_launcher_grid(false))
            .unwrap()
    }

    fn secondary_window_with_workspace(
        context: &egui::Context,
        configuration: &Configuration,
        path: &std::path::Path,
    ) -> FesTermApp {
        FesTermApp::secondary_window(
            context,
            configuration.clone(),
            ConfigurationStartupStatus::Loaded,
            ConfigurationReloader::from_path_for_test(path.to_owned()),
            Ok(Arc::new(MemorySecretStore::new())),
            crate::documents::DocumentRegistry::shared(),
        )
    }

    fn assert_secondary_profile_save_preserves_workspace(
        window: &mut FesTermApp,
        configuration: &Configuration,
        path: &std::path::Path,
    ) {
        let profile = Profile::local("new", "sh", vec![], None).unwrap();
        let expected = configuration.with_profile(profile.clone()).unwrap();
        assert!(window.save_profile(profile));
        assert_eq!(window.state.configuration(), &expected);
        assert_eq!(Configuration::load_from_path(path).unwrap(), expected);
        assert_eq!(expected.workspace(), configuration.workspace());
        assert!(expected.without_profile("remote").is_err());
    }

    #[test]
    fn new_secondary_preserves_workspace_document_on_profile_save() {
        let context = egui::Context::default();
        let fixture = crate::configuration_startup::SessionNameConfigurationFixture::new();
        let configuration = secondary_workspace_configuration();
        configuration.save_to_path(&fixture.path).unwrap();
        let mut window = secondary_window_with_workspace(&context, &configuration, &fixture.path);

        assert_eq!(window.state.configuration(), &configuration);
        assert_eq!(
            window.state.interface_settings(),
            *configuration.interface_settings()
        );
        assert_eq!(window.state.tabs().len(), 1);
        assert!(matches!(
            window.state.active_tab().content,
            TabContent::Launcher
        ));
        assert!(window.take_restored_windows().is_empty());
        assert_secondary_profile_save_preserves_workspace(
            &mut window,
            &configuration,
            &fixture.path,
        );
        assert_eq!(window.state.tabs().len(), 1);
        assert!(matches!(
            window.state.active_tab().content,
            TabContent::Launcher
        ));
    }

    #[test]
    fn restored_secondary_preserves_workspace_document_on_profile_save() {
        let context = egui::Context::default();
        let fixture = crate::configuration_startup::SessionNameConfigurationFixture::new();
        let configuration = secondary_workspace_configuration();
        configuration.save_to_path(&fixture.path).unwrap();
        let mut window = secondary_window_with_workspace(&context, &configuration, &fixture.path);
        let saved_window = &configuration.workspace().unwrap().windows()[0];
        window.restore_window_tabs(&context, saved_window);

        assert_eq!(window.state.configuration(), &configuration);
        assert_eq!(
            window.state.interface_settings(),
            *configuration.interface_settings()
        );
        assert_eq!(window.state.tabs().len(), 2);
        assert!(matches!(
            window.state.tabs()[0].content,
            TabContent::Launcher
        ));
        assert!(matches!(
            window.state.tabs()[1].content,
            TabContent::Profiles
        ));
        assert!(matches!(
            window.state.active_tab().content,
            TabContent::Profiles
        ));
        assert!(window.take_restored_windows().is_empty());
        assert_secondary_profile_save_preserves_workspace(
            &mut window,
            &configuration,
            &fixture.path,
        );
        assert_eq!(window.state.tabs().len(), 2);
        assert!(matches!(
            window.state.active_tab().content,
            TabContent::Profiles
        ));
    }

    #[test]
    fn secondary_workspace_profile_save_preserves_automation_disable() {
        use crate::automation::preferences::Feature;

        for restored in [false, true] {
            for disabled in [Feature::Mcp, Feature::Javascript] {
                let context = egui::Context::default();
                let file = crate::configuration_startup::SessionNameConfigurationFixture::new();
                let configuration = secondary_workspace_configuration();
                let settings = configuration
                    .interface_settings()
                    .clone()
                    .with_mcp_enabled(true)
                    .with_javascript_enabled(true);
                let configuration = configuration.with_interface_settings(settings).unwrap();
                configuration.save_to_path(&file.path).unwrap();
                let mut primary = FesTermApp::for_test_with_configuration(configuration.clone());
                primary.set_reloader_for_test(ConfigurationReloader::from_path_for_test(
                    file.path.clone(),
                ));
                primary.initialize_automation_preferences();
                let (document, status, reloader, secret_store, documents) =
                    primary.shared_application_services();
                let mut secondary = FesTermApp::secondary_window(
                    &context,
                    document.clone(),
                    status,
                    reloader,
                    secret_store,
                    documents,
                );
                if restored {
                    secondary
                        .restore_window_tabs(&context, &document.workspace().unwrap().windows()[0]);
                }
                assert_eq!(secondary.state.configuration(), &configuration);

                primary.toggle_automation_preference_for_test(disabled, &context);
                let profile = Profile::local("new", "sh", vec![], None).unwrap();
                assert!(secondary.save_profile(profile));

                let saved = Configuration::load_from_path(&file.path).unwrap();
                assert_eq!(saved.workspace(), configuration.workspace());
                assert!(saved.profile("new").is_some());
                assert_eq!(
                    saved.interface_settings().mcp_enabled(),
                    disabled != Feature::Mcp
                );
                assert_eq!(
                    saved.interface_settings().javascript_enabled(),
                    disabled != Feature::Javascript
                );
                assert_eq!(secondary.state.configuration(), &saved);
            }
        }
    }

    #[test]
    fn secondary_with_restore_off_scrubs_workspace_before_profile_save() {
        let context = egui::Context::default();
        let fixture = crate::configuration_startup::SessionNameConfigurationFixture::new();
        let configuration = secondary_workspace_configuration()
            .with_interface_settings(InterfaceSettings::new(
                festerm_config::ChipLayoutPreference::SingleRowScroll,
                true,
                false,
                false,
                false,
            ))
            .unwrap();
        assert!(configuration.workspace().is_some());
        configuration.save_to_path(&fixture.path).unwrap();
        let mut window = secondary_window_with_workspace(&context, &configuration, &fixture.path);
        let scrubbed = configuration.without_workspace();

        assert_eq!(window.state.configuration(), &scrubbed);
        assert_eq!(
            window.state.interface_settings(),
            *configuration.interface_settings()
        );
        assert!(!window.state.restore_workspace());
        assert_eq!(window.state.tabs().len(), 1);
        assert!(matches!(
            window.state.active_tab().content,
            TabContent::Launcher
        ));
        assert!(window.take_restored_windows().is_empty());

        let profile = Profile::local("new", "sh", vec![], None).unwrap();
        let expected = scrubbed.with_profile(profile.clone()).unwrap();
        assert!(window.save_profile(profile));
        let saved = Configuration::load_from_path(&fixture.path).unwrap();
        assert_eq!(saved, expected);
        assert!(!saved.workspace_enabled());
        assert!(saved.workspace().is_none());
    }

    #[test]
    fn native_smoke_secondary_window_ignores_process_smoke_environment() {
        const CHILD: &str = "FESTERM_TEST_SECONDARY_SMOKE";
        if std::env::var_os(CHILD).is_some() {
            let window = FesTermApp::secondary_window(
                &egui::Context::default(),
                Configuration::empty(),
                ConfigurationStartupStatus::Missing,
                ConfigurationReloader::unavailable(),
                Ok(Arc::new(MemorySecretStore::new())),
                crate::documents::DocumentRegistry::shared(),
            );
            assert!(matches!(
                window.state.active_tab().content,
                TabContent::Launcher
            ));
            assert!(window.primary_tab.is_none());
            assert!(window.native_smoke.is_none());
            return;
        }

        // Use a child process instead of changing the parallel test runner's
        // environment. Secondary construction must not initialize smoke at all,
        // even when its result-path and child-binary prerequisites are absent.
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "app::tests::native_smoke_secondary_window_ignores_process_smoke_environment",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env_remove("FESTERM_NATIVE_WINDOW_SMOKE")
            .env_remove("FESTERM_NATIVE_OS_INPUT_SMOKE")
            .env_remove("FESTERM_NATIVE_LIVE_RESIZE_SMOKE")
            .env("FESTERM_NATIVE_EMOJI_SMOKE", "1")
            .env_remove("FESTERM_NATIVE_SMOKE_RESULT_PATH");
        let output = crate::local_command::output(command, Duration::from_secs(15))
            .expect("secondary-window probe must finish within its deadline")
            .expect("the test executable exists");
        assert!(
            output.status.success(),
            "secondary-window probe failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed"),
            "the child must execute exactly the secondary-window probe"
        );
    }

    #[test]
    fn zoom_palette_commands_change_only_the_active_session_and_reset() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        let items = app.palette_items();
        assert!(items.iter().any(|item| item.label == "Zoom In"));
        assert!(items.iter().any(|item| item.label == "Zoom Out"));
        assert!(items.iter().any(|item| item.label == "Reset Zoom"));

        app.dispatch_palette_selection(7, &context);
        assert_eq!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .view
                .font_size_points(),
            15.0
        );
        app.dispatch_palette_selection(8, &context);
        assert_eq!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .view
                .font_size_points(),
            14.0
        );
        app.dispatch_palette_selection(7, &context);
        app.dispatch_palette_selection(9, &context);
        assert_eq!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .view
                .font_size_points(),
            14.0
        );
    }

    #[test]
    fn close_copy_and_paste_palette_entries_show_their_keystrokes() {
        let context = egui::Context::default();
        let (app, _tab) = FesTermApp::for_test_with_live_session(&context);
        let items = app.palette_items();

        let close = items
            .iter()
            .find(|item| item.label == "Close Session…")
            .expect("a live session tab has a close entry");
        assert_eq!(
            close.hint.as_deref(),
            ApplicationShortcut::CloseActiveSurface.label()
        );

        let copy = items
            .iter()
            .find(|item| item.label == "Copy")
            .expect("a session tab offers a Copy entry");
        assert_eq!(
            copy.hint.as_deref(),
            Some(if cfg!(target_os = "macos") {
                "\u{2318}+C"
            } else {
                "Ctrl+Shift+C"
            })
        );

        let paste = items
            .iter()
            .find(|item| item.label == "Paste")
            .expect("a session tab offers a Paste entry");
        assert_eq!(
            paste.hint.as_deref(),
            Some(if cfg!(target_os = "macos") {
                "\u{2318}+V"
            } else {
                "Ctrl+Shift+V"
            })
        );
    }

    #[test]
    fn paste_palette_command_requests_an_os_clipboard_paste() {
        const PASTE: u64 = 14;
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .dispatch_palette_selection(PASTE, &context);
        let token =
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT).unwrap();
        keyboard_clipboard_reply(&context, token, "controlled-palette");
        harness.run();
        assert_eq!(transport.sent().concat(), b"controlled-palette");
    }

    #[test]
    fn rectangle_frozen_popup_retires_disconnected_capture_before_live_open() {
        assert_rectangle_frozen_popup_authority_retired("availability");
    }

    #[test]
    fn rectangle_frozen_popup_retires_generation_before_live_open() {
        assert_rectangle_frozen_popup_authority_retired("generation");
    }

    #[test]
    fn rectangle_frozen_popup_retires_fingerprint_before_live_open() {
        assert_rectangle_frozen_popup_authority_retired("fingerprint");
    }

    #[test]
    fn rectangle_frozen_popup_retires_cwd_before_live_open() {
        assert_rectangle_frozen_popup_authority_retired("cwd");
    }

    fn assert_rectangle_frozen_popup_authority_retired(change: &str) {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let active = harness.state().state.active();
        transport.set_terminal_file_identity("SHA256:captured", "/captured");
        harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .inspector_transport = crate::tabs::InspectorTransport::Sftp {
            username: "deploy".to_owned(),
            host: "ssh.example.test".to_owned(),
            port: 22,
            local_bind: crate::local_bind::ResolvedLocalBind::Automatic,
        };
        if change == "availability" {
            transport.push_event(festerm_session::SessionEvent::Lifecycle(
                festerm_session::SessionLifecycle::Disconnected(
                    festerm_session::SessionError::new(
                        festerm_session::SessionErrorKind::Spawn,
                        "controlled disconnect",
                    ),
                ),
            ));
        }
        harness.run();
        harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .terminal
            .ingest(b"\x1b[H./captured-report.txt");
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::BeginRectangleCopy(active), &context);
        harness.run();
        let grid = harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .diagnostics()
            .grid_rect
            .unwrap();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: grid.min + egui::vec2(10.0, 10.0),
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
        }
        let old_open = harness.get_by_label("Open in viewer").rect().center();
        assert!(harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .context_menu_text()
            .is_some());
        match change {
            "availability" => transport.push_event(festerm_session::SessionEvent::Lifecycle(
                festerm_session::SessionLifecycle::Running,
            )),
            "generation" => {
                harness
                    .state_mut()
                    .state
                    .dispatch(AppCommand::ReconnectSession(active), &context);
                transport.push_event(festerm_session::SessionEvent::Lifecycle(
                    festerm_session::SessionLifecycle::Running,
                ));
            }
            "fingerprint" => {
                transport.set_terminal_file_identity("SHA256:replacement", "/captured")
            }
            "cwd" => transport.set_terminal_file_identity("SHA256:captured", "/replacement"),
            _ => unreachable!(),
        }
        harness.run_steps(5);
        let stale_popup_open = egui::Popup::is_any_open(&context);
        // Exercise the real Open widget if it survives, otherwise replay the
        // old button hit. Neither may issue an application open/refusal.
        if harness.query_by_label("Open in viewer").is_some() {
            harness.get_by_label("Open in viewer").click();
        } else {
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: old_open,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        harness.run_steps(4);
        assert!(
            harness.state().overlays.open_refusal.is_none(),
            "stale Open dispatched after {change}"
        );
        assert!(!stale_popup_open, "frozen popup survived {change}");
        assert!(
            harness
                .state_mut()
                .state
                .take_open_refusal_notice()
                .is_none(),
            "{change}"
        );
        let session = harness.state().state.session_tab(active).unwrap();
        assert!(session.view.context_menu_text().is_none(), "{change}");
        assert!(session.view.context_menu_target().is_none(), "{change}");
        assert!(session.terminal_context_menu_action().is_none(), "{change}");
        assert!(
            harness.query_by_label("Open in viewer").is_none(),
            "{change}"
        );
        assert_eq!(harness.state().state.active(), active);
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn rectangle_capture_before_reconnect_cannot_open_menu_with_new_authority() {
        for disconnected in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let active = harness.state().state.active();
            if disconnected {
                transport.push_event(festerm_session::SessionEvent::Lifecycle(
                    festerm_session::SessionLifecycle::Disconnected(
                        festerm_session::SessionError::new(
                            festerm_session::SessionErrorKind::Spawn,
                            "controlled disconnect",
                        ),
                    ),
                ));
                harness.run();
            }
            harness
                .state_mut()
                .state
                .session_tab_mut(active)
                .unwrap()
                .terminal
                .ingest(b"\x1b[H/srv/captured/report.txt");
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::BeginRectangleCopy(active), &context);
            harness.run();
            assert!(harness
                .state()
                .state
                .session_tab(active)
                .unwrap()
                .view
                .rectangle_copy_active());
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::ReconnectSession(active), &context);
            transport.push_event(festerm_session::SessionEvent::Lifecycle(
                festerm_session::SessionLifecycle::Running,
            ));
            harness.run();
            let grid = harness
                .state()
                .state
                .session_tab(active)
                .unwrap()
                .view
                .diagnostics()
                .grid_rect
                .unwrap();
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: grid.min + egui::vec2(10.0, 10.0),
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.run();
            }
            assert!(
                !harness
                    .state()
                    .state
                    .session_tab(active)
                    .unwrap()
                    .view
                    .rectangle_copy_active(),
                "capture authority must not survive reconnect (disconnected={disconnected})"
            );
            assert!(transport.sent().is_empty());
        }
    }

    #[test]
    fn rectangle_copy_exit_discards_deferred_shortcuts_and_paired_paste() {
        use festerm_config::{KeyboardAction, KeyboardBindings, KeyboardOverride};
        for exit in [Some(egui::Key::Enter), Some(egui::Key::Escape), None] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let active = harness.state().state.active();
            harness.state_mut().adopt_broadcast_configuration(
                Configuration::empty()
                    .with_interface_settings(InterfaceSettings::DEFAULT.with_keyboard_bindings(
                        KeyboardBindings(vec![KeyboardOverride {
                            action: KeyboardAction::Paste,
                            chord: "Primary+Shift+V".to_owned(),
                        }]),
                    ))
                    .unwrap(),
            );
            harness.event(bound_event(KeyboardAction::RectangleCopy));
            harness.run();
            let session = harness.state().state.session_tab(active).unwrap();
            let grid = session.view.diagnostics().grid_rect.unwrap();
            let dimensions = session.terminal.dimensions();
            let pos = grid.min
                + egui::vec2(
                    grid.width() / dimensions.columns() as f32 / 2.0,
                    grid.height() / dimensions.rows() as f32 / 2.0,
                );
            for _ in 0..2 {
                for pressed in [true, false] {
                    harness.event(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.run();
                }
            }
            let terminating = exit.map_or_else(
                || bound_event(KeyboardAction::Copy),
                |key| keyboard_event(key, egui::Modifiers::NONE),
            );
            let (modifiers, key) = crate::keyboard::chord("Primary+Shift+V").unwrap();
            let paste = keyboard_event(key, modifiers);
            let paste_release = egui::Event::Key {
                key,
                physical_key: Some(key),
                modifiers,
                pressed: false,
                repeat: false,
            };
            let release = match terminating.clone() {
                egui::Event::Key {
                    key,
                    physical_key,
                    modifiers,
                    ..
                } => egui::Event::Key {
                    key,
                    physical_key,
                    modifiers,
                    pressed: false,
                    repeat: false,
                },
                _ => unreachable!(),
            };
            harness.input_mut().events.extend([
                terminating,
                paste.clone(),
                egui::Event::Paste("stale-batch".to_owned()),
                bound_event(KeyboardAction::NewSession),
                paste_release,
                release,
            ]);
            for _ in 0..5 {
                harness.step();
                assert!(transport.sent().is_empty(), "exit={exit:?}");
                assert!(harness.state().clipboard_paste.is_none(), "exit={exit:?}");
                assert!(egui_winit::clipboard_requests::take_request(
                    &context,
                    egui::ViewportId::ROOT
                )
                .is_none());
                assert!(harness
                    .output()
                    .viewport_output
                    .values()
                    .flat_map(|output| &output.commands)
                    .all(|command| !matches!(command, egui::ViewportCommand::RequestPaste)));
                assert_eq!(harness.state().state.active(), active);
            }
            assert!(!harness
                .state()
                .state
                .session_tab(active)
                .unwrap()
                .view
                .rectangle_copy_active());
            assert!(
                harness.state().terminal_owns_input(),
                "fresh owner exit={exit:?}"
            );
            harness
                .input_mut()
                .events
                .extend([paste, egui::Event::Paste("fresh-independent".to_owned())]);
            harness.run_steps(3);
            assert_eq!(
                transport.sent().concat(),
                b"fresh-independent",
                "exit={exit:?}"
            );
        }
    }

    #[test]
    fn rectangle_copy_shortcut_and_palette_share_the_active_terminal_command() {
        for palette in [false, true] {
            let (mut harness, transport) = keyboard_harness();
            let context = harness.ctx.clone();
            let active = harness.state().state.active();
            let epoch = harness.state().state.input_ownership_epoch();
            let item = harness
                .state()
                .palette_items()
                .into_iter()
                .find(|item| item.label == "Bounded rectangle copy")
                .unwrap();
            assert_eq!(
                item.hint,
                crate::keyboard::label(
                    harness.state().state.keyboard_bindings(),
                    festerm_config::KeyboardAction::RectangleCopy,
                )
            );
            if palette {
                harness
                    .state_mut()
                    .dispatch_palette_selection(item.id, &context);
            } else {
                harness.event(bound_event(festerm_config::KeyboardAction::RectangleCopy));
            }
            harness.run();
            assert!(harness
                .state()
                .state
                .session_tab(active)
                .unwrap()
                .view
                .rectangle_copy_active());
            assert!(
                !harness.state().terminal_owns_input(),
                "frozen presentation cannot authorize paste"
            );
            assert!(
                harness
                    .state()
                    .shortcut_context(&context, false)
                    .terminal_input
            );
            assert_ne!(harness.state().state.input_ownership_epoch(), epoch);
            harness
                .state_mut()
                .state
                .dispatch(AppCommand::OpenLauncher, &context);
            harness.run();
            assert!(!harness
                .state()
                .state
                .session_tab(active)
                .unwrap()
                .view
                .rectangle_copy_active());
            assert!(!harness
                .state()
                .palette_items()
                .iter()
                .any(|item| item.id == 26));
            assert!(transport.sent().is_empty());
        }
    }

    #[test]
    fn rectangle_copy_cancels_pending_paste_and_never_revives_its_callback() {
        let (mut harness, transport) = keyboard_harness();
        let token = keyboard_clipboard_request(&mut harness);
        let context = harness.ctx.clone();
        let active = harness.state().state.active();
        harness.event(egui::Event::Text("waiting behind the old read".to_owned()));
        harness.event(bound_event(festerm_config::KeyboardAction::RectangleCopy));
        harness.run_steps(3);
        assert!(harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        assert!(harness.state().clipboard_paste.is_none());
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(!harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        keyboard_clipboard_reply(&context, token, "must never be pasted");
        harness.run_steps(2);
        assert!(transport.sent().is_empty());
        harness.event(egui::Event::Text("safe".to_owned()));
        harness.run_steps(2);
        assert_eq!(transport.sent().concat(), b"safe");
    }

    #[test]
    fn rectangle_copy_rejects_native_palette_and_paired_keyboard_paste() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let active = harness.state().state.active();
        harness.event(bound_event(festerm_config::KeyboardAction::RectangleCopy));
        harness.run();
        harness
            .state_mut()
            .dispatch_native_menu_command(festerm_macos_window::NativeMenuCommand::Paste, &context);
        harness.state_mut().dispatch_palette_selection(14, &context);
        harness.event(bound_event(festerm_config::KeyboardAction::Paste));
        harness.event(egui::Event::Paste("must never be pasted".to_owned()));
        harness.run();
        assert!(harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        assert!(harness.state().clipboard_paste.is_none());
        assert!(
            egui_winit::clipboard_requests::take_request(&context, egui::ViewportId::ROOT)
                .is_none()
        );
        assert!(harness
            .output()
            .viewport_output
            .values()
            .flat_map(|output| &output.commands)
            .all(|command| !matches!(command, egui::ViewportCommand::RequestPaste)));
        assert!(transport.sent().is_empty());
    }

    fn assert_rectangle_copy_same_frame(semantic_only: bool) {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let active = harness.state().state.active();
        harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .terminal
            .ingest(b"\x1b[Hfirst  \r\nsecond ");
        harness.event(bound_event(festerm_config::KeyboardAction::RectangleCopy));
        harness.run();
        let session = harness.state().state.session_tab(active).unwrap();
        let grid = session.view.diagnostics().grid_rect.unwrap();
        let dimensions = session.terminal.dimensions();
        for (column, row) in [(0, 0), (6, 1)] {
            let pos = grid.min
                + egui::vec2(
                    (column as f32 + 0.5) * grid.width() / dimensions.columns() as f32,
                    (row as f32 + 0.5) * grid.height() / dimensions.rows() as f32,
                );
            for pressed in [true, false] {
                harness.input_mut().events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        if !semantic_only {
            harness
                .input_mut()
                .events
                .push(bound_event(festerm_config::KeyboardAction::Copy));
        }
        harness.input_mut().events.extend([
            egui::Event::Copy,
            egui::Event::Text("must remain local".to_owned()),
            egui::Event::Paste("must remain local".to_owned()),
        ]);
        harness.step();
        assert_eq!(
            context
                .data(|data| data
                    .get_temp::<Vec<String>>(egui::Id::new("owned-keyboard-copy-receipts"),))
                .unwrap_or_default(),
            ["first\nsecond"],
        );
        assert!(!harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        assert!(transport.sent().is_empty());
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ToggleRectangleCopyTrimTrailingSpaces, &context);
        assert!(!harness
            .state()
            .state
            .interface_settings()
            .rectangle_copy_trim_trailing_spaces());
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::ResetAllSettings, &context);
        assert!(harness.state().state.rectangle_copy_trim_trailing_spaces());
    }

    #[test]
    fn rectangle_copy_shortcut_copies_corners_selected_in_the_same_frame() {
        assert_rectangle_copy_same_frame(false);
    }

    #[test]
    fn rectangle_copy_semantic_copy_copies_corners_selected_in_the_same_frame() {
        assert_rectangle_copy_same_frame(true);
    }

    #[test]
    fn rectangle_copy_palette_keeps_foreground_keyboard_ownership() {
        let (mut harness, transport) = keyboard_harness();
        let active = harness.state().state.active();
        harness.event(bound_event(festerm_config::KeyboardAction::RectangleCopy));
        harness.run();
        harness.event(bound_event(festerm_config::KeyboardAction::CommandPalette));
        harness.run();
        assert!(harness.state().palette.is_open());
        harness.event(egui::Event::Text("Redraw Terminal".to_owned()));
        harness.run();
        harness.get_by_label_contains("Redraw Terminal").click();
        harness.run();
        assert!(!harness.state().palette.is_open());
        assert!(harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness
            .state()
            .state
            .session_tab(active)
            .unwrap()
            .view
            .rectangle_copy_active());
        assert!(transport.sent().is_empty());
    }

    #[test]
    fn redraw_terminal_palette_command_is_local_unbound_and_preserves_tui_keys() {
        let (mut harness, transport) = keyboard_harness();
        let context = harness.ctx.clone();
        let item = harness
            .state()
            .palette_items()
            .into_iter()
            .find(|item| item.label == "Redraw Terminal")
            .expect("terminal palette offers redraw");
        assert_eq!(item.shortcut_label, None);
        let active = harness.state().state.active();
        {
            let session = harness.state_mut().state.session_tab_mut(active).unwrap();
            session.terminal.ingest(b"\x1b[?1049h\x1b[1;31mTUI content");
        }
        harness.run();
        let before = harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .terminal
            .clone();
        let resizes = harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .controller
            .resize_probe()
            .generations();
        let selection = harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .view
            .selection()
            .clone();
        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::P,
        );
        harness.run();
        harness.event(egui::Event::Text("Redraw Terminal".to_owned()));
        harness.run();
        harness.get_by_label_contains("Redraw Terminal").click();
        harness.run();
        assert!(!harness.state().palette.is_open());
        let session = harness.state_mut().state.session_tab_mut(active).unwrap();
        assert_eq!(session.terminal, before);
        assert_eq!(session.view.selection(), &selection);
        assert_eq!(session.controller.resize_probe().generations(), resizes);
        assert!(transport.sent().is_empty(), "redraw sends no TUI input");
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::L);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::R);
        harness.run();
        assert_eq!(transport.sent().concat(), b"\x0c\x12");

        harness
            .state_mut()
            .state
            .session_tab_mut(active)
            .unwrap()
            .controller
            .set_lifecycle_for_test(festerm_session::SessionLifecycle::Exited(
                festerm_session::SessionExit::with_exit_code(0),
            ));
        assert!(harness
            .state()
            .palette_items()
            .iter()
            .any(|item| item.label == "Redraw Terminal"));
        harness
            .state_mut()
            .dispatch_palette_selection(item.id, &context);
        harness.run();
        assert_eq!(
            harness
                .state_mut()
                .state
                .session_tab_mut(active)
                .unwrap()
                .terminal,
            before
        );

        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenLauncher, &context);
        assert!(!harness
            .state()
            .palette_items()
            .iter()
            .any(|item| item.label == "Redraw Terminal"));
    }

    #[test]
    fn reset_terminal_palette_command_clears_screen_but_keeps_scrollback() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        let items = app.palette_items();
        assert!(items.iter().any(|item| item.label == "Reset Terminal"));
        assert!(items.iter().any(|item| item.label == "Clear Terminal"));

        {
            let session = app
                .state
                .session_tab_mut(tab)
                .expect("active terminal session");
            for line in 1..=60 {
                session
                    .terminal
                    .ingest(format!("line{line}\r\n").as_bytes());
            }
            session.terminal.ingest(b"\x1b[1;31mred bold");
        }
        let scrollback_before = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session")
            .terminal
            .scrollback_stats()
            .logical_lines();
        assert!(scrollback_before > 0);

        const RESET_TERMINAL: u64 = 11;
        app.dispatch_palette_selection(RESET_TERMINAL, &context);

        let session = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session");
        assert_eq!(
            session.terminal.attributes(),
            festerm_core::Attributes::NONE
        );
        assert_eq!(
            session.terminal.scrollback_stats().logical_lines(),
            scrollback_before,
            "reset must not clear scrollback"
        );
    }

    #[test]
    fn clear_terminal_clears_display_and_scrollback_without_resetting_attributes() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        {
            let session = app
                .state
                .session_tab_mut(tab)
                .expect("active terminal session");
            for line in 1..=60 {
                session
                    .terminal
                    .ingest(format!("line{line}\r\n").as_bytes());
            }
            session.terminal.ingest(b"\x1b[1;31mred bold");
            assert!(session.terminal.scrollback_stats().logical_lines() > 0);
            assert_ne!(
                session.terminal.attributes(),
                festerm_core::Attributes::NONE
            );
        }

        app.clear_active_terminal(&context);

        let session = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session");
        assert_eq!(session.terminal.scrollback_stats().logical_lines(), 0);
        assert_eq!(
            session
                .terminal
                .row_text(0)
                .expect("first terminal row")
                .trim(),
            ""
        );
        assert_ne!(
            session.terminal.attributes(),
            festerm_core::Attributes::NONE,
            "clear must not perform a terminal reset"
        );
    }

    #[test]
    fn terminal_shortcuts_follow_platform_conventions() {
        if cfg!(target_os = "macos") {
            assert_eq!(
                ApplicationShortcut::ClearTerminal.label(),
                Some("\u{2318}+K")
            );
            assert_eq!(
                ApplicationShortcut::ResetTerminal.label(),
                Some("Option+\u{2318}+R")
            );
        } else {
            assert_eq!(
                ApplicationShortcut::ClearTerminal.label(),
                Some("Ctrl+Shift+K")
            );
            assert_eq!(
                ApplicationShortcut::ResetTerminal.label(),
                Some("Ctrl+Shift+R")
            );
        }
    }

    #[test]
    fn local_shell_and_focus_mode_shortcuts_dispatch_their_commands() {
        let mut harness = harness();
        harness.run();

        let (local_modifiers, local_key) = ApplicationShortcut::StartLocalShell
            .chord()
            .expect("local-shell shortcut");
        harness.key_press_modifiers(local_modifiers, local_key);
        harness.step();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));

        let (focus_modifiers, focus_key) = ApplicationShortcut::ToggleFocusMode
            .chord()
            .expect("focus-mode shortcut");
        harness.key_press_modifiers(focus_modifiers, focus_key);
        harness.step();
        assert!(harness.state().focus_mode);

        harness.key_press_modifiers(focus_modifiers, focus_key);
        harness.step();
        assert!(!harness.state().focus_mode);
    }

    #[test]
    fn active_tab_eviction_shows_a_one_shot_transient_notice() {
        // M9 eviction notices: the first time the active tab's retained
        // scrollback discards a logical line to stay within its configured
        // memory bound, the user must see a visible signal rather than
        // history silently getting shorter than expected.
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        {
            let session = app
                .state
                .session_tab_mut(tab)
                .expect("active terminal session");
            // A tiny viewport (mirrors festerm-core's own eviction test)
            // scrolls almost every ingested line into history immediately,
            // and a tiny scrollback budget forces eviction after only a few
            // of those lines instead of needing megabytes of filler.
            let tiny_dimensions = festerm_core::Dimensions::new(4, 2)
                .expect("4x2 is a valid terminal size for forcing eviction");
            session.terminal = festerm_core::Terminal::with_scrollback_limit(tiny_dimensions, 1024)
                .expect("small scrollback limit is valid");
            for line in 1..=64 {
                session
                    .terminal
                    .ingest(format!("line{line}\r\n").as_bytes());
            }
        }
        assert!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .terminal
                .scrollback_stats()
                .evicted_lines()
                > 0,
            "the tiny scrollback limit must have forced at least one eviction"
        );

        app.pump_all_sessions(&context);

        assert!(
            app.overlays
                .transient_notice
                .as_ref()
                .is_some_and(|(text, _)| text.contains("Scrollback limit reached")),
            "eviction must surface a transient notice"
        );
        assert!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .eviction_notice_shown,
            "the notice must latch so it isn't re-triggered every frame"
        );

        // Dismiss the notice and pump again: continued eviction from
        // sustained output must not re-show it.
        app.overlays.transient_notice = None;
        app.pump_all_sessions(&context);
        assert!(
            app.overlays.transient_notice.is_none(),
            "a latched eviction notice must not repeat on every frame"
        );
    }

    #[test]
    #[cfg(any(unix, windows))]
    fn exited_session_becomes_read_only_and_stops_delivering_typed_input() {
        // M9 disconnected-history lifecycle: once a session's process has
        // exited, `docs/gui-action-graph.md`'s `HIST-06`/`SSH-02` invariant
        // says scrollback/selection/copy remain available but typed input
        // must be absent/ignored rather than attempted against a dead
        // transport.
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);
        app.state
            .session_tab_mut(tab)
            .expect("active terminal session")
            .controller
            .set_lifecycle_for_test(festerm_session::SessionLifecycle::Exited(
                festerm_session::SessionExit::with_exit_code(0),
            ));

        let history_before = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session")
            .terminal
            .row_text(0);

        let session = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session");
        assert!(
            !session.accepts_typed_input(),
            "an exited session must stop accepting typed input"
        );

        // History remains readable/unchanged; nothing was corrupted by the
        // (correctly refused) input attempt.
        assert_eq!(
            app.state
                .session_tab_mut(tab)
                .expect("active terminal session")
                .terminal
                .row_text(0),
            history_before,
            "read-only history must remain intact after the session exits"
        );
    }

    #[test]
    fn reset_terminal_click_in_the_palette_does_not_select_or_swallow_terminal_input() {
        // Regression test: clicking a command-palette row (e.g. "Reset
        // Terminal") over a live terminal session must not leak that same
        // click through to the terminal grid as a text selection, and must
        // not leave any stray egui focus/interaction state that swallows
        // the next keystroke until the user presses Escape.
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();

        let selection_before = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.selection().clone(),
            _ => panic!("Enter must start a local session"),
        };

        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::P,
        );
        harness.step();
        harness.get_by_label_contains("Reset Terminal").click();
        // The transient "Terminal reset" toast keeps requesting repaints
        // until it expires; one step is enough to observe the result of
        // this frame's click without waiting on that timer.
        harness.step();

        assert!(
            !harness.state().palette.is_open(),
            "selecting a command must close the palette"
        );
        let selection_after = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.selection().clone(),
            _ => panic!("the session tab must remain active"),
        };
        assert_eq!(
            selection_after, selection_before,
            "the dismissing click must not leave a stray terminal selection"
        );

        let bytes_before = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .input_sink
                .map_or(0, |diagnostics| diagnostics.byte_count),
            _ => unreachable!("checked above"),
        };
        harness.event(egui::Event::Text("x".to_owned()));
        harness.step();
        let bytes_after = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .input_sink
                .map_or(0, |diagnostics| diagnostics.byte_count),
            _ => unreachable!("checked above"),
        };
        assert!(
            bytes_after > bytes_before,
            "a keystroke right after dismissing the palette must reach the terminal without an extra Escape"
        );
    }

    #[test]
    fn clear_terminal_palette_command_clears_display_and_scrollback() {
        let context = egui::Context::default();
        let (mut app, tab) = FesTermApp::for_test_with_live_session(&context);

        {
            let session = app
                .state
                .session_tab_mut(tab)
                .expect("active terminal session");
            session
                .terminal
                .ingest(b"one\r\ntwo\r\nthree\r\nfour\r\nprompt$ ");
        }
        const CLEAR_TERMINAL: u64 = 12;
        app.dispatch_palette_selection(CLEAR_TERMINAL, &context);

        let session = app
            .state
            .session_tab_mut(tab)
            .expect("active terminal session");
        assert_eq!(
            session.terminal.scrollback_stats().logical_lines(),
            0,
            "history should be cleared"
        );
        assert!(
            session
                .terminal
                .row_text(0)
                .expect("first terminal row")
                .trim()
                .is_empty(),
            "the visible screen should be cleared"
        );
    }

    #[test]
    fn about_dialog_is_bounded_truthful_and_escape_returns_to_prior_surface() {
        let app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 516.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("More actions").click();
        harness.run();
        harness.get_by_label("About fesTerm").click();
        harness.run();
        assert!(harness.state().overlays.about_open);
        harness.get_by_label("About fesTerm");
        let version_label = format!("Version {}", env!("CARGO_PKG_VERSION"));
        harness.get_by_label(&version_label);
        harness.get_by_label("An AI-friendly local, SSH, and serial terminal.");
        harness.get_by_label(AI_AUTHORSHIP_SUMMARY);
        harness.get_by_label(AI_AUTHORSHIP_DETAIL);
        harness.get_by_label("Diagnostics");
        harness.get_by_label("Last exit: No previous run information");
        harness.get_by_label(
            "Crash reports and logs are not uploaded. They may contain sensitive data, including paths or secrets; review before sharing.",
        );
        harness.get_by_label("Copy Version Information");
        harness.get_by_label("Licenses");
        harness.state_mut().overlays.about_licenses_open = true;
        harness.step();
        assert!(harness.state().overlays.about_licenses_open);
        assert!(harness.query_by_label_contains("MIT License").is_some());
        for heading in [
            "JetBrains Mono 2.304 — SIL Open Font License 1.1",
            "JetBrains Mono 2.304 — Project authors",
            "Noto Emoji 3.002 — SIL Open Font License 1.1",
            "Iosevka Term 34.8.1 — SIL Open Font License 1.1",
            "JuliaMono 0.63.2 — SIL Open Font License 1.1",
            "Maple Mono 7.9 — SIL Open Font License 1.1",
        ] {
            harness.get_by_label(heading);
        }
        harness.get_by_label_contains("Copyright 2020 The JetBrains Mono Project Authors");
        harness.get_by_label_contains("Philipp Nurullin");
        harness.get_by_label_contains("Copyright 2013 Google LLC");
        harness.get_by_label_contains("Copyright (c) 2015-2026, Renzhi Li");
        harness.get_by_label_contains("with Reserved Font Name JuliaMono");
        harness.get_by_label_contains("Copyright 2022 The Maple Mono Project Authors");

        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(!harness.state().overlays.about_open);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));

        let version = FesTermApp::version_information();
        assert!(version.contains(env!("CARGO_PKG_VERSION")));
        assert!(version.contains(std::env::consts::OS));
        assert!(version.contains(std::env::consts::ARCH));
        assert!(version.contains(AI_AUTHORSHIP_SUMMARY));
        assert!(!version.contains("HOME="));
    }

    #[test]
    fn about_exposes_updates_only_for_a_configured_packaged_build() {
        let mut unavailable = FesTermApp::for_test_with_configuration(Configuration::empty());
        unavailable.overlays.about_open = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), unavailable);
        harness.run();
        harness.get_by_label("Update checks are available in packaged releases.");
        assert!(harness.query_by_label("Check for Updates").is_none());

        harness.state_mut().updates = UpdateController::configured_for_test();
        harness.step();
        harness.get_by_label("Check for Updates");
        harness.get_by_label_contains(
            "Checks fesTerm’s public GitHub Releases when you check, download, or install an update and about once a day",
        );
    }

    #[test]
    fn successful_update_install_requests_one_normal_application_close() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.updates = UpdateController::installed_for_test();
        app.update_restart_authorized = true;
        let context = egui::Context::default();
        let mut first_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        assert!(
            first_frame
                .viewport_output
                .values()
                .flat_map(|viewport| &viewport.commands)
                .all(|command| !matches!(command, egui::ViewportCommand::Close)),
            "font installation must not request an update exit"
        );
        first_frame.textures_delta.clear();

        let mut installed_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        let close_requests = installed_frame
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .filter(|command| matches!(command, egui::ViewportCommand::Close))
            .count();
        assert_eq!(close_requests, 1);
        assert!(app.update_exit_requested);
        assert!(app.quit_confirmed);
        installed_frame.textures_delta.clear();

        let mut next_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        let close_requests = next_frame
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .filter(|command| matches!(command, egui::ViewportCommand::Close))
            .count();
        assert_eq!(close_requests, 0, "the close request must be one-shot");
        next_frame.textures_delta.clear();
    }

    #[test]
    fn update_install_waits_for_live_session_restart_consent() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::ready_to_install_for_test();

        app.request_update_install();

        let pending = app
            .overlays
            .pending_quit
            .expect("restart consent should be pending");
        assert_eq!(pending.purpose, QuitConfirmationPurpose::InstallUpdate);
        assert!(matches!(
            app.updates.status(),
            UpdateStatus::ReadyToInstall(_)
        ));
        assert!(!app.update_restart_authorized);
    }

    #[test]
    fn update_install_asks_about_dirty_documents_before_starting() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        harness.state_mut().updates = UpdateController::ready_to_install_for_test();

        harness.state_mut().request_update_install();

        let pending = harness
            .state()
            .overlays
            .pending_document_close
            .as_ref()
            .expect("dirty text must be resolved before update installation");
        assert_eq!(
            pending.then,
            crate::overlay_state::AfterDocumentClose::ResumeClose(
                QuitConfirmationPurpose::InstallUpdate
            )
        );
        assert!(matches!(
            harness.state().updates.status(),
            UpdateStatus::ReadyToInstall(_)
        ));
        assert!(!harness.state().update_restart_authorized);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn cancelling_update_restart_consent_keeps_the_update_installable() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::ready_to_install_for_test();
        app.request_update_install();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("Cancel").click();
        harness.step();

        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(!harness.state().update_restart_authorized);
        assert!(matches!(
            harness.state().updates.status(),
            UpdateStatus::ReadyToInstall(_)
        ));
    }

    #[test]
    fn confirmed_update_install_rechecks_sessions_before_restart() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::ready_to_install_for_test();
        app.request_update_install();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("Install and Restart").click();
        harness.step();
        harness.step();
        harness.step();

        assert!(harness.state().update_restart_authorized);
        assert!(!harness.state().update_exit_requested);
        assert!(harness
            .state()
            .overlays
            .pending_quit
            .is_some_and(|pending| {
                pending.purpose == QuitConfirmationPurpose::RestartAfterUpdate
            }));

        harness.get_by_label("Restart fesTerm").click();
        harness.step();

        assert!(harness.state().update_exit_requested);
        assert!(harness.state().quit_confirmed);
        assert!(harness.state().overlays.pending_quit.is_none());
    }

    #[test]
    fn cancelling_post_install_restart_restores_application_input() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::installed_for_test();
        app.update_restart_authorized = true;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness.get_by_label("Restart fesTerm");

        harness.get_by_label("Cancel").click();
        harness.step();
        harness.step();

        assert!(harness.state().overlays.pending_quit.is_none());
        assert!(harness.state().update_restart_declined);
        assert!(!harness.state().overlays.blocks_terminal_input());
        assert!(!harness.state().update_exit_requested);
    }

    #[test]
    fn installed_update_rechecks_dirty_documents_before_restart() {
        let context = egui::Context::default();
        let (app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        harness.state_mut().updates = UpdateController::installed_for_test();
        harness.state_mut().update_restart_authorized = true;

        harness.step();

        let pending = harness
            .state()
            .overlays
            .pending_document_close
            .as_ref()
            .expect("new dirty text must block an installed update restart");
        assert_eq!(
            pending.then,
            crate::overlay_state::AfterDocumentClose::ResumeClose(
                QuitConfirmationPurpose::RestartAfterUpdate
            )
        );
        assert!(!harness.state().update_exit_requested);
        assert!(!harness.state().quit_confirmed);

        harness.step();
        harness.get_by_label("Cancel").click();
        harness.step();
        harness.step();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert!(harness.state().update_restart_declined);
        assert!(!harness.state().overlays.blocks_terminal_input());
        assert!(!harness.state().update_exit_requested);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn post_install_restart_dirty_multi_view_refusal_does_not_reopen() {
        let context = egui::Context::default();
        let (mut app, directory, _path) = app_with_open_editor(&context, "alpha\n");
        app.state
            .dispatch(AppCommand::OpenAnotherEditorView, &context);
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        harness.state_mut().updates = UpdateController::installed_for_test();
        harness.state_mut().update_restart_authorized = true;

        harness.step();
        harness.step();
        assert!(harness.state().overlays.open_refusal.is_some());

        harness.get_by_label("OK").click();
        harness.step();
        harness.step();
        harness.step();

        assert!(harness.state().overlays.open_refusal.is_none());
        assert!(harness.state().update_restart_declined);
        assert!(!harness.state().overlays.blocks_terminal_input());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn failed_save_during_post_install_restart_stays_dismissed() {
        let context = egui::Context::default();
        let (app, directory, path) = app_with_open_editor(&context, "alpha\n");
        let mut harness = editor_harness(app);
        type_into_editor(&mut harness, "typed");
        harness.state_mut().updates = UpdateController::installed_for_test();
        harness.state_mut().update_restart_authorized = true;

        harness.step();
        harness.step();
        std::fs::write(&path, "external\n").unwrap();
        harness
            .query_all_by_label("Save")
            .find(|save| save.is_focused())
            .expect("the update-restart dirty-close Save action should be focused")
            .click();
        harness.step();
        harness.step();
        harness.step();

        assert!(harness.state().overlays.pending_document_close.is_none());
        assert!(harness.state().update_restart_declined);
        assert!(!harness.state().overlays.blocks_terminal_input());
        assert!(!harness.state().update_exit_requested);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn installed_update_waits_for_recovery_acknowledgement_before_restart() {
        let context = egui::Context::default();
        let (mut app, _tab) = FesTermApp::for_test_with_live_session(&context);
        app.updates = UpdateController::installed_for_test();
        app.update_restart_authorized = true;
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-recovery.stage"),
            festerm_document::SaveError::new("Recovery required", "Recover the retained bytes."),
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 600.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        assert!(!harness.state().update_exit_requested);
        assert!(!harness.state().quit_confirmed);
        assert!(!harness.state().update_restart_declined);
        assert!(harness
            .state()
            .overlays
            .open_refusal
            .as_ref()
            .is_some_and(crate::overlay_state::OpenRefusalNotice::requires_acknowledgement));

        harness.get_by_label("OK").click();
        harness.step();
        harness.step();

        assert!(harness.state().update_restart_declined);
        assert!(harness
            .state()
            .overlays
            .pending_quit
            .is_some_and(|pending| {
                pending.purpose == QuitConfirmationPurpose::RestartAfterUpdate
            }));
    }

    #[test]
    fn update_install_explains_when_recovery_acknowledgement_blocks_it() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.updates = UpdateController::ready_to_install_for_test();
        app.overlays.about_open = true;
        app.state.queue_recovery_notice_for_test(
            PathBuf::from("/tmp/.festerm-save-recovery.stage"),
            festerm_document::SaveError::new("Recovery required", "Recover the retained bytes."),
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 700.0))
            .with_max_steps(16)
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();

        harness.get_by_label("A save-recovery notice must be acknowledged before installing.");
        harness.get_by_label("Install and Restart").click();
        harness.step();

        assert!(!harness.state().update_restart_authorized);
        assert!(matches!(
            harness.state().updates.status(),
            UpdateStatus::ReadyToInstall(_)
        ));
        assert!(harness.state().state.has_recovery_notices());
    }

    #[test]
    fn failed_update_install_restores_ordinary_quit_protection() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.updates = UpdateController::ready_to_fail_install_for_test();
        app.request_update_install();
        assert!(app.update_restart_authorized);

        let context = egui::Context::default();
        let mut first_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        first_frame.textures_delta.clear();
        let mut failed_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        failed_frame.textures_delta.clear();
        assert!(!app.update_exit_requested);
        let mut install_result_frame = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| app.ui_content(ui));
        });
        install_result_frame.textures_delta.clear();

        assert!(matches!(app.updates.status(), UpdateStatus::Failed { .. }));
        assert!(!app.update_restart_authorized);
        assert!(!app.update_exit_requested);
        assert!(!app.quit_confirmed);
    }

    fn harness() -> Harness<'static, FesTermApp> {
        harness_with_configuration(Configuration::empty())
    }

    fn harness_with_configuration(configuration: Configuration) -> Harness<'static, FesTermApp> {
        Harness::builder()
            .with_size(egui::vec2(1240.0, 880.0))
            .with_max_steps(16)
            .build_ui_state(
                |ui, app: &mut FesTermApp| {
                    ui.ctx().set_visuals(theme::default_visuals());
                    app.ui_content(ui);
                },
                FesTermApp::for_test_with_configuration(configuration),
            )
    }

    fn test_host_key_prompt() -> HostKeyPrompt {
        HostKeyPrompt::new(
            "ssh.example.test",
            22,
            "SHA256:UCUiLr7Pjs9wFFJMDByLgc3NrtdU344OgUM45wZPcIQ",
        )
    }

    #[test]
    fn host_key_prompt_ui_accepts_and_remembers_a_first_seen_host_on_a_key() {
        struct PromptHarnessState {
            prompt: HostKeyPrompt,
            tab_id: TabId,
            command: Option<AppCommand>,
        }

        let tab_id = AppState::for_test().active();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 200.0))
            .build_ui_state(
                |ui, state: &mut PromptHarnessState| {
                    if let Some(command) =
                        FesTermApp::show_host_key_prompt_ui(ui, state.tab_id, &state.prompt)
                    {
                        state.command = Some(command);
                    }
                },
                PromptHarnessState {
                    prompt: test_host_key_prompt(),
                    tab_id,
                    command: None,
                },
            );
        harness.run();
        harness.run();

        harness.key_press(egui::Key::A);
        harness.run();

        assert!(matches!(
            harness.state().command,
            Some(AppCommand::ResolveHostKeyTrust {
                decision: HostKeyTrustDecision::AcceptAndPersist,
                ..
            })
        ));
    }

    #[test]
    fn changed_host_key_prompt_ui_requires_typing_yes_to_replace_trust() {
        struct PromptHarnessState {
            prompt: HostKeyPrompt,
            tab_id: TabId,
            command: Option<AppCommand>,
        }

        let tab_id = AppState::for_test().active();
        let prompt = test_host_key_prompt()
            .with_previously_trusted_fingerprint("SHA256:previouslyTrustedButDifferent");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 200.0))
            .build_ui_state(
                |ui, state: &mut PromptHarnessState| {
                    if let Some(command) =
                        FesTermApp::show_host_key_prompt_ui(ui, state.tab_id, &state.prompt)
                    {
                        state.command = Some(command);
                    }
                },
                PromptHarnessState {
                    prompt,
                    tab_id,
                    command: None,
                },
            );
        harness.run();
        harness.run();

        // A bare Enter (nothing typed, so not "yes") must reject rather
        // than offer any low-friction accept for a changed key.
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(AppCommand::ResolveHostKeyTrust {
                decision: HostKeyTrustDecision::Reject,
                ..
            })
        ));
    }

    #[test]
    fn changed_host_key_prompt_ui_accepts_and_persists_only_after_typing_the_literal_word_yes() {
        struct PromptHarnessState {
            prompt: HostKeyPrompt,
            tab_id: TabId,
            command: Option<AppCommand>,
        }

        let tab_id = AppState::for_test().active();
        let prompt = test_host_key_prompt()
            .with_previously_trusted_fingerprint("SHA256:previouslyTrustedButDifferent");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 200.0))
            .build_ui_state(
                |ui, state: &mut PromptHarnessState| {
                    if let Some(command) =
                        FesTermApp::show_host_key_prompt_ui(ui, state.tab_id, &state.prompt)
                    {
                        state.command = Some(command);
                    }
                },
                PromptHarnessState {
                    prompt,
                    tab_id,
                    command: None,
                },
            );
        harness.run();
        harness.run();

        for character in "yes".chars() {
            harness.event(egui::Event::Text(character.to_string()));
        }
        harness.key_press(egui::Key::Enter);
        harness.run();

        assert!(matches!(
            harness.state().command,
            Some(AppCommand::ResolveHostKeyTrust {
                decision: HostKeyTrustDecision::AcceptAndPersist,
                ..
            })
        ));
    }

    fn failed_local_profile_harness() -> Harness<'static, FesTermApp> {
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "festerm-inspector-test-command-that-does-not-exist",
            Vec::new(),
            None,
        )
        .expect("test local profile is valid")])
        .expect("test configuration is valid");
        let mut harness = harness_with_configuration(configuration);
        harness.run();
        harness
            .get_by_label(
                "development — Local · festerm-inspector-test-command-that-does-not-exist",
            )
            .click();
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));
        harness.key_press(egui::Key::Enter);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            harness.run();
            let failed = harness
                .state()
                .state
                .session_tab(harness.state().state.active())
                .is_some_and(|session| session.controller.start_error().is_some());
            if failed {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "local inspector fixture did not report its intentional start failure"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        harness
    }

    fn open_session_inspector(harness: &mut Harness<'static, FesTermApp>) {
        harness.get_by_label("More actions").click_accesskit();
        harness.run();
        harness.get_by_label("Session inspector").click_accesskit();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            harness.run();
            if harness.state().state.inspector_open() {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Session inspector did not open from the chrome action"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn public_tunnel_import_app_command_saves_without_connecting_or_replacing_profiles() {
        let directory = tempfile::Builder::new()
            .prefix("public-tunnel-command-tests-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = directory.path().join("config.toml");
        let mut harness = harness_with_configuration(Configuration::empty());
        harness.state_mut().configuration_reloader =
            ConfigurationReloader::from_path_for_test(path.clone());
        harness.run();
        let count = harness.state().state.tabs().len();
        let import = crate::tunnel_profile_import::PublicProfileImport::parse(
            &crate::tunnel_profile_import::fixture_json().to_string(),
        )
        .unwrap();
        harness
            .state_mut()
            .import_public_tunnel_profile(import.clone());
        assert_eq!(harness.state().state.tabs().len(), count);
        assert_eq!(
            harness.state().configuration_status,
            ConfigurationStartupStatus::ProfileSaved
        );
        let saved = harness.state().state.configuration().clone();
        let profile = saved.profile("server-one").unwrap();
        assert!(profile.credential_reference().is_none());
        assert!(profile.as_dev_tunnel().unwrap().account().is_none());
        assert_eq!(
            Configuration::parse(&fs::read_to_string(&path).unwrap()).unwrap(),
            saved
        );
        harness.state_mut().import_public_tunnel_profile(import);
        assert_eq!(harness.state().state.configuration(), &saved);
        assert_eq!(harness.state().state.tabs().len(), count);
        assert!(harness
            .state()
            .secure_storage_feedback
            .unwrap()
            .contains("already exists"));

        let mut renamed = crate::tunnel_profile_import::fixture_json();
        renamed["name"] = serde_json::json!("save-failure");
        harness.state_mut().configuration_reloader = ConfigurationReloader::unavailable();
        harness.state_mut().import_public_tunnel_profile(
            crate::tunnel_profile_import::PublicProfileImport::parse(&renamed.to_string()).unwrap(),
        );
        assert_eq!(harness.state().state.configuration(), &saved);
        assert_eq!(harness.state().state.tabs().len(), count);
    }

    #[test]
    fn stored_ssh_password_path_uses_injected_memory_store_and_persists_only_reference() {
        let configuration = Configuration::new(vec![festerm_config::Profile::ssh(
            "production",
            "ssh.example.test",
            2200,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .expect("test SSH profile is valid")])
        .expect("test configuration is valid");
        let directory = std::env::current_dir()
            .expect("test working directory is available")
            .join(format!(
                ".festerm-stored-password-test-{}",
                std::process::id()
            ));
        fs::create_dir(&directory).expect("test directory can be created");
        let path = directory.join("config.toml");
        let mut harness = harness_with_configuration(configuration);
        harness.state_mut().configuration_reloader =
            ConfigurationReloader::from_path_for_test(path.clone());
        harness.run();
        let context = egui::Context::default();
        harness.state_mut().store_password_for_profile(
            "production".to_owned(),
            crate::tabs::PasswordToStore::new("memory-only-password".to_owned()),
            festerm_ssh::SshSessionOptions::manual_recovery(
                festerm_ssh::SessionStrategy::PlainShell,
            ),
            Some(StoredCredentialLaunch::Ssh {
                options: festerm_ssh::SshSessionOptions::manual_recovery(
                    festerm_ssh::SessionStrategy::PlainShell,
                ),
                local_bind: crate::local_bind::ResolvedLocalBind::Automatic,
            }),
            &context,
        );
        harness.step();

        for _ in 0..50 {
            if harness
                .state()
                .state
                .configuration()
                .profile("production")
                .and_then(festerm_config::Profile::credential_reference)
                .is_some()
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
            harness.step();
        }

        let reference = harness
            .state()
            .state
            .configuration()
            .profile("production")
            .and_then(festerm_config::Profile::credential_reference)
            .expect("background worker must persist the opaque reference");
        let store = harness
            .state()
            .secret_store
            .as_ref()
            .expect("tests inject a memory store");
        assert_eq!(
            store
                .get(reference)
                .expect("stored password is available to the transport")
                .with_bytes(|bytes| bytes.to_vec()),
            b"memory-only-password"
        );
        let saved = fs::read_to_string(&path).expect("configuration was saved");
        assert!(saved.contains("credential_id"));
        assert!(!saved.contains("memory-only-password"));
        fs::remove_dir_all(directory).expect("test directory can be removed");
    }

    #[test]
    fn remember_password_completion_retains_source_on_current_tab() {
        let source = "127.0.0.1".parse().unwrap();
        let configuration = Configuration::new(vec![festerm_config::Profile::ssh(
            "production",
            "ssh.example.test",
            2200,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .expect("test SSH profile is valid")])
        .expect("test configuration is valid");
        let directory = std::env::current_dir()
            .expect("test working directory is available")
            .join(format!(
                ".festerm-stored-password-source-test-{}",
                std::process::id()
            ));
        fs::create_dir(&directory).expect("test directory can be created");
        let path = directory.join("config.toml");
        let mut harness = harness_with_configuration(configuration);
        harness.state_mut().configuration_reloader =
            ConfigurationReloader::from_path_for_test(path.clone());
        harness.run();
        let context = egui::Context::default();
        let origin = harness.state().state.active();
        harness.state_mut().store_password_for_profile(
            "production".to_owned(),
            crate::tabs::PasswordToStore::new("memory-only-password".to_owned()),
            festerm_ssh::SshSessionOptions::manual_recovery(
                festerm_ssh::SessionStrategy::PlainShell,
            ),
            Some(StoredCredentialLaunch::Ssh {
                options: festerm_ssh::SshSessionOptions::manual_recovery(
                    festerm_ssh::SessionStrategy::PlainShell,
                ),
                local_bind: crate::local_bind::ResolvedLocalBind::Address(source),
            }),
            &context,
        );
        for _ in 0..50 {
            harness.step();
            if matches!(
                harness.state().state.active_tab().content,
                TabContent::Session(_)
            ) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }

        assert_eq!(harness.state().state.active(), origin);
        let crate::tabs::TabContent::Session(session) = &harness.state().state.active_tab().content
        else {
            panic!("remember-and-connect should replace the originating tab with SSH");
        };
        let crate::tabs::InspectorTransport::Ssh { local_bind, .. } = session.inspector_transport
        else {
            panic!("remember-and-connect should launch SSH transport metadata");
        };
        assert_eq!(
            local_bind,
            crate::local_bind::ResolvedLocalBind::Address(source)
        );
        fs::remove_dir_all(directory).expect("test directory can be removed");
    }

    #[test]
    fn deferred_source_connection_is_cancelled_after_switch_close_cancel_or_profile_change() {
        for scenario in 0..5 {
            let profile = Profile::ssh(
                "source-fixture",
                "ssh.example.test",
                22,
                "fixture",
                "xterm-256color",
                80,
                24,
            )
            .unwrap();
            let configuration = Configuration::new(vec![profile.clone()]).unwrap();
            let mut harness = harness_with_configuration(configuration);
            let directory = std::env::current_dir().unwrap().join(format!(
                ".festerm-source-cancel-{}-{scenario}",
                std::process::id()
            ));
            fs::create_dir(&directory).unwrap();
            harness.state_mut().configuration_reloader =
                ConfigurationReloader::from_path_for_test(directory.join("config.toml"));
            let store = Arc::clone(harness.state().secret_store.as_ref().unwrap());
            let reference = store
                .put(&festerm_secret_store::SecretBytes::copy_from_slice(
                    b"fixture",
                ))
                .unwrap();
            let context = egui::Context::default();
            let (sender, receiver) = mpsc::sync_channel(1);
            assert!(sender
                .send(Ok(PendingSecret::new(
                    reference.duplicate_for_transport(),
                    Arc::clone(&store),
                    harness
                        .state()
                        .configuration_reloader
                        .secret_cleanup_failure(),
                    SecretCleanupNotice::ProfilePending,
                    context.clone(),
                )))
                .is_ok());
            let origin = harness.state().state.active();
            harness.state_mut().overlays.pending_password_store = Some(PendingPasswordStore {
                receiver,
                profile_id: "source-fixture".to_owned(),
                store: Arc::clone(&store),
                launch_after_store: Some(StoredCredentialLaunch::Ssh {
                    options: festerm_ssh::SshSessionOptions::new(),
                    local_bind: crate::local_bind::ResolvedLocalBind::Address(
                        "127.0.0.1".parse().unwrap(),
                    ),
                }),
                credential_kind: festerm_config::CredentialKind::Password,
                launch_tab: origin,
                launch_epoch: harness.state().state.input_ownership_epoch(),
                expected_profile: profile.clone(),
            });
            match scenario {
                0 | 1 => {
                    harness
                        .state_mut()
                        .state
                        .dispatch(AppCommand::OpenSettings, &context);
                    if scenario == 1 {
                        harness
                            .state_mut()
                            .state
                            .dispatch(AppCommand::ActivateTab(origin), &context);
                    }
                }
                2 => harness.state_mut().state.dispatch(
                    AppCommand::CancelConnectionSetup { tab_id: origin },
                    &context,
                ),
                3 => harness
                    .state_mut()
                    .state
                    .dispatch(AppCommand::CloseTab(origin), &context),
                4 => harness
                    .state_mut()
                    .state
                    .replace_configuration(Configuration::empty()),
                _ => unreachable!(),
            }
            let active_after_change = harness.state().state.active();
            harness.state_mut().process_pending_password_store(&context);
            assert_eq!(harness.state().state.active(), active_after_change);
            assert!(!harness
                .state()
                .state
                .tabs()
                .iter()
                .any(|tab| matches!(tab.content, TabContent::Session(_))));
            if scenario == 4 {
                assert!(
                    store.get(&reference).is_err(),
                    "unlinked credential must be removed"
                );
            } else {
                let saved = harness
                    .state()
                    .state
                    .configuration()
                    .profile("source-fixture")
                    .unwrap()
                    .as_ssh()
                    .unwrap();
                assert!(saved.credential_reference().is_some());
                assert_eq!(
                    saved.local_bind_policy(),
                    festerm_config::LocalBindPolicy::Automatic
                );
            }
            fs::remove_dir_all(directory).unwrap();
        }
    }

    /// Produces a production-widget Launcher capture for explicit visual
    /// review without making it a platform-stable golden baseline.
    #[test]
    #[ignore = "manual GUI mockup review capture"]
    fn capture_launcher_for_mockup_review() {
        let output_path = std::env::temp_dir().join("festerm-gui-review");
        let configuration = Configuration::new(vec![
            festerm_config::Profile::local("dev-shell", "/bin/zsh", Vec::new(), None)
                .expect("capture profile is valid"),
            festerm_config::Profile::ssh(
                "prod-web-01",
                "10.0.4.21",
                22,
                "deploy",
                "xterm-256color",
                100,
                40,
            )
            .expect("capture profile is valid"),
            festerm_config::Profile::sftp("build-artifacts", "artifacts.internal", 22, "ci", true)
                .expect("capture profile is valid"),
            festerm_config::Profile::serial(
                "usb-console",
                "/dev/tty.usbserial-1420",
                115_200,
                festerm_config::SerialDataBits::Eight,
                festerm_config::SerialParity::None,
                festerm_config::SerialStopBits::One,
                festerm_config::SerialFlowControl::None,
            )
            .expect("capture profile is valid"),
        ])
        .expect("capture configuration is valid");
        let mut snapshots = egui_kittest::SnapshotResults::new();
        for (compact, name) in [
            (false, "festerm-launcher-actual"),
            (true, "festerm-launcher-compact"),
        ] {
            let configuration = configuration
                .with_interface_settings(
                    festerm_config::InterfaceSettings::DEFAULT.with_compact_launcher_grid(compact),
                )
                .expect("capture interface settings are valid");
            let mut harness = Harness::builder()
                .with_size(egui::vec2(1239.0, 877.0))
                .build_ui_state(
                    |ui, app: &mut FesTermApp| {
                        ui.ctx().set_visuals(theme::default_visuals());
                        app.ui_content(ui);
                    },
                    FesTermApp::for_test_with_configuration(configuration),
                );
            harness.run();
            harness.snapshot_options(name, &SnapshotOptions::default().output_path(&output_path));
            snapshots.extend(harness.take_snapshot_results());
        }
        snapshots.unwrap();
    }

    /// Produces the Session Inspector overlay with production widgets while
    /// keeping the capture independent of a live process or network service.
    #[test]
    #[ignore = "manual GUI mockup review capture"]
    fn capture_session_inspector_for_mockup_review() {
        let output_path = std::env::temp_dir().join("festerm-gui-review");
        let mut harness = failed_local_profile_harness();
        open_session_inspector(&mut harness);
        harness.snapshot_options(
            "festerm-session-inspector-actual",
            &SnapshotOptions::default().output_path(output_path),
        );
    }

    /// Captures the production terminal-local context menu with a real local
    /// session and deterministic application-owned selection.
    #[test]
    #[ignore = "manual GUI mockup review capture"]
    fn capture_terminal_context_menu_for_mockup_review() {
        let output_path = std::env::temp_dir().join("festerm-gui-review");
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        if let TabContent::Session(session) =
            &mut harness.state_mut().state.active_tab_mut().content
        {
            session.terminal.ingest(b"fesTerm context-menu review");
        }
        harness.run();
        let grid = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .grid_rect
                .expect("session grid is rendered"),
            _ => panic!("local launcher action must create a session"),
        };
        let start = grid.left_top() + egui::vec2(2.0, 2.0);
        let end = start + egui::vec2(52.0, 0.0);
        harness.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.event(egui::Event::PointerMoved(end));
        harness.event(egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        harness.get_by_label("Terminal viewport").click_secondary();
        harness.run();
        harness.snapshot_options(
            "festerm-terminal-context-menu-actual",
            &SnapshotOptions::default().output_path(output_path),
        );
    }

    /// Captures a session-chip menu targeted at an inactive chip; the active
    /// Launcher remains visibly unchanged to prove context targeting does not
    /// activate the session.
    #[test]
    #[ignore = "manual GUI mockup review capture"]
    fn capture_session_chip_context_menu_for_mockup_review() {
        let output_path = std::env::temp_dir().join("festerm-gui-review");
        let mut harness = harness();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        let session_id = harness.state().state.active();
        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::T);
        harness.run();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &egui::Context::default());
        harness.state_mut().state.dispatch(
            AppCommand::MoveTabRight(session_id),
            &egui::Context::default(),
        );
        harness.run();
        harness.get_by_label("Local Shell chip").click_secondary();
        harness.run();
        harness.snapshot_options(
            "festerm-session-chip-context-menu-actual",
            &SnapshotOptions::default().output_path(output_path),
        );
    }

    #[test]
    fn inspector_copies_only_current_typed_local_startup_diagnostics() {
        let (mut app, tab, transport) = FesTermApp::for_test_with_fake_ssh_session([]);
        let error = festerm_sessiond::PersistentSessionError::startup_diagnostics_fixture();
        let snapshot = error.startup_diagnostics().unwrap().clone();
        let session = app.state.session_tab_mut(tab).unwrap();
        session.controller =
            crate::session_controller::SessionController::with_startup_error(error.to_string());
        session
            .controller
            .retain_startup_diagnostics(Some(snapshot.clone()));
        let context = egui::Context::default();
        app.state
            .dispatch(AppCommand::ToggleSessionInspector, &context);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 960.0))
            .with_max_steps(16)
            .build_ui_state(
                |ui, (app, copied): &mut (FesTermApp, Vec<String>)| {
                    run_frame(ui, app);
                    ui.ctx().output(|output| {
                        copied.extend(output.commands.iter().filter_map(|command| match command {
                            egui::OutputCommand::CopyText(text) => Some(text.clone()),
                            _ => None,
                        }));
                    });
                },
                (app, Vec::new()),
            );
        harness.run();
        harness.get_by_label("Copy startup diagnostics").click();
        harness.run();
        assert_eq!(harness.state().1, [snapshot.to_string()]);
        assert!(transport.operations().is_empty(), "copy must not reconnect");
        for private in ["secret", "stderr/path", "Input routing"] {
            assert!(!harness.state().1[0].contains(private));
        }
        // A replacement/reconnect generation clears the retained snapshot and
        // removes the action instead of copying the generic startup error.
        harness
            .state_mut()
            .0
            .state
            .session_tab_mut(tab)
            .unwrap()
            .controller
            .advance_lifecycle_generation();
        harness.run();
        assert!(harness.query_by_label("Copy startup diagnostics").is_none());
        assert_eq!(harness.state().1.len(), 1);
    }

    #[test]
    fn session_inspector_opens_without_resizing_and_escape_restores_terminal_mode() {
        let mut harness = failed_local_profile_harness();
        let before = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.dimensions_label(),
            _ => panic!("the configured profile must produce a session surface"),
        };

        open_session_inspector(&mut harness);

        assert!(harness.state().state.inspector_open());
        harness.get_by_label("Session Inspector");
        harness.get_by_label("Close Session Inspector");
        harness.get_by_label("PROCESS");
        let after = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.dimensions_label(),
            _ => panic!("the session surface must remain active"),
        };
        assert_eq!(after, before, "the overlay must not resize the terminal");

        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness.state().state.inspector_open());
    }

    #[test]
    fn inspector_consumes_the_first_uncovered_terminal_click() {
        let mut harness = failed_local_profile_harness();
        open_session_inspector(&mut harness);

        // An interaction inside the foreground panel must not hit the
        // click-catcher beneath it.
        harness.get_by_label("Diagnostics").click();
        harness.run();
        assert!(harness.state().state.inspector_open());

        let before = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.selection().clone(),
            _ => panic!("the configured profile must produce a session surface"),
        };
        let uncovered_terminal = egui::pos2(120.0, 300.0);
        harness.event(egui::Event::PointerMoved(uncovered_terminal));
        harness.event(egui::Event::PointerButton {
            pos: uncovered_terminal,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        harness.event(egui::Event::PointerButton {
            pos: uncovered_terminal,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });
        harness.run();

        assert!(!harness.state().state.inspector_open());
        let after = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session.view.selection().clone(),
            _ => panic!("the session surface must remain active"),
        };
        assert_eq!(after, before, "the dismissing click must not select text");
    }

    fn tab_management_modifiers() -> egui::Modifiers {
        if cfg!(target_os = "macos") {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
        }
    }

    #[test]
    fn native_window_title_is_fixed_for_privacy() {
        assert_eq!(FesTermApp::window_title(), APPLICATION_TITLE);
    }

    #[test]
    fn canonical_host_port_preserves_ssh_destination_boundaries() {
        assert_eq!(
            FesTermApp::canonical_host_port("ssh.example.test", 2222),
            "ssh.example.test:2222"
        );
        assert_eq!(
            FesTermApp::canonical_host_port("2001:db8::7", 22),
            "[2001:db8::7]:22"
        );
    }

    #[test]
    fn startup_workspace_replaces_the_default_local_session() {
        let workspace = festerm_config::WorkspaceConfiguration::new(
            vec![
                festerm_config::WorkspaceTab::launcher("launcher").expect("launcher tab is valid"),
                festerm_config::WorkspaceTab::ssh_session("remote", "production")
                    .expect("SSH tab is valid"),
            ],
            Some("remote".to_owned()),
        )
        .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(
            vec![festerm_config::Profile::ssh(
                "production",
                "ssh.example.test",
                2200,
                "deploy",
                "xterm-256color",
                80,
                24,
            )
            .expect("SSH profile is valid")],
            workspace,
        )
        .expect("configuration is valid")
        .with_interface_settings(InterfaceSettings::DEFAULT)
        .expect("configuration with restore_workspace enabled is valid");

        let app = FesTermApp::with_configuration(&egui::Context::default(), configuration);

        assert!(app.primary_tab.is_none());
        assert_eq!(app.state.tabs().len(), 2);
        assert!(matches!(app.state.tabs()[0].content, TabContent::Launcher));
        assert!(matches!(
            app.state.tabs()[1].content,
            TabContent::SshAuthenticationRequired(_)
        ));
        assert_eq!(app.state.active(), app.state.tabs()[1].id);
    }

    #[test]
    fn startup_workspace_restores_sftp_tabs_as_authentication_required_surfaces() {
        let workspace = festerm_config::WorkspaceConfiguration::new(
            vec![
                festerm_config::WorkspaceTab::sftp_session("remote", "production")
                    .expect("SFTP tab is valid"),
            ],
            Some("remote".to_owned()),
        )
        .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(
            vec![festerm_config::Profile::ssh(
                "production",
                "ssh.example.test",
                2200,
                "deploy",
                "xterm-256color",
                80,
                24,
            )
            .expect("SSH profile is valid")],
            workspace,
        )
        .expect("configuration is valid")
        .with_interface_settings(InterfaceSettings::DEFAULT)
        .expect("configuration with restore_workspace enabled is valid");

        let app = FesTermApp::with_configuration(&egui::Context::default(), configuration);

        assert_eq!(app.state.tabs().len(), 1);
        assert!(matches!(
            app.state.tabs()[0].content,
            TabContent::SftpAuthenticationRequired(_)
        ));
    }

    #[test]
    fn default_configuration_starts_at_the_launcher() {
        let app = FesTermApp::with_configuration(&egui::Context::default(), Configuration::empty());

        assert!(app.primary_tab.is_none());
        assert_eq!(app.state.tabs().len(), 1);
        assert!(matches!(
            app.state.active_tab().content,
            TabContent::Launcher
        ));
    }

    #[test]
    fn native_smoke_startup_uses_the_controlled_fixture_instead_of_restoring_workspace() {
        let workspace =
            festerm_config::WorkspaceConfiguration::with_windows(
                vec![festerm_config::WorkspaceTab::settings("settings")
                    .expect("settings tab is valid")],
                Some("settings".to_owned()),
                vec![festerm_config::WorkspaceWindow::new(
                    vec![festerm_config::WorkspaceTab::launcher("launcher")
                        .expect("launcher tab is valid")],
                    Some("launcher".to_owned()),
                    None,
                )],
            )
            .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(Vec::new(), workspace.clone())
            .expect("configuration is valid")
            .with_interface_settings(InterfaceSettings::DEFAULT)
            .expect("configuration with restore_workspace enabled is valid");
        let context = egui::Context::default();
        let mut app = FesTermApp::with_configuration_status_and_secret_store_and_native_smoke(
            &context,
            configuration,
            ConfigurationStartupStatus::Loaded,
            Ok(std::sync::Arc::new(MemorySecretStore::new())),
            Some(NativeWindowSmoke::running_for_test(
                std::env::current_dir()
                    .unwrap()
                    .join(".festerm-native-smoke-startup-result-unused"),
            )),
        );

        assert_eq!(app.primary_tab, Some(app.state.active()));
        assert_eq!(app.state.tabs().len(), 1);
        assert!(app.take_restored_windows().is_empty());
        assert!(app.state.restore_workspace());
        assert_eq!(app.state.configuration().workspace(), Some(&workspace));
        match &app.state.active_tab().content {
            TabContent::Session(session) => assert_eq!(session.profile_identifier, None),
            _ => panic!("native smoke must start its controlled session"),
        }
    }

    #[test]
    fn a_saved_workspace_is_ignored_at_startup_when_restore_workspace_is_off() {
        // Regression test: a workspace saved by an earlier run (or an older
        // fesTerm build that always persisted the tab list) must not
        // resurface once the user has turned "Workspace restore" off, just
        // because the file still contains one.
        let workspace =
            festerm_config::WorkspaceConfiguration::new(
                vec![festerm_config::WorkspaceTab::settings("settings")
                    .expect("settings tab is valid")],
                Some("settings".to_owned()),
            )
            .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(Vec::new(), workspace)
            .expect("configuration is valid")
            .with_interface_settings(festerm_config::InterfaceSettings::new(
                festerm_config::ChipLayoutPreference::SingleRowScroll,
                true,
                true,
                true,
                false,
            ))
            .expect("settings are valid");
        assert!(!configuration.interface_settings().restore_workspace());

        let app = FesTermApp::with_configuration(&egui::Context::default(), configuration);

        assert_eq!(app.state.tabs().len(), 1);
        assert!(matches!(
            app.state.active_tab().content,
            TabContent::Launcher
        ));
        assert!(
            !app.state.configuration().workspace_enabled(),
            "the stale on-disk workspace must also be dropped from the in-memory \
             configuration, so it can't resurface via an unrelated settings save"
        );
    }

    #[test]
    fn turning_off_restore_workspace_clears_any_previously_saved_workspace_from_disk() {
        // Regression test: disabling the explicit "Workspace restore"
        // preference must scrub the on-disk tab list immediately, not just
        // stop updating it - otherwise re-enabling the toggle later would
        // resurrect a stale, forgotten snapshot instead of starting clean.
        let workspace =
            festerm_config::WorkspaceConfiguration::new(
                vec![festerm_config::WorkspaceTab::launcher("launcher")
                    .expect("launcher tab is valid")],
                None,
            )
            .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(Vec::new(), workspace)
            .expect("configuration is valid")
            .with_interface_settings(InterfaceSettings::DEFAULT)
            .expect("configuration with restore_workspace enabled is valid");
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-restore-workspace-toggle-off-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        assert!(app.state.restore_workspace());

        let context = egui::Context::default();
        app.state
            .dispatch(AppCommand::ToggleRestoreWorkspace, &context);
        app.persist_interface_settings();
        assert!(!app.state.restore_workspace());
        app.clear_saved_workspace();

        assert!(!app.state.configuration().workspace_enabled());
        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        assert!(!saved.workspace_enabled());
        assert!(saved.workspace().is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn native_smoke_does_not_request_or_write_workspace_persistence() {
        let workspace =
            festerm_config::WorkspaceConfiguration::new(
                vec![festerm_config::WorkspaceTab::launcher("launcher")
                    .expect("launcher tab is valid")],
                Some("launcher".to_owned()),
            )
            .expect("workspace is valid");
        let configuration = Configuration::new_with_workspace(Vec::new(), workspace.clone())
            .expect("configuration is valid")
            .with_interface_settings(InterfaceSettings::DEFAULT)
            .expect("configuration with restore_workspace enabled is valid");
        let directory = smoke_artifact_directory("native-smoke-workspace-persistence");
        let path = directory.join("config.toml");
        configuration.save_to_path(&path).unwrap();
        let context = egui::Context::default();
        let mut app = FesTermApp::with_configuration_status_and_secret_store_and_native_smoke(
            &context,
            configuration.clone(),
            ConfigurationStartupStatus::Loaded,
            Ok(std::sync::Arc::new(MemorySecretStore::new())),
            Some(NativeWindowSmoke::running_for_test(
                directory.join("result.txt"),
            )),
        );
        app.set_reloader_for_test(ConfigurationReloader::from_path_for_test(path.clone()));

        report_window_rect(
            &context,
            egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(900.0, 600.0)),
        );
        app.frame_logic(&context);
        app.expire_geometry_debounce_for_test();
        app.frame_logic(&context);

        assert!(
            !app.take_workspace_save_request(),
            "native smoke must not ask the composition root to save a Launcher-only workspace"
        );

        app.save_workspace(Vec::new(), &mut 1);

        let saved = Configuration::load_from_path(&path).unwrap();
        assert_eq!(saved.workspace(), Some(&workspace));
        assert_eq!(saved, configuration);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn every_interface_toggle_survives_a_restart() {
        // Interface toggles used to fall through the generic dispatch
        // arm, which changes the running app but never writes the choice out,
        // so the setting quietly came back on the next launch. Each one is
        // clicked here through the real control and read back from disk.
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "sh",
            Vec::new(),
            None,
        )
        .unwrap()])
        .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-interface-toggle-persistence-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());

        let context = egui::Context::default();
        app.state.dispatch(AppCommand::OpenSettings, &context);
        let mut harness = Harness::builder()
            // Tall enough that every row of the Interface card is clickable,
            // including the extra PowerShell row Windows adds.
            .with_size(egui::vec2(900.0, 2400.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        for label in [
            "Show quick-switch numbers",
            "Compact New Session layout",
            "Resume unattached local sessions from New Session",
            "Show durable session name in status bar",
        ] {
            harness
                .get_by_role_and_label(accesskit::Role::CheckBox, label)
                .click();
            harness.run();
        }

        // Each click flips the toggle away from its default, so what must
        // survive the restart is the opposite of the default in every case.
        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        let settings = saved.interface_settings();
        assert!(!settings.quick_switch_overlay());
        assert!(!settings.compact_launcher_grid());
        assert!(!settings.show_resumable_sessions());
        assert!(settings.show_durable_session_in_status_bar());
        fs::remove_dir_all(directory).unwrap();
    }

    /// Reported bug: with workspace restore on, fesTerm reopened at its
    /// default size no matter how the window had been resized. Geometry was
    /// only ever written when something *else* asked for a workspace save,
    /// so resizing and quitting lost the size - and the primary window's
    /// geometry had no place in the saved workspace to begin with.
    #[test]
    fn resizing_the_window_is_saved_for_the_next_start() {
        let configuration = Configuration::empty()
            .with_interface_settings(festerm_config::InterfaceSettings::new(
                festerm_config::ChipLayoutPreference::SingleRowScroll,
                true,
                true,
                true,
                true,
            ))
            .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-window-geometry-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        let context = egui::Context::default();

        report_window_rect(
            &context,
            egui::Rect::from_min_size(egui::pos2(120.0, 80.0), egui::vec2(1440.0, 900.0)),
        );
        app.record_window_geometry(&context);
        assert!(
            !app.take_workspace_save_request(),
            "a live drag-resize must not rewrite the configuration every frame"
        );

        app.expire_geometry_debounce_for_test();
        app.record_window_geometry(&context);
        assert!(
            app.take_workspace_save_request(),
            "a window that has settled at a new size has to reach the workspace"
        );
        app.save_workspace(Vec::new(), &mut 1);

        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        let geometry = saved
            .workspace()
            .expect("the saved configuration carries a workspace")
            .geometry()
            .copied()
            .expect("the primary window's geometry is saved with it");
        assert_eq!(geometry.size(), (1440.0, 900.0));
        assert_eq!(geometry.position(), (120.0, 80.0));
        fs::remove_dir_all(directory).unwrap();
    }

    /// Closing the window is the one moment a pending resize cannot wait for
    /// the debounce: nothing later will carry it.
    #[test]
    fn a_resize_immediately_before_quitting_still_reaches_the_workspace() {
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        let context = egui::Context::default();
        report_window_rect(
            &context,
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1024.0, 768.0)),
        );

        app.record_window_geometry(&context);
        app.window_close_accepted = true;
        app.save_pending_geometry();

        assert!(app.take_workspace_save_request());
    }

    /// Restoring a workspace has to carry its geometry forward, or the next
    /// save - a tab change, say - would write the window's size away again
    /// and the run after that would open at the default size.
    #[test]
    fn a_restored_window_keeps_the_geometry_it_was_restored_at() {
        let geometry = festerm_config::WorkspaceWindowGeometry::new(10.0, 20.0, 1280.0, 720.0);
        let workspace = festerm_config::WorkspaceConfiguration::with_windows_and_geometry(
            vec![festerm_config::WorkspaceTab::launcher("tab-1".to_owned()).unwrap()],
            Some("tab-1".to_owned()),
            Vec::new(),
            Some(geometry),
        )
        .unwrap();
        let configuration = Configuration::empty()
            .with_interface_settings(festerm_config::InterfaceSettings::new(
                festerm_config::ChipLayoutPreference::SingleRowScroll,
                true,
                true,
                true,
                true,
            ))
            .unwrap()
            .with_workspace(workspace)
            .unwrap();

        let context = egui::Context::default();
        let mut app = FesTermApp::with_restored_workspace_for_test(&context, configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-restored-window-geometry-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());

        // Something other than a resize saves the workspace, exactly as a tab
        // change would, without the window ever being resized this run.
        app.save_workspace(Vec::new(), &mut 1);

        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        assert_eq!(
            saved
                .workspace()
                .expect("the saved configuration carries a workspace")
                .geometry()
                .copied(),
            Some(geometry)
        );
        assert_eq!(app.window_size(), Some(egui::vec2(1280.0, 720.0)));
        fs::remove_dir_all(directory).unwrap();
    }

    /// Hands the application the viewport rectangle a platform would report,
    /// so geometry recording can be driven without a native window.
    fn report_window_rect(context: &egui::Context, rect: egui::Rect) {
        let mut input = egui::RawInput::default();
        let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        viewport.inner_rect = Some(rect);
        viewport.outer_rect = Some(rect);
        // The texture deltas a frame produces have to be consumed, or epaint
        // panics when the output is dropped.
        let mut output = context.run_ui(input, |_| {});
        output.textures_delta.clear();
    }

    #[test]
    fn turning_off_automatic_update_checks_persists_and_silences_the_poll() {
        // Feature request: the background release poll is on by default but
        // must be fully reversible, and the choice has to survive a restart.
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "sh",
            Vec::new(),
            None,
        )
        .unwrap()])
        .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.updates = UpdateController::inert_for_test();
        app.updates.restore_schedule(true, None, None);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-automatic-update-checks-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        assert!(app.state.automatic_update_checks());

        let context = egui::Context::default();
        app.state.dispatch(AppCommand::OpenSettings, &context);
        let mut harness = Harness::builder()
            // Updates & privacy sits near the end of Settings, so the
            // harness has to be tall enough for the toggle to be laid out
            // inside the viewport (and clickable) on every platform.
            .with_size(egui::vec2(900.0, 5200.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        harness.run();
        harness
            .get_by_role_and_label(
                accesskit::Role::CheckBox,
                "Check for fesTerm updates automatically",
            )
            .click();
        harness.run();

        assert!(!harness.state().state.automatic_update_checks());
        assert!(!harness.state().updates.automatic_checks_enabled());
        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        assert!(!saved.interface_settings().automatic_update_checks());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_completed_automatic_check_records_itself_in_the_configuration() {
        // Restarting fesTerm must not restart the interval, so the moment a
        // check ran is written through the same silent path a profile launch
        // uses.
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "sh",
            Vec::new(),
            None,
        )
        .unwrap()])
        .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-update-check-record-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.updates = UpdateController::inert_for_test();
        app.updates.restore_schedule(true, Some(1_000), None);
        assert!(app.updates.poll_schedule(9_999_999));

        app.persist_update_check();

        let saved = Configuration::load_from_path(&path).expect("saved configuration loads");
        assert_eq!(
            saved
                .update_check()
                .map(UpdateCheckRecord::last_checked_unix_seconds),
            Some(9_999_999)
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn opening_about_acknowledges_the_update_the_badge_announced() {
        // The badge is a one-time notice: once the user has been taken to
        // the place that can install the release, it stops nagging.
        let mut app = FesTermApp::for_test_with_configuration(Configuration::empty());
        app.updates = UpdateController::ready_to_install_for_test();
        app.updates.restore_schedule(true, Some(1_000), None);
        let announced = app
            .updates
            .unacknowledged_version()
            .expect("a waiting update is news until it has been seen")
            .to_owned();

        let context = egui::Context::default();
        app.dispatch_chrome_actions(vec![ChromeAction::OpenAbout], &context);

        assert!(app.overlays.about_open);
        assert!(app.updates.unacknowledged_version().is_none());
        assert_eq!(
            app.updates
                .take_unsaved_outcome()
                .and_then(|outcome| outcome.acknowledged_version),
            Some(announced)
        );
    }

    #[test]
    fn successful_workspace_save_replaces_configuration_after_writing() {
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "sh",
            Vec::new(),
            None,
        )
        .unwrap()])
        .unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-workspace-save-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());

        app.save_workspace(Vec::new(), &mut 1);

        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::WorkspaceSaved
        );
        assert_eq!(
            app.state.configuration().profiles(),
            configuration.profiles()
        );
        assert!(app.state.configuration().workspace_enabled());
        assert_eq!(
            Configuration::load_from_path(&path).unwrap(),
            *app.state.configuration()
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn workspace_autosaves_after_a_tab_mutating_frame_with_no_manual_save_action() {
        // Regression test: Settings used to require an explicit "Save
        // workspace" button; the workspace now saves itself automatically
        // whenever a frame changes the tab list (`AppState::workspace_dirty`
        // / `take_workspace_dirty`), so opening a new tab alone - with no
        // Settings action at all - must persist it to disk.
        let configuration = Configuration::empty()
            // Autosave is now gated on the "Workspace restore" preference;
            // this test exercises the autosave path, so it must opt in.
            .with_interface_settings(InterfaceSettings::new(
                festerm_config::ChipLayoutPreference::SingleRowScroll,
                true,
                true,
                true,
                true,
            ))
            .expect("configuration with restore_workspace enabled is valid");
        let context = egui::Context::default();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-workspace-autosave-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());

        app.state.dispatch(AppCommand::StartLocalSession, &context);

        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 400.0))
            .build_ui_state(|ui, app: &mut FesTermApp| app.ui_content(ui), app);
        // `Harness::run` repaints until the UI goes quiet and panics after
        // four frames if it has not. This test owns a real local session, and
        // `ui_content` requests another repaint on every frame that received
        // shell output (see `last_pump_output_received`), so whether the UI
        // settles within four frames depends entirely on how quickly the
        // spawned shell finishes printing its banner - which made this test
        // fail intermittently on CI. Autosave is driven by the first frame
        // that observes `workspace_dirty`, so stepping a fixed number of
        // frames tests the same thing without racing the shell.
        harness.step();
        harness.step();

        // The write itself spans every window, so the frame only *asks* for
        // it and the composition root performs it (ADR 0033).
        let app = harness.state_mut();
        assert!(
            app.take_workspace_save_request(),
            "starting a session should request a workspace save with no manual Save action"
        );
        app.save_workspace(Vec::new(), &mut 1);

        assert_eq!(
            app.configuration_status,
            ConfigurationStartupStatus::WorkspaceSaved
        );
        assert!(
            path.exists(),
            "starting a session should autosave the workspace without a manual Save action"
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_workspace_save_retains_configuration_without_path_or_content_leakage() {
        let configuration = Configuration::empty();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        let directory = std::env::current_dir().unwrap().join(format!(
            ".festerm-app-workspace-save-failure-{}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(directory.clone());

        app.save_workspace(Vec::new(), &mut 1);

        let diagnostic = app.configuration_status.settings_message();
        assert!(matches!(
            app.configuration_status,
            ConfigurationStartupStatus::WorkspaceSaveFailure(_)
        ));
        assert_eq!(app.state.configuration(), &configuration);
        assert!(!diagnostic.contains(directory.to_string_lossy().as_ref()));
        assert!(!diagnostic.contains("schema_version"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn platform_new_tab_shortcut_focuses_the_singleton_launcher_end_to_end() {
        let mut harness = harness();
        harness.run();
        let before = harness.state().state.tabs().len();

        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::T);
        harness.run();

        assert_eq!(harness.state().state.tabs().len(), before);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));
    }

    #[test]
    fn control_tab_switches_surfaces_on_every_platform() {
        let mut harness = harness();
        harness.run();
        let launcher = harness.state().state.active();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &context);
        harness.run();
        assert_ne!(harness.state().state.active(), launcher);

        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Tab);
        harness.run();
        assert_eq!(harness.state().state.active(), launcher);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_settings_shortcut_and_presented_hints_match_the_contract() {
        let mut harness = harness();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));

        let items = harness.state().palette_items();
        assert_eq!(
            items
                .iter()
                .find(|item| item.label == "New Session…")
                .and_then(|item| item.hint.as_deref()),
            Some("\u{2318}+T")
        );
    }

    #[test]
    fn settings_hotkey_opens_settings_on_every_platform() {
        // Unlike the legacy `Cmd+,` binding (macOS-only), this cross-platform
        // shortcut works everywhere and is the one presented in Settings'
        // own Keyboard card.
        let mut harness = harness();
        harness.run();

        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        );
        harness.run();

        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));
    }

    #[test]
    fn plain_control_t_and_w_are_not_tab_management_shortcuts() {
        let mut harness = harness();
        harness.run();
        let before = harness.state().state.tabs().len();

        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::T);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::W);
        harness.run();

        assert_eq!(harness.state().state.tabs().len(), before);
    }

    #[test]
    fn platform_close_tab_shortcut_closes_the_active_tab_end_to_end() {
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::T);
        harness.step();
        let before = harness.state().state.tabs().len();

        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::W);
        harness.run();

        assert_eq!(harness.state().state.tabs().len(), before - 1);
    }

    #[test]
    fn pressing_enter_on_the_launcher_starts_the_default_local_shell_end_to_end() {
        let mut harness = harness();
        harness.run();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));

        harness.key_press(egui::Key::Enter);
        // A freshly started local shell session keeps requesting repaints as
        // it pumps live process output, so one step is enough to apply the
        // launch command and observe the tab-content change.
        harness.step();

        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Session(_)
        ));
    }

    #[test]
    fn configured_local_profile_launcher_action_dispatches_end_to_end() {
        let configuration = Configuration::new(vec![festerm_config::Profile::local(
            "development",
            "festerm-profile-test-command-that-does-not-exist",
            Vec::new(),
            None,
        )
        .expect("test local profile is valid")])
        .expect("test configuration is valid");
        let mut harness = harness_with_configuration(configuration);
        harness.run();

        harness
            .get_by_label("development — Local · festerm-profile-test-command-that-does-not-exist")
            .click();
        harness.step();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));
        harness.key_press(egui::Key::Enter);
        harness.step();

        let TabContent::Session(session) = &harness.state().state.active_tab().content else {
            panic!("the configured profile launcher action must start a session tab");
        };
        assert_eq!(session.label, "development");
    }

    #[test]
    fn clicking_a_chip_close_button_closes_that_tab_end_to_end() {
        let mut harness = harness();
        harness.run();
        // Replace the startup Launcher with a session, then open the singleton
        // Launcher so closing it leaves the session behind.
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::T);
        harness.run();
        let before = harness.state().state.tabs().len();

        harness
            .get_all_by_label("Close")
            .next()
            .expect("at least one closable chip")
            .click();
        harness.step();

        assert_eq!(harness.state().state.tabs().len(), before - 1);
    }

    #[test]
    fn clicking_a_background_chip_gives_its_terminal_keyboard_focus() {
        // User-reported bug: clicking a session chip to bring it back into
        // focus activated the tab, but the chrome row (not the terminal)
        // kept egui's own keyboard focus, so typed keys went nowhere until
        // the user separately clicked inside the terminal viewport.
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        harness.key_press_modifiers(tab_management_modifiers(), egui::Key::T);
        harness.run();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();
        // Two local sessions now exist; the second (just started) is active
        // and already holds terminal keyboard focus by construction.
        let chips = harness
            .get_all_by_label_contains(" chip")
            .collect::<Vec<_>>();
        assert_eq!(chips.len(), 2, "expected exactly two session chips");
        assert!(
            harness.get_by_label("Terminal viewport").is_focused(),
            "the freshly started session's terminal should already hold focus"
        );

        // Click the first (background) chip.
        harness
            .get_all_by_label_contains(" chip")
            .next()
            .expect("first chip")
            .click();
        harness.run();

        assert!(
            harness.get_by_label("Terminal viewport").is_focused(),
            "activating a background chip must hand keyboard focus to its terminal, \
             not leave it stranded on the chrome row"
        );
    }

    #[test]
    fn command_palette_same_frame_composition_cancel_keeps_escape_out_of_palette() {
        let mut harness = harness();
        harness.run();
        harness
            .input_mut()
            .events
            .push(bound_event(festerm_config::KeyboardAction::CommandPalette));
        harness.run();
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "New Session".into(),
            active_range_chars: None,
        }));
        harness.run();
        for pressed in [true, false] {
            harness.input_mut().events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.step();
        assert!(
            harness.state().palette.is_open(),
            "a later release must not unprotect the composition-owned Escape press"
        );
        harness.key_press(egui::Key::Escape);
        harness.step();
        assert!(
            !harness.state().palette.is_open(),
            "the next independent Escape can dismiss the palette"
        );
    }

    #[test]
    fn command_palette_composition_keeps_navigation_and_enter_owned_by_query() {
        let mut harness = harness();
        harness.run();
        harness
            .input_mut()
            .events
            .push(bound_event(festerm_config::KeyboardAction::CommandPalette));
        harness.run();
        assert!(harness.state().palette.is_open());
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "New Session".into(),
            active_range_chars: None,
        }));
        harness.run();
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert!(!harness
            .output()
            .platform_output
            .ime
            .as_ref()
            .is_some_and(|ime| ime.should_interrupt_composition));
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert!(
            harness.state().palette.is_open(),
            "IME Enter must not execute a palette command"
        );
    }

    #[test]
    fn command_palette_selection_activates_the_chosen_tab_end_to_end() {
        let mut harness = harness();
        harness.run();

        // Settings is opened directly here (rather than via the command
        // palette or its macOS-only Cmd+, shortcut) since `Open Settings`/
        // `Open Profiles` were removed from the palette as both are already
        // reachable from the three-dot menu or by closing the tab's X.
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::OpenSettings, &context);
        harness.run();
        let settings_tab = harness.state().state.active();
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Settings
        ));

        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::P,
        );
        harness.run();
        assert!(harness.state().palette.is_open());
        // The Launcher tab is first, so its accessible label includes the
        // platform-specific right-aligned quick-switch chord.
        let launcher_label = format!(
            "Launcher, {}",
            quick_switch_label(0).expect("the first quick-switch label exists")
        );
        harness
            .get_by_role_and_label(accesskit::Role::Button, &launcher_label)
            .click();
        harness.run();
        assert!(!harness.state().palette.is_open());

        assert_ne!(harness.state().state.active(), settings_tab);
        assert!(matches!(
            harness.state().state.active_tab().content,
            TabContent::Launcher
        ));
    }

    #[test]
    fn cancelling_chip_rename_restores_terminal_focus_without_leaking_escape() {
        let mut harness = harness();
        harness.run();
        let context = harness.ctx.clone();
        harness
            .state_mut()
            .state
            .dispatch(AppCommand::StartLocalSession, &context);
        harness.step();

        harness.get_by_label("Local Shell chip").click_secondary();
        harness.step();
        harness.get_by_label("Rename session").click();
        harness.step();
        let before_escape = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .input_sink
                .map_or(0, |diagnostics| diagnostics.byte_count),
            _ => panic!("rename must not change the active session"),
        };
        harness.key_press(egui::Key::Escape);
        // Text-selection visuals may request another frame after Escape; one
        // frame is sufficient to assert the application-owned focus result.
        harness.step();

        let after_escape = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .input_sink
                .map_or(0, |diagnostics| diagnostics.byte_count),
            _ => panic!("rename must not change the active session"),
        };
        // Escape must remain application-owned: canceling the rename must
        // not leak a stray escape byte into the terminal. Focus reporting
        // (DECSET ?1004) defaults to off in our own terminal core, but this
        // test drives a *real* local shell session, and on Windows ConPTY's
        // documented startup sequence unconditionally sends `\x1b[?1004h`
        // to enable focus tracking for the hosted process (see
        // https://learn.microsoft.com/en-us/windows/console/console-virtual-terminal-sequences
        // and ConPTY's own init-sequence behavior). Once that mode is on,
        // regaining terminal focus legitimately encodes a single `\x1b[I`
        // focus-in report (3 bytes) - that is correct VT protocol behavior,
        // not a leak, and only happens on real Windows sessions. A genuine
        // leaked Escape byte would show up as some *other*, smaller delta
        // (a lone 0x1b is 1 byte), so only accept exactly 0 or exactly the
        // legitimate focus-report length here.
        const FOCUS_IN_REPORT_BYTES: u64 = 3; // encoded length of "\x1b[I"
        let escape_delta = after_escape.saturating_sub(before_escape);
        assert!(
            escape_delta == 0 || escape_delta == FOCUS_IN_REPORT_BYTES,
            "Escape must remain application-owned: observed {escape_delta} unexpected \
             session-bound bytes (only a legitimate {FOCUS_IN_REPORT_BYTES}-byte DECSET \
             ?1004 focus-in report is expected when the real backend has focus reporting \
             enabled)"
        );

        harness.event(egui::Event::Text("Q".to_owned()));
        harness.step();
        let after_text = match &harness.state().state.active_tab().content {
            TabContent::Session(session) => session
                .view
                .diagnostics()
                .input_sink
                .map_or(0, |diagnostics| diagnostics.byte_count),
            _ => panic!("session must remain active"),
        };
        assert_eq!(
            after_text,
            before_escape + escape_delta + 1,
            "the keystroke right after cancelling rename must reach the terminal directly, confirming focus was restored"
        );
    }
}
