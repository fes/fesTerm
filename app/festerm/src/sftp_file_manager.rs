#[path = "sftp_file_manager/upload_inspection.rs"]
mod upload_inspection;

#[cfg(feature = "experimental-dev-tunnels")]
#[path = "sftp_file_manager/host_files.rs"]
mod host_files;

use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering},
        mpsc::{self, Receiver, Sender},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, SystemTime},
};

use crate::local_bind::{show_local_bind_draft, LocalBindDraft};
use crate::secret_input::SecretText;
use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Key, Layout, RichText, ScrollArea, Sense, TextEdit,
    Ui, WidgetInfo, WidgetType,
};
use festerm_config::{CredentialKind, LocalBindPolicy, SftpPaneOrderPreference};
use festerm_markdown::{MarkdownBounds, RemoteMarkdownSource, RemoteSourceOwner};
use festerm_secret_store::{SecretReference, SecretStore};
use festerm_session::HostKeyPrompt;
use festerm_ssh::{
    connect_gui_sftp_session, GuiSftpSessionConnectError, GuiSftpSessionConnectOutcome,
    HostIdentity, HostKeyDecisionResolver, SftpCollision, SftpCollisionDecision,
    SftpCollisionResolution, SftpCollisionScope, SftpDirectoryItem, SftpDirectorySnapshot,
    SftpEntryType, SftpLocation, SftpPath, SftpPathMetadata, SftpTransferDirection,
    SftpTransferEvent, SftpTransferId, SftpTransferManager, SftpTransferRequest, SftpTransferState,
    SshAuthentication, SshConnectionProfile, SshPrivateKey,
};
use festerm_ui_egui::{
    chrome::ChipStatus,
    controls::{action_button, action_button_enabled, text_field, ActionButtonRole},
    icon::{self, Icon},
    theme,
};
use zeroize::Zeroize;

/// How often the browsing session's worker checks that the remote
/// connection is still alive, so a dropped connection (network blip, VPN
/// hiccup, the host machine coming back from sleep, etc.) is detected and
/// silently reconnected in the background rather than only surfacing as a
/// failure the next time the user tries to navigate or run a command.
const SFTP_LIVENESS_CHECK_INTERVAL: Duration = Duration::from_secs(20);
const GUI_SFTP_COMMAND_CAPACITY: usize = 64;
const GUI_SFTP_EVENT_CAPACITY: usize = 128;
const GUI_SFTP_POLL_BUDGET: usize = 64;
const MAX_FINISHED_TRANSFER_HISTORY: usize = 128;

type WorkerEventSender = tokio::sync::mpsc::Sender<WorkerEvent>;
type WorkerEventReceiver = tokio::sync::mpsc::Receiver<WorkerEvent>;

type LocalDirectoryLoadResult = Result<(SftpDirectorySnapshot, Option<SftpPathMetadata>), String>;

pub(crate) struct LocalDirectoryLoadRequest {
    pub(crate) path: SftpPath,
    pub(crate) complete: Box<dyn FnOnce(LocalDirectoryLoadResult) + Send>,
}

struct LocalDirectoryLoadTask {
    path: SftpPath,
    run: Box<dyn FnOnce(&SftpPath) + Send>,
}

struct LocalDirectoryLoadShared {
    pending: Mutex<Option<LocalDirectoryLoadTask>>,
    wake: Condvar,
    shutdown: AtomicBool,
}

/// One bounded loader per local browser. A request already being read may
/// finish, while repeated navigation coalesces to only the newest pending
/// path instead of spawning an OS thread for every click.
pub(crate) struct LocalDirectoryLoader {
    shared: Arc<LocalDirectoryLoadShared>,
}

impl LocalDirectoryLoader {
    pub(crate) fn new(thread_name: String) -> Self {
        let shared = Arc::new(LocalDirectoryLoadShared {
            pending: Mutex::new(None),
            wake: Condvar::new(),
            shutdown: AtomicBool::new(false),
        });
        let worker_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name(thread_name)
            .spawn(move || loop {
                let request = {
                    let mut pending = worker_shared
                        .pending
                        .lock()
                        .expect("local directory loader lock is not poisoned");
                    while pending.is_none() && !worker_shared.shutdown.load(AtomicOrdering::Acquire)
                    {
                        pending = worker_shared
                            .wake
                            .wait(pending)
                            .expect("local directory loader lock is not poisoned");
                    }
                    if worker_shared.shutdown.load(AtomicOrdering::Acquire) {
                        return;
                    }
                    pending.take().expect("pending request was checked")
                };
                (request.run)(&request.path);
            })
            .expect("could not spawn local directory loader thread");
        Self { shared }
    }

    pub(crate) fn schedule(&self, request: LocalDirectoryLoadRequest) {
        self.schedule_task(LocalDirectoryLoadTask {
            path: request.path,
            run: Box::new(move |path| (request.complete)(local_snapshot_and_metadata(path))),
        });
    }

    fn schedule_task(&self, request: LocalDirectoryLoadTask) {
        *self
            .shared
            .pending
            .lock()
            .expect("local directory loader lock is not poisoned") = Some(request);
        self.shared.wake.notify_one();
    }

    #[cfg(test)]
    pub(crate) fn paused_for_test() -> Self {
        Self {
            shared: Arc::new(LocalDirectoryLoadShared {
                pending: Mutex::new(None),
                wake: Condvar::new(),
                shutdown: AtomicBool::new(false),
            }),
        }
    }

    #[cfg(test)]
    fn pending_path_for_test(&self) -> Option<SftpPath> {
        self.shared
            .pending
            .lock()
            .expect("local directory loader lock is not poisoned")
            .as_ref()
            .map(|request| request.path.clone())
    }

    #[cfg(test)]
    pub(crate) fn run_pending_for_test(&self) {
        let task = self
            .shared
            .pending
            .lock()
            .expect("local directory loader lock is not poisoned")
            .take()
            .expect("a local directory task must be pending");
        (task.run)(&task.path);
    }
}

impl Drop for LocalDirectoryLoader {
    fn drop(&mut self) {
        let guard = self
            .shared
            .pending
            .lock()
            .expect("local directory loader lock is not poisoned");
        self.shared.shutdown.store(true, AtomicOrdering::Release);
        drop(guard);
        self.shared.wake.notify_one();
    }
}

const SFTP_SECTION_GAP: f32 = 8.0;
const SFTP_PANE_OUTER_INSET: f32 = 4.0;
/// Width of every hairline rule fesTerm draws inside an SFTP pane: the pane's
/// own border and each internal divider.
///
/// This is load-bearing for layout, not just cosmetics. egui's
/// [`egui::Frame::total_margin`] adds `stroke.width` to a frame's margin, so a
/// bordered pane hands its children `pane_width - 2 * SFTP_HAIRLINE`. Sizing
/// those children to the pane's *outer* width instead is what previously
/// pushed the remote pane past the viewport, so every child width/height here
/// is derived from the constants below rather than sampled from
/// `ui.available_*` inside a frame.
const SFTP_HAIRLINE: f32 = 1.0;
const SFTP_PANE_INNER_PADDING: i8 = 0;
/// Radius of the pane/rail cards. The panes carry zero inner padding, so their
/// header and footer frames sit flush against this arc; both must repeat the
/// matching corners or their square fill paints over it and the card reads as
/// having its corner tips sliced off.
const SFTP_PANE_CORNER_RADIUS: u8 = 8;
const SFTP_PANE_HEADER_HEIGHT: f32 = 35.0;
const SFTP_PANE_TOOLBAR_HEIGHT: f32 = 39.0;
const SFTP_PANE_FILTER_ROW_HEIGHT: f32 = 37.0;
const SFTP_PANE_ACTION_ROW_HEIGHT: f32 = 30.0;
const SFTP_PANE_FOOTER_HEIGHT: f32 = 26.0;
const SFTP_TOOL_BUTTON_SIZE: f32 = 28.0;
const SFTP_BREADCRUMB_HEIGHT: f32 = 28.0;
const SFTP_FILTER_FIELD_HEIGHT: f32 = 26.0;
const SFTP_TABLE_HEADER_HEIGHT: f32 = 27.0;
pub(crate) const SFTP_TABLE_ROW_HEIGHT: f32 = 31.0;
pub(crate) const SFTP_TABLE_CELL_PADDING: f32 = 7.0;
/// Floors for the file table's metadata columns, in addition to the mockup's
/// 53/15/22/10 proportions. Wide enough for "4.0 KiB", "Yesterday" and
/// "Folder" plus each cell's 7px insets.
const SFTP_NAME_COLUMN_MIN_WIDTH: f32 = 120.0;
const SFTP_SIZE_COLUMN_MIN_WIDTH: f32 = 72.0;
const SFTP_MODIFIED_COLUMN_MIN_WIDTH: f32 = 104.0;
const SFTP_TYPE_COLUMN_MIN_WIDTH: f32 = 66.0;
/// Horizontal insets for the pane's fixed chrome rows, taken from the mockup:
/// `.fsftp-pane-head { padding: 0 11px }`, `.fsftp-toolbar { padding: 5px 7px }`
/// and `.fsftp-filterrow { padding: 5px 8px }`. Each row applies its value to
/// *both* edges; the right-hand inset used to be omitted, so the header's
/// status text and the filter field ran into the pane border.
///
/// The toolbar deliberately uses the filter row's 8px rather than the mockup's
/// 7px. The mockup can afford the 1px difference because its filter field is
/// followed by an overflow ("...") button, so the two fields never share an
/// edge. fesTerm has no such button, which leaves the breadcrumb and filter
/// fields stacked directly on top of each other -- where a 3px difference in
/// their right edges reads as a straightforward misalignment bug.
const SFTP_PANE_HEAD_PADDING: f32 = 11.0;
const SFTP_TOOLBAR_PADDING: f32 = 8.0;
const SFTP_FILTER_ROW_PADDING: f32 = 8.0;
/// Gap between the toolbar's navigation buttons and the breadcrumb field.
pub(crate) const SFTP_TOOLBAR_NAV_GAP: f32 = 2.0;
/// Mockup `.fsftp-pane-foot { padding: 0 9px; gap: 8px }`.
const SFTP_PANE_FOOTER_PADDING: f32 = 9.0;
const SFTP_PANE_FOOTER_GAP: f32 = 8.0;
/// Gap between a sortable column's label and its direction arrow.
const SFTP_SORT_INDICATOR_GAP: f32 = 4.0;
/// Fixed chrome above a pane's file table: header, divider, toolbar, divider,
/// filter row. The table gets whatever is left after this and the footer.
const SFTP_PANE_CHROME_HEIGHT: f32 = SFTP_PANE_HEADER_HEIGHT
    + SFTP_HAIRLINE
    + SFTP_PANE_TOOLBAR_HEIGHT
    + SFTP_HAIRLINE
    + SFTP_PANE_FILTER_ROW_HEIGHT
    + SFTP_PANE_ACTION_ROW_HEIGHT;
/// The shortest a pane can render: its fixed chrome, the table's column
/// header, and the footer, with a zero-height listing between them.
const SFTP_PANE_MIN_HEIGHT: f32 = SFTP_HAIRLINE * 2.0
    + SFTP_PANE_CHROME_HEIGHT
    + SFTP_TABLE_HEADER_HEIGHT
    + SFTP_HAIRLINE
    + SFTP_PANE_FOOTER_HEIGHT;
const SFTP_TRANSFER_RAIL_WIDTH: f32 = 76.0;
const SFTP_TRANSFER_RAIL_PADDING: f32 = 8.0;
const SFTP_TRANSFER_RAIL_BUTTON_GAP: f32 = 12.0;
const SFTP_TRANSFER_BUTTON_WIDTH: f32 = 54.0;
const SFTP_TRANSFER_BUTTON_HEIGHT: f32 = 57.0;
/// Height of the stacked (narrow) layout's transfer bar. The two buttons sit
/// side by side there, so one button's height plus the rail's padding and
/// border is all it needs.
const SFTP_NARROW_RAIL_HEIGHT: f32 =
    SFTP_TRANSFER_BUTTON_HEIGHT + SFTP_TRANSFER_RAIL_PADDING * 2.0 + SFTP_HAIRLINE * 2.0;

/// Whether the transfer rail runs down the gap between two side-by-side panes
/// or across the bottom of a single stacked pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TransferRailLayout {
    Vertical,
    Horizontal,
}
const SFTP_STATUS_DOT_SIZE: f32 = 7.0;
/// Left inset applied to the SFTP tab's toolbar heading/connection-state
/// text and the connection-error banner beneath it. Unlike the split-pane
/// body below (which deliberately has no `Frame` margin -- see
/// `split_view_min_width_matches_two_panes_and_rail`), this heading row
/// otherwise renders flush against the window's left edge since fesTerm's
/// tab content area has no ambient `CentralPanel` inner margin.
const SFTP_TOOLBAR_LEFT_PADDING: f32 = 12.0;
/// Breathing room around the "SFTP · <target>" heading, measured to the
/// *glyphs* rather than to the text row's box.
///
/// Two intrinsic offsets make a naive symmetric `add_space` look lopsided, and
/// they were the "padding on the bottom is noticeably larger than above it"
/// defect: the tab strip already leaves `SFTP_HEADING_INHERITED_TOP_GAP` above
/// the ascenders, and `ui.heading` reserves `SFTP_HEADING_TEXT_DESCENT` of
/// unused descent below the baseline. Subtracting each from the target gap is
/// what makes the heading sit optically centred in its band; before this the
/// gaps measured 5.8px above against 12.5px below.
const SFTP_HEADING_GAP: f32 = 9.0;
const SFTP_HEADING_INHERITED_TOP_GAP: f32 = 5.8;
const SFTP_HEADING_TEXT_DESCENT: f32 = 4.5;
/// Leading gap the tab body already places above its first widget (measured
/// at ppp 2.25 with no heading row present). Subtracted from the pane row's
/// top inset so the row is framed by `SFTP_PANE_OUTER_INSET` on all four
/// sides rather than being 1px tighter at the top than at the bottom.
const SFTP_TAB_BODY_LEADING_GAP: f32 = 3.1;
/// Minimum usable width for a single Local/Remote pane before its table
/// columns and breadcrumb start clipping. Matches the mockup's `.fsftp-pane`
/// intent (which itself imposes no hard floor, `min-width: 0`, relying on
/// its grid to distribute space) while keeping fesTerm's columns legible.
const SFTP_PANE_MIN_WIDTH: f32 = 280.0;
/// The narrowest content width at which two panes (each at their minimum
/// width), the transfer rail, and the intentional outer/inter-pane gaps can
/// be shown side by side.
/// Derived directly from [`SFTP_PANE_MIN_WIDTH`] and [`SFTP_TRANSFER_RAIL_WIDTH`]
/// so the "switch to single-pane" breakpoint always stays consistent with
/// the actual space the split-pane layout needs, rather than an arbitrary
/// cutoff that could leave the split view unreachable at common window
/// sizes (see issue #121).
const SFTP_SPLIT_VIEW_MIN_WIDTH: f32 = SFTP_PANE_MIN_WIDTH * 2.0
    + SFTP_TRANSFER_RAIL_WIDTH
    + SFTP_SECTION_GAP * 2.0
    + SFTP_PANE_OUTER_INSET * 2.0;

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
struct SftpVisualSpec {
    pane_header_height: f32,
    pane_toolbar_height: f32,
    pane_filter_row_height: f32,
    pane_footer_height: f32,
    toolbar_button_size: f32,
    breadcrumb_height: f32,
    filter_field_height: f32,
    table_header_height: f32,
    table_row_height: f32,
    transfer_rail_width: f32,
    transfer_button_width: f32,
    transfer_button_height: f32,
}

#[cfg_attr(not(test), allow(dead_code))]
const SFTP_VISUAL_SPEC: SftpVisualSpec = SftpVisualSpec {
    pane_header_height: SFTP_PANE_HEADER_HEIGHT,
    pane_toolbar_height: SFTP_PANE_TOOLBAR_HEIGHT,
    pane_filter_row_height: SFTP_PANE_FILTER_ROW_HEIGHT,
    pane_footer_height: SFTP_PANE_FOOTER_HEIGHT,
    toolbar_button_size: SFTP_TOOL_BUTTON_SIZE,
    breadcrumb_height: SFTP_BREADCRUMB_HEIGHT,
    filter_field_height: SFTP_FILTER_FIELD_HEIGHT,
    table_header_height: SFTP_TABLE_HEADER_HEIGHT,
    table_row_height: SFTP_TABLE_ROW_HEIGHT,
    transfer_rail_width: SFTP_TRANSFER_RAIL_WIDTH,
    transfer_button_width: SFTP_TRANSFER_BUTTON_WIDTH,
    transfer_button_height: SFTP_TRANSFER_BUTTON_HEIGHT,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SftpTextRole {
    PaneLabel,
    PaneMeta,
    Breadcrumb,
    Filter,
    TableHeader,
    TableBody,
    TableMetadata,
    Footer,
    TransferButton,
    TransferMeta,
    DialogTitle,
    DialogBody,
    DialogMeta,
}

pub(crate) fn font_for_text_role(role: SftpTextRole) -> FontId {
    match role {
        SftpTextRole::PaneLabel => FontId::new(11.0, FontFamily::Proportional),
        SftpTextRole::PaneMeta => FontId::new(10.0, FontFamily::Monospace),
        SftpTextRole::Breadcrumb => FontId::new(10.0, FontFamily::Monospace),
        SftpTextRole::Filter => FontId::new(10.0, FontFamily::Proportional),
        SftpTextRole::TableHeader => FontId::new(11.0, FontFamily::Proportional),
        SftpTextRole::TableBody => FontId::new(11.0, FontFamily::Proportional),
        SftpTextRole::TableMetadata => FontId::new(11.0, FontFamily::Monospace),
        SftpTextRole::Footer => FontId::new(10.0, FontFamily::Proportional),
        SftpTextRole::TransferButton => FontId::new(9.0, FontFamily::Proportional),
        SftpTextRole::TransferMeta => FontId::new(10.0, FontFamily::Proportional),
        SftpTextRole::DialogTitle => FontId::new(15.0, FontFamily::Proportional),
        SftpTextRole::DialogBody => FontId::new(12.0, FontFamily::Proportional),
        SftpTextRole::DialogMeta => FontId::new(10.0, FontFamily::Monospace),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SftpFileManagerLaunchTarget {
    pub(crate) label: String,
    pub(crate) username: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) profile_id: Option<String>,
    pub(crate) stored_credential_kind: Option<CredentialKind>,
    pub(crate) known_host_persisted: bool,
    pub(crate) local_bind_policy: LocalBindPolicy,
}

impl SftpFileManagerLaunchTarget {
    pub(crate) fn connection_profile(&self) -> Result<SshConnectionProfile, String> {
        let identity =
            HostIdentity::new(&self.host, self.port).map_err(|error| error.to_string())?;
        let size = festerm_session::TerminalSize::new(80, 24)
            .expect("default GUI SFTP terminal size is valid");
        if self.local_bind_policy == LocalBindPolicy::Ask {
            return Err("Choose Automatic or a fixed source address before connecting.".to_owned());
        }
        SshConnectionProfile::new(
            identity,
            self.username.clone(),
            SshConnectionProfile::DEFAULT_TERMINAL_TYPE,
            size,
        )
        .and_then(|profile| profile.with_local_bind_address(self.local_bind_policy.fixed_address()))
        .map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
pub(crate) enum SftpFileManagerAuthentication {
    Password(String),
    PrivateKey {
        key_text: String,
        passphrase: Option<String>,
    },
    StoredPassword {
        store: Arc<dyn SecretStore>,
        reference: Arc<SecretReference>,
    },
    StoredPrivateKey {
        store: Arc<dyn SecretStore>,
        reference: Arc<SecretReference>,
    },
}

impl std::fmt::Debug for SftpFileManagerAuthentication {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Password(_) => {
                formatter.write_str("SftpFileManagerAuthentication::Password([REDACTED])")
            }
            Self::PrivateKey { .. } => {
                formatter.write_str("SftpFileManagerAuthentication::PrivateKey([REDACTED])")
            }
            Self::StoredPassword { .. } => {
                formatter.write_str("SftpFileManagerAuthentication::StoredPassword([REDACTED])")
            }
            Self::StoredPrivateKey { .. } => {
                formatter.write_str("SftpFileManagerAuthentication::StoredPrivateKey([REDACTED])")
            }
        }
    }
}

impl Drop for SftpFileManagerAuthentication {
    fn drop(&mut self) {
        match self {
            Self::Password(password) => password.zeroize(),
            Self::PrivateKey {
                key_text,
                passphrase,
            } => {
                key_text.zeroize();
                if let Some(passphrase) = passphrase {
                    passphrase.zeroize();
                }
            }
            Self::StoredPassword { .. } | Self::StoredPrivateKey { .. } => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum AuthMode {
    #[default]
    Password,
    PrivateKey,
}

struct SecretWidgetState {
    widget_id: egui::Id,
    widget_context: Option<egui::Context>,
}

impl Default for SecretWidgetState {
    fn default() -> Self {
        static NEXT_AUTHENTICATION_FORM_ID: AtomicU64 = AtomicU64::new(1);

        Self {
            widget_id: egui::Id::new((
                "sftp-file-manager-authentication",
                NEXT_AUTHENTICATION_FORM_ID.fetch_add(1, AtomicOrdering::Relaxed),
            )),
            widget_context: None,
        }
    }
}

impl SecretWidgetState {
    fn password_widget_id(&self) -> egui::Id {
        self.widget_id.with("password")
    }

    fn private_key_widget_id(&self) -> egui::Id {
        self.widget_id.with("private-key")
    }

    fn passphrase_widget_id(&self) -> egui::Id {
        self.widget_id.with("passphrase")
    }

    fn clear(&self) {
        let Some(context) = &self.widget_context else {
            return;
        };
        context.data_mut(|data| {
            for id in [
                self.password_widget_id(),
                self.private_key_widget_id(),
                self.passphrase_widget_id(),
            ] {
                if let Some(mut state) = data.get_persisted::<egui::text_edit::TextEditState>(id) {
                    state.clear_undoer_with(|(_, text)| text.zeroize());
                }
                data.remove::<egui::text_edit::TextEditState>(id);
            }
        });
    }
}

impl Drop for SecretWidgetState {
    fn drop(&mut self) {
        self.clear();
    }
}

#[derive(Default)]
pub(crate) struct AuthenticationFormState {
    key_import: crate::key_file_import::Binding,
    secret_widgets: SecretWidgetState,
    /// Immutable launch identity this draft belongs to. The state is normally
    /// owned by one authentication-tab content instance, but this binding is
    /// also a fail-closed guard against any future in-place target mutation.
    bound_target: Option<SftpFileManagerLaunchTarget>,
    password: SecretText,
    private_key: SecretText,
    passphrase: SecretText,
    mode: AuthMode,
    feedback: Option<String>,
    /// Destination fields are only meaningful (and only shown as editable)
    /// for an ad-hoc, not-saved-profile destination -- see
    /// `show_authentication_required`. Initialized once from `target` the
    /// first time this state is created, then left alone so the user's
    /// edits survive across frames.
    destination_initialized: bool,
    username: String,
    host: String,
    port: String,
    source: LocalBindDraft,
    /// One-shot request to focus the credential field for the current
    /// [`AuthMode`], armed whenever this screen is entered (including a
    /// return trip through "Edit connection…" after a failure) and whenever
    /// the mode changes. Arriving here always means "the connection needs a
    /// secret", so the secret box -- not the first widget in tab order -- is
    /// what should be ready to type into. It has to be one-shot: calling
    /// `request_focus` every frame would trap focus and break Tab.
    focus_secret: bool,
    /// Pass number of the most recent frame this screen rendered on, used to
    /// tell "still here" from "just came back". A gap means the tab showed
    /// something else in between (the connecting spinner, a failure notice,
    /// the host-key prompt), which counts as a fresh arrival.
    last_rendered_pass: Option<u64>,
}

impl AuthenticationFormState {
    fn observe_key_import(&mut self, context: &egui::Context) {
        crate::key_file_import::route(context, self.key_import.route());
        self.key_import.observe((
            &self.username,
            &self.host,
            &self.port,
            self.mode as u8,
            self.source
                .saved_policy()
                .ok()
                .map(|policy| format!("{policy:?}")),
        ));
    }

    fn finish_key_import(&mut self, context: &egui::Context, submitted: bool) {
        self.observe_key_import(context);
        if submitted {
            self.key_import.changed();
        }
        if let Some(result) = crate::key_file_import::take(context, &self.key_import) {
            match result {
                Ok(text) => {
                    self.private_key.clear();
                    egui::TextBuffer::insert_text(
                        &mut self.private_key,
                        &text,
                        egui::text::CharIndex(0),
                    );
                }
                Err(message) => self.feedback = Some(message.to_owned()),
            }
        }
    }

    fn password_widget_id(&self) -> egui::Id {
        self.secret_widgets.password_widget_id()
    }

    fn private_key_widget_id(&self) -> egui::Id {
        self.secret_widgets.private_key_widget_id()
    }

    fn passphrase_widget_id(&self) -> egui::Id {
        self.secret_widgets.passphrase_widget_id()
    }
}

#[cfg(test)]
impl AuthenticationFormState {
    pub(crate) fn sensitive_draft_for_test(&self) -> (&str, &str, &str, bool) {
        (
            self.password.as_str(),
            self.private_key.as_str(),
            self.passphrase.as_str(),
            self.mode == AuthMode::PrivateKey,
        )
    }

    pub(crate) fn is_pristine_for_test(&self) -> bool {
        self.password.is_empty()
            && self.private_key.is_empty()
            && self.passphrase.is_empty()
            && self.mode == AuthMode::Password
            && self.feedback.is_none()
    }

    pub(crate) fn sensitive_widget_ids_for_test(&self) -> [egui::Id; 3] {
        [
            self.password_widget_id(),
            self.private_key_widget_id(),
            self.passphrase_widget_id(),
        ]
    }
}

/// Parses the (possibly user-edited) destination fields and always applies
/// the source-address choice. Saved-profile destinations keep their
/// destination metadata but still resolve the per-launch source selection.
fn resolve_edited_target(
    target: &SftpFileManagerLaunchTarget,
    state: &AuthenticationFormState,
) -> Result<SftpFileManagerLaunchTarget, String> {
    let local_bind_policy = state.source.resolved()?.policy();
    if target.profile_id.is_some() {
        let mut target = target.clone();
        target.local_bind_policy = local_bind_policy;
        return Ok(target);
    }
    let username = state.username.trim();
    if username.is_empty() {
        return Err("Enter a username.".to_owned());
    }
    let host = state.host.trim();
    if host.is_empty() {
        return Err("Enter a host.".to_owned());
    }
    let port = state
        .port
        .trim()
        .parse::<u16>()
        .map_err(|_| "Port must be a number between 1 and 65535.".to_owned())?;
    // The host or port may have just changed (that's the whole point of
    // "Edit connection…"), so any previously-known host-key trust no
    // longer necessarily applies; only keep it when the destination is
    // unchanged from what it was originally.
    let known_host_persisted =
        target.known_host_persisted && host == target.host && port == target.port;
    Ok(SftpFileManagerLaunchTarget {
        label: format!("{username}@{host}"),
        username: username.to_owned(),
        host: host.to_owned(),
        port,
        profile_id: None,
        stored_credential_kind: None,
        known_host_persisted,
        local_bind_policy,
    })
}

pub(crate) fn show_authentication_required(
    ui: &mut Ui,
    tab_id: crate::tabs::TabId,
    target: &SftpFileManagerLaunchTarget,
    return_to_profiles: bool,
    state: &mut AuthenticationFormState,
) -> Option<crate::tabs::AppCommand> {
    match state.bound_target.as_ref() {
        None => state.bound_target = Some(target.clone()),
        Some(bound_target) if bound_target != target => {
            *state = AuthenticationFormState {
                bound_target: Some(target.clone()),
                ..Default::default()
            };
        }
        Some(_) => {}
    }
    if state.secret_widgets.widget_context.is_none() {
        state.secret_widgets.widget_context = Some(ui.ctx().clone());
    }
    if !state.destination_initialized {
        state.username = target.username.clone();
        state.host = target.host.clone();
        state.port = target.port.to_string();
        state.source = LocalBindDraft::from_policy(target.local_bind_policy);
        state.destination_initialized = true;
    }
    state.observe_key_import(ui.ctx());
    let pass = ui.ctx().cumulative_pass_nr();
    // Consecutive passes mean the user never left; anything else means this
    // screen was just (re)entered.
    if state.last_rendered_pass != Some(pass.saturating_sub(1)) {
        state.focus_secret = true;
    }
    state.last_rendered_pass = Some(pass);
    let mut command = None;
    crate::screens::show_bounded_content_scroll(ui, ("gui_sftp_setup", tab_id), |ui| {
        egui::Frame::new()
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.heading("Open GUI SFTP");
                if !return_to_profiles
                    && (action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked()
                        || ui.input(|input| input.key_pressed(egui::Key::Escape)))
                {
                    command = Some(crate::tabs::AppCommand::CancelConnectionSetup { tab_id });
                    return;
                }
                if target.profile_id.is_some() {
                    ui.label(format!(
                        "Destination: {}@{}:{}",
                        target.username, target.host, target.port
                    ));
                } else {
                    // Editable, unlike a saved profile's destination: this
                    // is the surface a failed connection's "Edit
                    // connection…" action sends the user back to, so a
                    // typo'd host/port/username can be fixed here instead
                    // of only ever being able to retry the exact same
                    // (possibly wrong) destination.
                    ui.label("Destination");
                    ui.horizontal(|ui| {
                        ui.label("Username");
                        if ui.add(
                            TextEdit::singleline(&mut state.username).desired_width(120.0),
                        ).changed() { state.key_import.changed(); }
                        ui.label("Host");
                        if ui.add(TextEdit::singleline(&mut state.host).desired_width(160.0)).changed() { state.key_import.changed(); }
                        ui.label("Port");
                        if ui.add(TextEdit::singleline(&mut state.port).desired_width(60.0)).changed() { state.key_import.changed(); }
                    });
                }
                ui.add_space(10.0);
                show_local_bind_draft(
                    ui,
                    &mut state.source,
                    false,
                    ("gui_sftp_source", tab_id),
                );
                if !target.known_host_persisted {
                    ui.label(
                        "If this host is new or its key changed, fesTerm will pause for host-key verification before opening the file manager.",
                    );
                }
                ui.add_space(10.0);
                let previous_mode = state.mode;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut state.mode, AuthMode::Password, "Password");
                    ui.radio_value(&mut state.mode, AuthMode::PrivateKey, "Private key");
                });
                if state.mode != previous_mode {
                    state.focus_secret = true;
                }
                ui.add_space(6.0);
                // Read-and-clear: the flag is consumed by whichever field
                // this frame's mode renders, so the other mode's field
                // doesn't inherit a stale request when the user switches.
                let focus_secret = std::mem::take(&mut state.focus_secret);
                let mut enter_pressed = false;
                let password_widget_id = state.password_widget_id();
                let private_key_widget_id = state.private_key_widget_id();
                let passphrase_widget_id = state.passphrase_widget_id();
                match state.mode {
                    AuthMode::Password => {
                        ui.label("Password");
                        let response = ui.add(
                            TextEdit::singleline(&mut state.password)
                                .password(true)
                                .sensitive(true)
                                .id(password_widget_id),
                        );
                        if focus_secret {
                            response.request_focus();
                        }
                        enter_pressed |= response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    }
                    AuthMode::PrivateKey => {
                        ui.label("OpenSSH private key (hidden)");
                        // The key box, not the passphrase, is the field the
                        // user still has to fill in this mode.
                        let key_response = ui.add(
                            TextEdit::multiline(&mut state.private_key)
                                .sensitive(true)
                                .desired_rows(8)
                                .id(private_key_widget_id),
                        );
                        if key_response.changed() { state.key_import.changed(); }
                        crate::key_file_import::button(ui, &state.key_import);
                        if focus_secret {
                            key_response.request_focus();
                        }
                        ui.small(format!(
                            "{} characters · {} lines",
                            state.private_key.as_str().chars().count(),
                            state.private_key.as_str().lines().count().max(1)
                        ));
                        ui.label("Passphrase (optional)");
                        let response = ui.add(
                            TextEdit::singleline(&mut state.passphrase)
                                .password(true)
                                .sensitive(true)
                                .id(passphrase_widget_id),
                        );
                        if response.changed() { state.key_import.changed(); }
                        enter_pressed |= response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    }
                }
                if let Some(feedback) = &state.feedback {
                    ui.colored_label(theme::STATUS_ERROR, feedback);
                }
                ui.add_space(10.0);
                if let (Some(_profile_id), Some(kind)) =
                    (&target.profile_id, target.stored_credential_kind)
                {
                    let label = match kind {
                        CredentialKind::Password => "Use stored password",
                        CredentialKind::PrivateKey => "Use stored private key",
                    };
                    if action_button(ui, ActionButtonRole::Secondary, label).clicked() {
                        match resolve_edited_target(target, state) {
                            Ok(target) => {
                                command = Some(
                                    crate::tabs::AppCommand::StartStoredSftpFileManagerProfile {
                                        target,
                                    },
                                );
                                state.feedback = None;
                            }
                            Err(feedback) => state.feedback = Some(feedback),
                        }
                    }
                    ui.add_space(6.0);
                }
                let connect = action_button(ui, ActionButtonRole::Accent, "Open SFTP file manager");
                if connect.clicked() || enter_pressed {
                    state.key_import.changed();
                    match resolve_edited_target(target, state) {
                        Err(feedback) => {
                            state.feedback = Some(feedback);
                        }
                        Ok(target) => {
                            let authentication = match state.mode {
                                AuthMode::Password if state.password.is_empty() => {
                                    state.feedback = Some("Enter a password.".to_owned());
                                    None
                                }
                                AuthMode::Password => Some(
                                    SftpFileManagerAuthentication::Password(state.password.take()),
                                ),
                                AuthMode::PrivateKey
                                    if state.private_key.as_str().trim().is_empty() =>
                                {
                                    state.feedback =
                                        Some("Paste an OpenSSH private key.".to_owned());
                                    None
                                }
                                AuthMode::PrivateKey => {
                                    Some(SftpFileManagerAuthentication::PrivateKey {
                                        key_text: state.private_key.take(),
                                        passphrase: (!state.passphrase.is_empty())
                                            .then(|| state.passphrase.take()),
                                    })
                                }
                            };
                            if let Some(authentication) = authentication {
                                state.feedback = None;
                                command =
                                    Some(crate::tabs::AppCommand::StartSftpFileManager {
                                        target,
                                        authentication,
                                    });
                            }
                        }
                    }
                }
                if return_to_profiles
                    && (action_button(ui, ActionButtonRole::Secondary, "Back to Profiles").clicked()
                        || ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                        }))
                {
                    *state = AuthenticationFormState::default();
                    command = Some(crate::tabs::AppCommand::OpenProfiles);
                }
            });
        });
    });
    state.finish_key_import(ui.ctx(), command.is_some());
    command
}

#[derive(Clone, Debug)]
struct PendingHostKeyDecision {
    prompt: HostKeyPrompt,
    resolver: HostKeyDecisionResolver,
}

/// Tracks an in-flight `WorkerCommand::ReadMarkdownSnapshot` so a stale
/// response (from a since-abandoned double-click) can be told apart from
/// the request the user is actually still waiting on -- see
/// `WorkerEvent::MarkdownSnapshotLoaded`/`Failed`.
struct PendingMarkdownRequest {
    request_id: u64,
    #[allow(dead_code)]
    path: String,
}

/// A fetched remote Markdown snapshot waiting to be turned into an
/// `AppCommand::OpenRemoteMarkdownSnapshot` on the next `show()` call --
/// see `SftpFileManagerTab::show`.
struct PendingMarkdownOpen {
    source: RemoteMarkdownSource,
    display_path: String,
    content: Vec<u8>,
}

fn host_key_destination(target: &SftpFileManagerLaunchTarget) -> String {
    format!("{}@{}:{}", target.username, target.host, target.port)
}

fn host_key_host_port(prompt: &HostKeyPrompt) -> String {
    format!("{}:{}", prompt.host(), prompt.port())
}

fn show_unknown_host_key_prompt(
    ui: &mut Ui,
    tab_id: crate::tabs::TabId,
    target: &SftpFileManagerLaunchTarget,
    prompt: &HostKeyPrompt,
) -> Option<crate::tabs::AppCommand> {
    let mut command = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.heading("Open GUI SFTP");
                ui.label(format!("Destination: {}", host_key_destination(target)));
                ui.add_space(10.0);
                ui.label(format!(
                    "The authenticity of host '{}' can't be established.",
                    host_key_host_port(prompt)
                ));
                ui.label(format!(
                    "ED25519 key fingerprint is {}.",
                    prompt.sha256_fingerprint()
                ));
                ui.label("Are you sure you want to continue connecting?");
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if action_button(ui, ActionButtonRole::Secondary, "Reject").clicked() {
                        command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                            tab: tab_id,
                            decision: crate::tabs::HostKeyTrustDecision::Reject,
                        });
                    }
                    if action_button(ui, ActionButtonRole::Secondary, "Accept Once").clicked() {
                        command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                            tab: tab_id,
                            decision: crate::tabs::HostKeyTrustDecision::AcceptOnce,
                        });
                    }
                    if action_button(ui, ActionButtonRole::Secondary, "Accept and Remember").clicked() {
                        command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                            tab: tab_id,
                            decision: crate::tabs::HostKeyTrustDecision::AcceptAndPersist,
                        });
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(
                    "Accept Once applies only to this GUI SFTP connection attempt. Accept and Remember saves the fingerprint for future SSH and SFTP connections.",
                ).small().color(theme::TEXT_MUTED));
            });
        });
    command
}

fn show_changed_host_key_prompt(
    ui: &mut Ui,
    tab_id: crate::tabs::TabId,
    target: &SftpFileManagerLaunchTarget,
    prompt: &HostKeyPrompt,
) -> Option<crate::tabs::AppCommand> {
    let state_id = ui.id().with(("gui_sftp_changed_host_key_state", tab_id));
    let mut typed: String = ui.data_mut(|data| data.get_temp(state_id).unwrap_or_default());
    let mut command = None;

    egui::Frame::new()
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.heading("Open GUI SFTP");
                ui.label(format!("Destination: {}", host_key_destination(target)));
                ui.add_space(10.0);
                ui.colored_label(
                    theme::STATUS_ERROR,
                    "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @",
                );
                ui.label(format!(
                    "The key previously trusted for '{}' was {}.",
                    host_key_host_port(prompt),
                    prompt
                        .previously_trusted_fingerprint()
                        .unwrap_or_default()
                ));
                ui.label(format!(
                    "The server now presents a different key: {}.",
                    prompt.sha256_fingerprint()
                ));
                ui.label(
                    "This could mean someone is intercepting this connection, or the host's key was legitimately changed.",
                );
                ui.label(
                    "Type 'yes' and press Enter to replace the trusted key and continue, or press Escape to cancel.",
                );
                let response = ui.add(
                    TextEdit::singleline(&mut typed)
                        .hint_text("Type yes to continue")
                        .desired_width(220.0),
                );
                let submit = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if submit && typed == "yes" {
                    command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                        tab: tab_id,
                        decision: crate::tabs::HostKeyTrustDecision::AcceptAndPersist,
                    });
                } else if submit {
                    command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                        tab: tab_id,
                        decision: crate::tabs::HostKeyTrustDecision::Reject,
                    });
                }
                if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked()
                    || ui.input(|input| input.key_pressed(Key::Escape))
                {
                    command = Some(crate::tabs::AppCommand::ResolveHostKeyTrust {
                        tab: tab_id,
                        decision: crate::tabs::HostKeyTrustDecision::Reject,
                    });
                }
            });
        });
    ui.data_mut(|data| data.insert_temp(state_id, typed));
    command
}

fn show_host_key_prompt(
    ui: &mut Ui,
    tab_id: crate::tabs::TabId,
    target: &SftpFileManagerLaunchTarget,
    prompt: &HostKeyPrompt,
) -> Option<crate::tabs::AppCommand> {
    if prompt.is_key_change() {
        show_changed_host_key_prompt(ui, tab_id, target, prompt)
    } else {
        show_unknown_host_key_prompt(ui, tab_id, target, prompt)
    }
}

/// Which recovery action (if any) the user requested from
/// [`show_connection_status_banner_ui`]. Kept as a separate, pure-`Ui`
/// function (rather than a method taking `&mut SftpFileManagerTab`
/// directly) so the banner's rendering/labels stay unit-testable without
/// needing a live worker/tab -- see `failed_connection_banner_*` tests.
#[derive(Default)]
struct ConnectionStatusBannerAction {
    retry: bool,
    edit_connection: bool,
}

fn show_connection_status_banner_ui(
    ui: &mut Ui,
    connection_state: &SftpConnectionState,
    retry_label: &str,
    show_edit: bool,
) -> ConnectionStatusBannerAction {
    let mut action = ConnectionStatusBannerAction::default();
    if let SftpConnectionState::Failed { summary, details }
    | SftpConnectionState::Disconnected { summary, details } = connection_state
    {
        let is_failed = matches!(connection_state, SftpConnectionState::Failed { .. });
        ui.horizontal(|ui| {
            ui.add_space(SFTP_TOOLBAR_LEFT_PADDING);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(theme::STATUS_ERROR, summary);
                    ui.add_space(8.0);
                    if ui.small_button(retry_label).clicked() {
                        action.retry = true;
                    }
                    if is_failed && show_edit {
                        ui.add_space(4.0);
                        if ui.small_button("Edit connection…").clicked() {
                            action.edit_connection = true;
                        }
                    }
                });
                if !details.is_empty() {
                    ui.label(RichText::new(details).small().color(theme::TEXT_MUTED));
                }
            });
        });
    }
    action
}

/// Shown in place of the local/remote browser panes before the very first
/// successful connect (see `SftpFileManagerTab::has_connected_once`).
/// There's nothing meaningful to browse yet, so we avoid flashing empty or
/// stale-looking panes while connecting or after an initial connect
/// failure -- the toolbar/banner above already show status and, on
/// failure, the Retry/Edit connection… actions.
fn show_pre_connect_placeholder(ui: &mut Ui, connection_state: &SftpConnectionState) {
    let message = match connection_state {
        SftpConnectionState::Connecting => "Connecting…",
        SftpConnectionState::AwaitingHostKey => "Waiting for host key trust decision…",
        SftpConnectionState::Ready => return,
        SftpConnectionState::Failed { .. } => "Connection failed.",
        SftpConnectionState::Disconnected { .. } => "Disconnected.",
    };
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        if matches!(connection_state, SftpConnectionState::Connecting) {
            ui.spinner();
            ui.add_space(8.0);
        }
        ui.label(RichText::new(message).color(theme::TEXT_MUTED));
    });
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SftpSortColumn {
    Name,
    Size,
    Modified,
    Type,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SftpSortState {
    pub(crate) column: SftpSortColumn,
    pub(crate) descending: bool,
}

impl Default for SftpSortState {
    fn default() -> Self {
        Self {
            column: SftpSortColumn::Name,
            descending: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum PaneFocus {
    Local,
    Remote,
}

/// egui `DragAndDrop` payload for an in-progress pane-to-pane drag (issue
/// #137). Carries only the source pane: the actual items transferred are
/// read from that pane's *current* selection when the drop lands, the same
/// selection `queue_transfer` already uses for the toolbar/rail buttons, so
/// there is no separate snapshot to keep in sync with selection changes
/// during the drag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct SftpPaneDragPayload {
    source: PaneFocus,
}

/// Whether a pane-to-pane drag payload that originated in `source` and was
/// released while hovering `dropped_on` should enqueue a transfer. Extracted
/// as its own pure function -- rather than inlined as a `!=` comparison at
/// the drop site -- so a regression that flips the comparison (re-queueing
/// a same-pane drop as a no-op, or treating a same-pane drop as a transfer)
/// is caught directly by a unit test instead of only by a full render pass.
fn pane_drop_should_transfer(source: PaneFocus, dropped_on: PaneFocus) -> bool {
    source != dropped_on
}

impl PaneFocus {
    fn opposite(self) -> Self {
        match self {
            Self::Local => Self::Remote,
            Self::Remote => Self::Local,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Remote => "Remote",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SftpPaneState {
    pub(crate) current_path: SftpPath,
    pub(crate) previous_valid_path: SftpPath,
    pub(crate) snapshot: Option<SftpDirectorySnapshot>,
    pub(crate) directory_metadata: Option<SftpPathMetadata>,
    pub(crate) filter: String,
    pub(crate) sort: SftpSortState,
    pub(crate) selected_paths: BTreeSet<String>,
    pub(crate) selected_anchor: Option<String>,
    pub(crate) cursor_path: Option<String>,
    pub(crate) history: Vec<SftpPath>,
    history_scroll_offsets: Vec<f32>,
    pub(crate) scroll_offset: f32,
    previous_valid_scroll_offset: f32,
    pub(crate) loading: bool,
    pub(crate) stale: bool,
    pub(crate) error: Option<String>,
    pub(crate) details: Option<String>,
    pub(crate) editing_path: bool,
    pub(crate) path_text: String,
    pub(crate) path_focus_requested: bool,
    pub(crate) filter_focus_requested: bool,
    pub(crate) pending_request_id: u64,
    entry_name_keys: Vec<String>,
    visible_entries_cache: Option<Arc<[SftpDirectoryItem]>>,
}

impl SftpPaneState {
    pub(crate) fn new(path: SftpPath) -> Self {
        let path_text = path.display();
        Self {
            current_path: path.clone(),
            previous_valid_path: path.clone(),
            snapshot: None,
            directory_metadata: None,
            filter: String::new(),
            sort: SftpSortState::default(),
            selected_paths: BTreeSet::new(),
            selected_anchor: None,
            cursor_path: None,
            // Seed the back/forward history with the pane's starting
            // directory. Without this, the very first navigation away
            // (via a breadcrumb click, opening a folder, or "up") pushes
            // that destination in as the *only* history entry, leaving
            // no previous stack entry for Back to restore.
            history: vec![path.clone()],
            history_scroll_offsets: vec![0.0],
            scroll_offset: 0.0,
            previous_valid_scroll_offset: 0.0,
            loading: true,
            stale: false,
            error: None,
            details: None,
            editing_path: false,
            path_text,
            path_focus_requested: false,
            filter_focus_requested: false,
            pending_request_id: 0,
            entry_name_keys: Vec::new(),
            visible_entries_cache: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_local_display_root_for_gallery(&mut self, display_root: PathBuf) {
        let root = SftpPath::local(display_root);
        self.current_path = root.clone();
        self.previous_valid_path = root.clone();
        self.path_text = root.display().to_string();
        if let Some(snapshot) = &mut self.snapshot {
            snapshot.path = root.clone();
            for entry in &mut snapshot.entries {
                entry.path = root.join_child(&entry.name);
            }
        }
    }

    fn selected_items(&mut self) -> Vec<SftpDirectoryItem> {
        let selected_paths = self.selected_paths.clone();
        self.visible_entries()
            .iter()
            .filter(|item| selected_paths.contains(&path_key(&item.path)))
            .cloned()
            .collect()
    }

    fn selected_count(&self) -> usize {
        self.selected_paths.len()
    }

    fn selected_total_size(&self) -> Option<u64> {
        if self.selected_paths.is_empty() || self.stale {
            return None;
        }
        let snapshot = self.snapshot.as_ref()?;
        if snapshot.path != self.current_path {
            return None;
        }
        let mut total = 0_u64;
        let mut found = 0;
        for entry in &snapshot.entries {
            if self.selected_paths.contains(&path_key(&entry.path)) {
                total = total.checked_add(entry.size?)?;
                found += 1;
            }
        }
        (found == self.selected_paths.len()).then_some(total)
    }

    fn item_count(&self) -> usize {
        self.snapshot
            .as_ref()
            .map(|snapshot| snapshot.entries.len())
            .unwrap_or_default()
    }

    pub(crate) fn visible_entries(&mut self) -> Arc<[SftpDirectoryItem]> {
        if self.visible_entries_cache.is_none() {
            let filter = self.filter.trim().to_ascii_lowercase();
            let mut indices = self
                .snapshot
                .as_ref()
                .map(|snapshot| {
                    snapshot
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| {
                            filter.is_empty()
                                || self.entry_name_keys[*index].contains(filter.as_str())
                        })
                        .map(|(index, _)| index)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if let Some(snapshot) = &self.snapshot {
                indices.sort_by(|left, right| {
                    compare_items_with_keys(
                        &snapshot.entries[*left],
                        &self.entry_name_keys[*left],
                        &snapshot.entries[*right],
                        &self.entry_name_keys[*right],
                        self.sort,
                    )
                });
                self.visible_entries_cache = Some(
                    indices
                        .into_iter()
                        .map(|index| snapshot.entries[index].clone())
                        .collect(),
                );
            } else {
                self.visible_entries_cache = Some(Arc::from([]));
            }
        }
        Arc::clone(
            self.visible_entries_cache
                .as_ref()
                .expect("visible entry cache was just populated"),
        )
    }

    fn invalidate_visible_entries(&mut self) {
        self.visible_entries_cache = None;
    }

    pub(crate) fn set_filter(&mut self, filter: String) {
        if self.filter != filter {
            self.filter = filter;
            self.invalidate_visible_entries();
            self.retain_existing_selection();
        }
    }

    fn clear_filter(&mut self) {
        self.set_filter(String::new());
    }

    pub(crate) fn set_sort(&mut self, column: SftpSortColumn) {
        if self.sort.column == column {
            self.sort.descending = !self.sort.descending;
        } else {
            self.sort = SftpSortState {
                column,
                descending: false,
            };
        }
        self.invalidate_visible_entries();
    }

    pub(crate) fn select_single(&mut self, path: &SftpPath) {
        let key = path_key(path);
        self.selected_paths.clear();
        self.selected_paths.insert(key.clone());
        self.selected_anchor = Some(key.clone());
        self.cursor_path = Some(key);
    }

    fn clear_selection(&mut self) {
        self.selected_paths.clear();
        self.selected_anchor = None;
        self.cursor_path = None;
    }

    pub(crate) fn set_snapshot(
        &mut self,
        snapshot: SftpDirectorySnapshot,
        metadata: Option<SftpPathMetadata>,
    ) {
        self.current_path = snapshot.path.clone();
        self.previous_valid_path = snapshot.path.clone();
        self.previous_valid_scroll_offset = self.scroll_offset;
        self.path_text = snapshot.path.display();
        self.snapshot = Some(snapshot);
        self.directory_metadata = metadata;
        self.entry_name_keys = self
            .snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .entries
                    .iter()
                    .map(|entry| entry.name.to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        self.invalidate_visible_entries();
        self.loading = false;
        self.stale = false;
        self.error = None;
        self.details = None;
        self.retain_existing_selection();
    }

    fn retain_existing_selection(&mut self) {
        let valid = self
            .snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .entries
                    .iter()
                    .map(|entry| path_key(&entry.path))
                    .collect::<BTreeSet<_>>()
            })
            .unwrap_or_default();
        self.selected_paths.retain(|path| valid.contains(path));
        self.cursor_path = self
            .cursor_path
            .clone()
            .filter(|path| valid.contains(path))
            .or_else(|| self.selected_paths.iter().next().cloned())
            .or_else(|| valid.iter().next().cloned());
    }

    pub(crate) fn set_error(&mut self, summary: String, details: String) {
        self.loading = false;
        self.error = Some(summary);
        self.details = Some(details);
        self.current_path = self.previous_valid_path.clone();
        self.path_text = self.current_path.display();
        self.scroll_offset = self.previous_valid_scroll_offset;
    }

    fn visible_index_for_key(&mut self, key: &str) -> Option<usize> {
        self.visible_entries()
            .iter()
            .position(|entry| path_key(&entry.path) == key)
    }

    fn move_cursor(&mut self, delta: isize, extend: bool) -> Option<SftpDirectoryItem> {
        let entries = self.visible_entries();
        if entries.is_empty() {
            return None;
        }
        let current = self
            .cursor_path
            .as_deref()
            .and_then(|key| {
                entries
                    .iter()
                    .position(|entry| path_key(&entry.path).as_str() == key)
            })
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, entries.len() as isize - 1) as usize;
        let key = path_key(&entries[next].path);
        let previous_cursor = self.cursor_path.clone();
        self.cursor_path = Some(key.clone());
        if extend {
            let anchor_key = self
                .selected_anchor
                .clone()
                .or(previous_cursor)
                .unwrap_or_else(|| key.clone());
            self.selected_anchor = Some(anchor_key.clone());
            let anchor_index = self.visible_index_for_key(&anchor_key).unwrap_or(next);
            let start = anchor_index.min(next);
            let end = anchor_index.max(next);
            self.selected_paths = entries[start..=end]
                .iter()
                .map(|entry| path_key(&entry.path))
                .collect();
        } else {
            self.select_single(&entries[next].path);
        }
        Some(entries[next].clone())
    }

    fn toggle_cursor_selection(&mut self) -> Option<SftpDirectoryItem> {
        let entries = self.visible_entries();
        let current = self
            .cursor_path
            .as_deref()
            .and_then(|key| {
                entries
                    .iter()
                    .position(|entry| path_key(&entry.path).as_str() == key)
            })
            .unwrap_or(0);
        let item = entries.get(current)?.clone();
        let key = path_key(&item.path);
        if !self.selected_paths.remove(&key) {
            self.selected_paths.insert(key.clone());
        }
        self.selected_anchor = Some(key.clone());
        self.cursor_path = Some(key);
        Some(item)
    }

    fn activate_cursor(&mut self) -> Option<SftpDirectoryItem> {
        let entries = self.visible_entries();
        let current = self
            .cursor_path
            .as_deref()
            .and_then(|key| {
                entries
                    .iter()
                    .position(|entry| path_key(&entry.path).as_str() == key)
            })
            .unwrap_or(0);
        let item = entries.get(current)?.clone();
        self.select_single(&item.path);
        Some(item)
    }

    fn is_writable(&self) -> bool {
        match (&self.current_path, &self.directory_metadata) {
            (SftpPath::Local(path), _) => fs::metadata(path)
                .map(|metadata| !metadata.permissions().readonly())
                .unwrap_or(false),
            (SftpPath::Remote(_), Some(metadata)) => metadata
                .permissions
                .map(|bits| bits & 0o222 != 0)
                .unwrap_or(true),
            (SftpPath::Remote(_), None) => !self.stale,
        }
    }

    fn push_history(&mut self, new_path: SftpPath) {
        if self.history.last() == Some(&new_path) {
            self.current_path = new_path.clone();
            self.path_text = new_path.display();
            return;
        }
        self.previous_valid_scroll_offset = self.scroll_offset;
        self.history.push(new_path.clone());
        self.history_scroll_offsets.push(0.0);
        self.scroll_offset = 0.0;
        self.current_path = new_path.clone();
        self.path_text = new_path.display();
    }

    fn restore_history_path(&mut self, path: &SftpPath) -> Option<SftpPath> {
        let index = self.history.iter().rposition(|entry| entry == path)?;
        if index + 1 == self.history.len() {
            return None;
        }
        self.previous_valid_scroll_offset = self.scroll_offset;
        self.history.truncate(index + 1);
        self.history_scroll_offsets.truncate(index + 1);
        self.scroll_offset = self.history_scroll_offsets[index];
        Some(path.clone())
    }

    fn pop_history(&mut self) -> Option<SftpPath> {
        if self.history.len() <= 1 {
            return None;
        }
        self.previous_valid_scroll_offset = self.scroll_offset;
        self.history.pop();
        self.history_scroll_offsets.pop();
        self.scroll_offset = *self
            .history_scroll_offsets
            .last()
            .expect("history always retains its starting path");
        self.history.last().cloned()
    }

    pub(crate) fn update_scroll_offset(&mut self, offset: f32) {
        self.scroll_offset = offset;
        if let Some(current) = self.history_scroll_offsets.last_mut() {
            *current = offset;
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TransferHistoryItem<Id = SftpTransferId> {
    pub(crate) transfer_id: Id,
    pub(crate) request: SftpTransferRequest,
    pub(crate) state: SftpTransferState,
    pub(crate) destination: Option<SftpPath>,
    pub(crate) bytes_transferred: u64,
    pub(crate) total_bytes: Option<u64>,
    pub(crate) details: Option<String>,
    pub(crate) pending_collision: Option<SftpCollision>,
}

impl<Id> TransferHistoryItem<Id> {
    fn is_active(&self) -> bool {
        matches!(
            self.state,
            SftpTransferState::Queued
                | SftpTransferState::Planning
                | SftpTransferState::Running
                | SftpTransferState::AwaitingCollision(_)
        )
    }
}

/// The private ID parameter lets storage tests preserve backend-issued ID opacity.
#[derive(Clone, Debug)]
pub(crate) struct TransferDrawerState<Id = SftpTransferId> {
    items: Vec<TransferHistoryItem<Id>>,
    indices: HashMap<Id, usize>,
    finished_order: VecDeque<Id>,
    finished_ids: HashSet<Id>,
    retired_finished: u64,
}

impl<Id> Default for TransferDrawerState<Id> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            indices: HashMap::new(),
            finished_order: VecDeque::new(),
            finished_ids: HashSet::new(),
            retired_finished: 0,
        }
    }
}

impl<Id: Copy + Eq + std::hash::Hash> TransferDrawerState<Id> {
    fn record_admitted(&mut self, transfers: impl IntoIterator<Item = (Id, SftpTransferRequest)>) {
        for (transfer_id, request) in transfers {
            self.upsert(transfer_id, request);
        }
    }

    fn upsert(
        &mut self,
        transfer_id: Id,
        request: SftpTransferRequest,
    ) -> &mut TransferHistoryItem<Id> {
        if let Some(&index) = self.indices.get(&transfer_id) {
            return &mut self.items[index];
        }
        self.indices.insert(transfer_id, self.items.len());
        self.items.push(TransferHistoryItem {
            transfer_id,
            request,
            state: SftpTransferState::Queued,
            destination: None,
            bytes_transferred: 0,
            total_bytes: None,
            details: None,
            pending_collision: None,
        });
        self.items
            .last_mut()
            .expect("transfer history item was just pushed")
    }

    fn has_work(&self) -> bool {
        !self.items.is_empty()
    }

    fn item_mut(&mut self, transfer_id: Id) -> Option<&mut TransferHistoryItem<Id>> {
        let index = *self.indices.get(&transfer_id)?;
        self.items.get_mut(index)
    }

    fn retirement_notice(&self) -> Option<String> {
        (self.retired_finished > 0).then(|| {
            format!(
                "{} older finished transfers retired; keeping the latest {} finished records.",
                self.retired_finished, MAX_FINISHED_TRANSFER_HISTORY,
            )
        })
    }

    fn record_finished(&mut self, transfer_id: Id) {
        if self.indices.contains_key(&transfer_id) && self.finished_ids.insert(transfer_id) {
            self.finished_order.push_back(transfer_id);
        }
        let mut retired = false;
        while self.finished_order.len() > MAX_FINISHED_TRANSFER_HISTORY {
            let id = self
                .finished_order
                .pop_front()
                .expect("history exceeds limit");
            self.finished_ids.remove(&id);
            if let Some(index) = self.indices.remove(&id) {
                self.items.remove(index);
                self.retired_finished = self.retired_finished.saturating_add(1);
                self.rebuild_indices();
                retired = true;
            }
        }
        if retired {
            self.reclaim_capacity();
        }
    }

    fn rebuild_indices(&mut self) {
        self.indices.clear();
        self.indices.extend(
            self.items
                .iter()
                .enumerate()
                .map(|(index, item)| (item.transfer_id, index)),
        );
    }

    fn reclaim_capacity(&mut self) {
        let allowance = self.items.len().max(MAX_FINISHED_TRANSFER_HISTORY);
        if self.items.capacity() > allowance.saturating_mul(4) {
            self.items.shrink_to(allowance.saturating_mul(2));
        }
        if self.indices.capacity() > allowance.saturating_mul(4) {
            self.indices.shrink_to(allowance.saturating_mul(2));
        }
    }

    fn clear_finished(&mut self) {
        self.items.retain(|item| {
            !matches!(
                item.state,
                SftpTransferState::Completed
                    | SftpTransferState::Cancelled
                    | SftpTransferState::Skipped
            )
        });
        self.rebuild_indices();
        self.finished_order
            .retain(|id| self.indices.contains_key(id));
        self.finished_ids.retain(|id| self.indices.contains_key(id));
        self.reclaim_capacity();
    }

    fn active_transfer_ids(&self) -> Vec<Id> {
        self.items
            .iter()
            .filter(|item| item.is_active())
            .map(|item| item.transfer_id)
            .collect()
    }

    fn has_active_transfer(&self, transfer_id: Id) -> bool {
        self.indices
            .get(&transfer_id)
            .is_some_and(|&index| self.items[index].is_active())
    }

    fn summary(&self) -> Option<TransferDrawerSummary> {
        let current_item = self
            .items
            .iter()
            .find(|item| item.is_active())
            .or_else(|| self.items.last())?;
        let active = self.active_transfer_ids().len();
        let completed = self
            .items
            .iter()
            .filter(|item| matches!(item.state, SftpTransferState::Completed))
            .count();
        let failed = self
            .items
            .iter()
            .filter(|item| matches!(item.state, SftpTransferState::Failed { .. }))
            .count();
        let uncertain = self
            .items
            .iter()
            .filter(|item| matches!(item.state, SftpTransferState::PublicationUncertain { .. }))
            .count();
        let total_known_bytes = self
            .items
            .iter()
            .filter_map(|item| item.total_bytes)
            .sum::<u64>();
        let transferred_bytes = self
            .items
            .iter()
            .map(|item| item.bytes_transferred)
            .sum::<u64>();
        let progress = (total_known_bytes > 0)
            .then_some((transferred_bytes as f32 / total_known_bytes as f32).clamp(0.0, 1.0));
        let summary = if active > 0 {
            let active_summary =
                format!("{active} active · {}", format_size(Some(total_known_bytes)));
            if uncertain > 0 {
                format!("{active_summary} · {uncertain} outcome unknown")
            } else {
                active_summary
            }
        } else if uncertain > 0 {
            let mut parts = vec![format!("{uncertain} outcome unknown")];
            if failed > 0 {
                parts.push(format!("{failed} failed"));
            }
            if completed > 0 {
                parts.push(format!("{completed} completed"));
            }
            parts.join(" · ")
        } else if failed > 0 {
            if completed > 0 {
                format!("{failed} failed · {completed} completed")
            } else {
                format!("{failed} failed")
            }
        } else {
            format!("{completed} completed")
        };
        let header_action = if active > 0 {
            TransferDrawerHeaderAction::CancelActive
        } else if self
            .items
            .iter()
            .any(|item| matches!(item.state, SftpTransferState::Completed))
        {
            TransferDrawerHeaderAction::ClearFinished
        } else {
            TransferDrawerHeaderAction::ClearCompleted
        };
        Some(TransferDrawerSummary {
            current_state: current_item.state.clone(),
            summary,
            progress,
            header_action,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TransferDrawerHeaderAction {
    CancelActive,
    ClearFinished,
    ClearCompleted,
}

impl TransferDrawerHeaderAction {
    fn label(self) -> &'static str {
        match self {
            Self::CancelActive => "Cancel",
            Self::ClearFinished => "Clear finished",
            Self::ClearCompleted => "Clear completed",
        }
    }
}

#[derive(Debug)]
struct TransferDrawerSummary {
    current_state: SftpTransferState,
    summary: String,
    progress: Option<f32>,
    header_action: TransferDrawerHeaderAction,
}

mod file_operations;
#[cfg(test)]
pub(crate) mod gallery;

#[derive(Clone, Debug)]
pub(crate) struct SftpCollisionDialogState {
    pub(crate) collision: SftpCollision,
}

#[derive(Clone, Debug)]
pub(crate) enum SftpConnectionState {
    Connecting,
    AwaitingHostKey,
    Ready,
    Failed { summary: String, details: String },
    Disconnected { summary: String, details: String },
}

#[derive(Clone, Default)]
struct SftpCleanupReporter {
    sender: Arc<Mutex<Option<mpsc::SyncSender<crate::overlay_state::OpenRefusalNotice>>>>,
}

#[cfg(feature = "experimental-dev-tunnels")]
enum FilesCleanup {
    Transfer { namespaced: bool },
    Delete { confirmed: usize, total: usize },
}

impl SftpCleanupReporter {
    fn set_sender(&self, sender: mpsc::SyncSender<crate::overlay_state::OpenRefusalNotice>) {
        *self
            .sender
            .lock()
            .expect("SFTP cleanup reporter lock is not poisoned") = Some(sender);
    }

    fn report_recovery_update(
        &self,
        label: &str,
        temporary: &str,
        destination: Option<&str>,
        repaint: &egui::Context,
    ) {
        let notice = crate::overlay_state::OpenRefusalNotice {
            _cleanup_diagnostic: None,
            title: Some("Upload recovery report needs review".into()),
            acknowledgement_path: None,
            name: label.into(),
            path: String::new(),
            headline: "The remote transfer result is unchanged.".into(),
            detail: format!(
                "The local report could not be retired. Temporary: {temporary}. Destination: {}. Use Review interrupted uploads in the command palette; inspect paths before another upload. No replay, deletion or resume was attempted.",
                destination.unwrap_or("not recorded")
            ),
        };
        let delivered = self
            .sender
            .lock()
            .expect("healthy cleanup reporter")
            .as_ref()
            .is_some_and(|sender| sender.try_send(notice).is_ok());
        tracing::warn!(target:"festerm::sftp",gui_notice_delivered=delivered,"Upload recovery bookkeeping needs review; remote result unchanged");
        if delivered {
            repaint.request_repaint();
        }
    }

    fn report(&self, label: String, error: festerm_ssh::SftpSessionError, repaint: &egui::Context) {
        let detail = error.to_string();
        self.report_with_headline(label, error, repaint, "SFTP cleanup is incomplete", detail);
    }
    #[cfg(feature = "experimental-dev-tunnels")]
    fn report_files(
        &self,
        label: String,
        error: festerm_ssh::SftpSessionError,
        cleanup: FilesCleanup,
        repaint: &egui::Context,
    ) {
        let (headline, detail) = match cleanup {
            FilesCleanup::Delete { confirmed, total } => (
                "Files deletion outcome is unknown",
                format!(
                    "{confirmed} of {total} removals were confirmed. Inspect the current target and refresh before reviewing any remaining items. The pending deletion will not be retried automatically."
                ),
            ),
            FilesCleanup::Transfer { namespaced } => {
                let publication_uncertain = matches!(
                    error,
                    festerm_ssh::SftpSessionError::PublicationUncertain { .. }
                );
                let headline = if publication_uncertain {
                    "Files publication outcome is unknown"
                } else {
                    "Files cleanup is incomplete"
                };
                let detail = match (namespaced, publication_uncertain) {
                    (true, true) => "The upload may have published. Review the host before starting new work.".into(),
                    (true, false) => "Completion or cleanup may be uncertain. Review the host before starting new work.".into(),
                    (false, _) => error.to_string(),
                };
                (headline, detail)
            }
        };
        self.report_with_headline(label, error, repaint, headline, detail);
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn report_interrupted_files_delete(
        &self,
        label: &str,
        observation: &crate::app::host_files::DeleteObservation,
        repaint: &egui::Context,
    ) {
        let progress = observation.confirmed_before_interruption();
        if let Some(error) = observation.interrupted() {
            let (confirmed, total) = progress.expect("an interrupted deletion has progress");
            self.report_files(
                label.to_owned(),
                error,
                FilesCleanup::Delete { confirmed, total },
                repaint,
            );
        }
    }

    fn report_with_headline(
        &self,
        label: String,
        error: festerm_ssh::SftpSessionError,
        repaint: &egui::Context,
        headline: &'static str,
        detail: String,
    ) {
        let notice = crate::overlay_state::OpenRefusalNotice {
            _cleanup_diagnostic: Some(crate::overlay_state::CleanupDiagnostic::new(error)),
            title: None,
            acknowledgement_path: None,
            name: label,
            path: String::new(),
            headline: headline.to_owned(),
            detail,
        };
        let delivered = self
            .sender
            .lock()
            .expect("SFTP cleanup reporter lock is not poisoned")
            .as_ref()
            .is_some_and(|sender| sender.try_send(notice).is_ok());
        tracing::warn!(
            target: "festerm::sftp",
            gui_notice_delivered = delivered,
            "File operation was interrupted or cleanup could not be confirmed"
        );
        if delivered {
            repaint.request_repaint();
        }
    }
}

struct SftpWorkerOwner {
    connection_scope: file_operations::ConnectionScope,
    shutdown: tokio::sync::oneshot::Receiver<()>,
    reporter: SftpCleanupReporter,
}

struct SftpWorkerNotifications {
    connection_scope: file_operations::ConnectionScope,
    events: WorkerEventSender,
    repaint: egui::Context,
    reporter: SftpCleanupReporter,
}

/// Public destination metadata only. The presentation never owns a provider
/// Identity, native credential, root grant, or a reusable connection proof.
#[derive(Clone, Debug)]
pub(crate) struct HostFilesLaunchTarget {
    pub label: String,
    pub profile_id: Option<String>,
    #[cfg_attr(not(feature = "experimental-dev-tunnels"), allow(dead_code))]
    pub account: Option<String>,
    pub locator: String,
}
#[derive(Clone, Debug)]
pub(crate) enum FileManagerLaunchTarget {
    Sftp(SftpFileManagerLaunchTarget),
    HostFiles(HostFilesLaunchTarget),
}
impl FileManagerLaunchTarget {
    fn label(&self) -> &str {
        match self {
            Self::Sftp(target) => &target.label,
            Self::HostFiles(target) => &target.label,
        }
    }
    fn profile_id(&self) -> Option<&str> {
        match self {
            Self::Sftp(target) => target.profile_id.as_deref(),
            Self::HostFiles(target) => target.profile_id.as_deref(),
        }
    }
    fn identity_label(&self) -> String {
        match self {
            Self::Sftp(target) => format!("{}@{}", target.username, target.host),
            Self::HostFiles(target) => format!("HOST Files · {}", target.locator),
        }
    }
    fn kind_label(&self) -> &'static str {
        match self {
            Self::Sftp(_) => "SFTP",
            Self::HostFiles(_) => "Dev Tunnels Files",
        }
    }
    pub(crate) fn sftp(&self) -> Option<&SftpFileManagerLaunchTarget> {
        if let Self::Sftp(target) = self {
            Some(target)
        } else {
            None
        }
    }
}

struct FileManagerChannels {
    command_sender: tokio::sync::mpsc::Sender<WorkerCommand>,
    shutdown_sender: Option<tokio::sync::oneshot::Sender<()>>,
    event_sender: WorkerEventSender,
    event_receiver: WorkerEventReceiver,
    cleanup_reporter: SftpCleanupReporter,
    file_operations: file_operations::State,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_files_cancel: Option<tokio_util::sync::CancellationToken>,
}

pub(crate) struct SftpFileManagerTab {
    pub(crate) label: String,
    pub(crate) profile_identifier: Option<String>,
    pub(crate) launch_target: FileManagerLaunchTarget,
    pub(crate) local_pane: SftpPaneState,
    pub(crate) remote_pane: SftpPaneState,
    pub(crate) pane_order: SftpPaneOrderPreference,
    /// Whether the bottom status bar is currently on screen. It carries this
    /// tab's endpoints and transport state, so the heading above the panes
    /// only renders when the bar is hidden -- see `show_toolbar`.
    status_bar_visible: bool,
    pub(crate) focused_pane: PaneFocus,
    pub(crate) narrow_focus: PaneFocus,
    pub(crate) connection_state: SftpConnectionState,
    /// Whether the remote session has ever reached `Ready` at least once.
    /// The local/remote browser panes are only rendered once this is true
    /// -- before the first successful connect, there's nothing meaningful
    /// to browse yet, so we show a connecting/failed status placeholder
    /// instead (see `show`). Once true, it stays true even across a later
    /// drop/reconnect, since the previously-loaded panes remain valid to
    /// show (optionally overlaid with the disconnected banner).
    has_connected_once: bool,
    pub(crate) transfer_drawer: TransferDrawerState,
    pub(crate) collision_dialog: Option<SftpCollisionDialogState>,
    file_operations: file_operations::State,
    command_sender: tokio::sync::mpsc::Sender<WorkerCommand>,
    shutdown_sender: Option<tokio::sync::oneshot::Sender<()>>,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_files_cancel: Option<tokio_util::sync::CancellationToken>,
    #[cfg(feature = "experimental-dev-tunnels")]
    files_source: Option<host_files::FilesSource>,
    #[cfg(feature = "experimental-dev-tunnels")]
    files_locations_scope: bool,
    #[cfg(feature = "experimental-dev-tunnels")]
    files_recovery_pin: Option<crate::app::host_files::FilesRecoveryPin>,
    #[cfg(feature = "experimental-dev-tunnels")]
    host_files_retired: bool,
    cleanup_reporter: SftpCleanupReporter,
    event_receiver: WorkerEventReceiver,
    event_sender: WorkerEventSender,
    local_loader: LocalDirectoryLoader,
    repaint: egui::Context,
    next_local_request_id: u64,
    pending_host_key: Option<PendingHostKeyDecision>,
    /// The host-key fingerprint accepted for this session, cached from
    /// `WorkerEvent::Connected` so a remote Markdown open (issue #133) can
    /// pin its `RemoteMarkdownSource` to the exact verified origin without
    /// re-deriving it.
    verified_host_key_fingerprint: Option<String>,
    next_markdown_request_id: u64,
    pending_markdown_request: Option<PendingMarkdownRequest>,
    pending_markdown_open: Option<PendingMarkdownOpen>,
    /// A dismissible operation failure that does not invalidate the browsing
    /// connection, such as a Markdown fetch or bounded transfer-queue
    /// rejection.
    operation_error: Option<(String, String)>,
    /// Set synchronously by `open_item` when a *local* Markdown file is
    /// double-clicked (no worker roundtrip needed); consumed by `show`'s
    /// tail, same as `pending_markdown_open` for the remote case.
    pending_application_command: Option<crate::tabs::AppCommand>,
    /// Screen rects each pane occupied the last time it actually rendered
    /// (split mode renders both every frame; narrow mode renders only
    /// `narrow_focus`'s pane and explicitly clears its sibling's rect --
    /// see `show_narrow`). Used only to resolve an external OS file drop's
    /// target pane (issue #137's Finder-to-remote drag-in):
    /// `handle_dropped_files` runs before this tab's body renders for the
    /// frame the drop event lands in, so it has to consult wherever the
    /// panes were drawn last time, not this frame's (not-yet-known) layout.
    pub(crate) last_local_pane_rect: Option<egui::Rect>,
    pub(crate) last_remote_pane_rect: Option<egui::Rect>,
    #[cfg(test)]
    gallery_local_display_path: Option<(PathBuf, PathBuf)>,
}

impl SftpFileManagerTab {
    /// Builds a fully "connected" tab directly from synthetic panes, for the
    /// headless "State of the UI" gallery (`ui_gallery.rs`). Unlike
    /// [`Self::new`], this never spawns the SFTP worker thread and never
    /// touches a real network connection or the real filesystem: the caller
    /// supplies both panes' contents as already-loaded snapshots, so the
    /// local pane can show invented rows instead of walking the real local
    /// directory the test process happens to run in.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn for_gallery(
        label: String,
        username: String,
        host: String,
        port: u16,
        local_snapshot: SftpDirectorySnapshot,
        remote_snapshot: SftpDirectorySnapshot,
        selected_local_entry: Option<&str>,
        selected_remote_entry: Option<&str>,
        pane_order: SftpPaneOrderPreference,
        context: &egui::Context,
    ) -> Self {
        let target = SftpFileManagerLaunchTarget {
            label: label.clone(),
            username,
            host,
            port,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: false,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut local_pane = SftpPaneState::new(local_snapshot.path.clone());
        let local_selection =
            selected_local_entry.map(|name| path_key(&local_snapshot.path.join_child(name)));
        local_pane.set_snapshot(local_snapshot, None);
        if let Some(key) = local_selection {
            local_pane.selected_paths.insert(key);
        }
        let mut remote_pane = SftpPaneState::new(remote_snapshot.path.clone());
        let remote_selection =
            selected_remote_entry.map(|name| path_key(&remote_snapshot.path.join_child(name)));
        remote_pane.set_snapshot(remote_snapshot, None);
        if let Some(key) = remote_selection {
            remote_pane.selected_paths.insert(key);
        }
        let (command_sender, _command_receiver) =
            tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        let (event_sender, event_receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
        Self {
            label,
            profile_identifier: None,
            launch_target: FileManagerLaunchTarget::Sftp(target),
            local_pane,
            remote_pane,
            pane_order,
            status_bar_visible: true,
            focused_pane: PaneFocus::Local,
            narrow_focus: PaneFocus::Local,
            connection_state: SftpConnectionState::Ready,
            has_connected_once: true,
            transfer_drawer: TransferDrawerState::default(),
            collision_dialog: None,
            file_operations: file_operations::State::default(),
            command_sender,
            shutdown_sender: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_cancel: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_source: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_locations_scope: false,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_recovery_pin: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_retired: false,
            cleanup_reporter: SftpCleanupReporter::default(),
            event_receiver,
            event_sender,
            local_loader: LocalDirectoryLoader::new("festerm-gallery-sftp-local".to_owned()),
            repaint: context.clone(),
            next_local_request_id: 1,
            pending_host_key: None,
            verified_host_key_fingerprint: None,
            next_markdown_request_id: 1,
            pending_markdown_request: None,
            pending_markdown_open: None,
            operation_error: None,
            pending_application_command: None,
            last_local_pane_rect: None,
            last_remote_pane_rect: None,
            #[cfg(test)]
            gallery_local_display_path: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_gallery_local_display_path(
        &mut self,
        actual_root: PathBuf,
        display_root: PathBuf,
    ) {
        self.local_pane.path_text = display_root.display().to_string();
        self.gallery_local_display_path = Some((actual_root, display_root));
    }

    pub(crate) fn new(
        target: SftpFileManagerLaunchTarget,
        authentication: SftpFileManagerAuthentication,
        known_host_fingerprint: Option<String>,
        local_directory: PathBuf,
        pane_order: SftpPaneOrderPreference,
        context: &egui::Context,
    ) -> Self {
        let launch_target = target.clone();
        Self::new_worker(
            FileManagerLaunchTarget::Sftp(target),
            local_directory,
            pane_order,
            context,
            #[cfg(feature = "experimental-dev-tunnels")]
            None,
            move |commands, events, repaint, owner| {
                run_worker(
                    launch_target,
                    authentication,
                    known_host_fingerprint,
                    commands,
                    events,
                    repaint,
                    owner,
                )
            },
        )
    }

    fn new_worker<F, Work>(
        target: FileManagerLaunchTarget,
        local_directory: PathBuf,
        pane_order: SftpPaneOrderPreference,
        context: &egui::Context,
        #[cfg(feature = "experimental-dev-tunnels")] host_files_cancel: Option<
            tokio_util::sync::CancellationToken,
        >,
        worker: F,
    ) -> Self
    where
        F: FnOnce(
                tokio::sync::mpsc::Receiver<WorkerCommand>,
                WorkerEventSender,
                egui::Context,
                SftpWorkerOwner,
            ) -> Work
            + Send
            + 'static,
        Work: std::future::Future<Output = ()> + 'static,
    {
        let (command_sender, command_receiver) =
            tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        let (shutdown_sender, shutdown_receiver) = tokio::sync::oneshot::channel();
        let cleanup_reporter = SftpCleanupReporter::default();
        let worker_reporter = cleanup_reporter.clone();
        let (event_sender, event_receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
        let repaint = context.clone();
        let worker_event_sender = event_sender.clone();
        let file_operations = file_operations::State::default();
        let connection_scope = file_operations.connection.clone();
        thread::Builder::new()
            .name(format!("festerm-gui-sftp-{}", target.label()))
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("could not build tokio runtime for GUI SFTP worker");
                runtime.block_on(worker(
                    command_receiver,
                    worker_event_sender,
                    repaint,
                    SftpWorkerOwner {
                        connection_scope,
                        shutdown: shutdown_receiver,
                        reporter: worker_reporter,
                    },
                ));
                // Already-started filesystem calls cannot be aborted by dropping their futures.
                runtime.shutdown_background();
            })
            .expect("could not spawn GUI SFTP worker thread");

        Self::from_channels(
            target,
            local_directory,
            pane_order,
            context,
            SftpConnectionState::Connecting,
            FileManagerChannels {
                command_sender,
                shutdown_sender: Some(shutdown_sender),
                event_sender,
                event_receiver,
                cleanup_reporter,
                file_operations,
                #[cfg(feature = "experimental-dev-tunnels")]
                host_files_cancel,
            },
        )
    }

    fn from_channels(
        target: FileManagerLaunchTarget,
        local_directory: PathBuf,
        pane_order: SftpPaneOrderPreference,
        context: &egui::Context,
        connection_state: SftpConnectionState,
        channels: FileManagerChannels,
    ) -> Self {
        let FileManagerChannels {
            command_sender,
            shutdown_sender,
            event_sender,
            event_receiver,
            cleanup_reporter,
            file_operations,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_cancel,
        } = channels;
        let local_pane = SftpPaneState::new(SftpPath::local(local_directory));
        let remote_pane = SftpPaneState::new(SftpPath::remote("/"));
        let local_loader =
            LocalDirectoryLoader::new(format!("festerm-gui-sftp-local-{}", target.label()));
        let mut tab = Self {
            label: target.label().to_owned(),
            profile_identifier: target.profile_id().map(str::to_owned),
            launch_target: target,
            local_pane,
            remote_pane,
            pane_order,
            status_bar_visible: true,
            focused_pane: PaneFocus::Local,
            narrow_focus: PaneFocus::Local,
            connection_state,
            has_connected_once: false,
            transfer_drawer: TransferDrawerState::default(),
            collision_dialog: None,
            file_operations,
            command_sender,
            shutdown_sender,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_cancel,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_source: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_locations_scope: false,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_recovery_pin: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_retired: false,
            cleanup_reporter,
            event_receiver,
            event_sender,
            local_loader,
            repaint: context.clone(),
            next_local_request_id: 1,
            pending_host_key: None,
            verified_host_key_fingerprint: None,
            next_markdown_request_id: 1,
            pending_markdown_request: None,
            pending_markdown_open: None,
            operation_error: None,
            pending_application_command: None,
            last_local_pane_rect: None,
            last_remote_pane_rect: None,
            #[cfg(test)]
            gallery_local_display_path: None,
        };
        let initial_local = tab.local_pane.current_path.clone();
        load_path(&mut tab, PaneFocus::Local, initial_local, false);
        tab
    }

    /// Metadata-only restoration. No runtime, credential, handshake, or saved
    /// transfer is recreated; Connect explicitly enters foreground preparation.
    pub(crate) fn disconnected_files(
        target: HostFilesLaunchTarget,
        local_directory: PathBuf,
        pane_order: SftpPaneOrderPreference,
        context: &egui::Context,
    ) -> Self {
        let (command_sender, receiver) = tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        drop(receiver);
        let (event_sender, event_receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
        Self::from_channels(FileManagerLaunchTarget::HostFiles(target), local_directory, pane_order, context,
            SftpConnectionState::Disconnected { summary: "Files connection required".into(), details: "Restored Files destination. Connect explicitly to review the current account and host permission.".into() },
            FileManagerChannels { command_sender, shutdown_sender: None, event_sender, event_receiver,
                cleanup_reporter: SftpCleanupReporter::default(), file_operations: file_operations::State::default(),
                #[cfg(feature = "experimental-dev-tunnels")] host_files_cancel: None,
            })
    }

    pub(crate) fn set_cleanup_reporter(
        &self,
        sender: mpsc::SyncSender<crate::overlay_state::OpenRefusalNotice>,
    ) {
        self.cleanup_reporter.set_sender(sender);
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn retire_files_if_cancelled(&mut self) {
        if !self.host_files_retired
            && self
                .host_files_cancel
                .as_ref()
                .is_some_and(|cancel| cancel.is_cancelled())
        {
            self.host_files_retired = true;
            self.file_operations.connection.retire();
            self.file_operations.clear_review();
            self.collision_dialog = None;
            for item in &mut self.transfer_drawer.items {
                item.pending_collision = None;
            }
            self.pending_markdown_request = None;
            self.pending_markdown_open = None;
            self.files_locations_scope |= self
                .files_source
                .as_ref()
                .is_some_and(|source| source.locations.is_some());
            self.files_source = None;
            self.close_namespaced_remote_path_editor();
            self.remote_pane.stale = true;
            self.remote_pane.loading = false;
            self.connection_state = SftpConnectionState::Disconnected { summary: "Files session ended".into(),
                details: "The account, device privacy, or tab lifetime changed. In-flight work may have completed; inspect before new work. Connect explicitly when ready.".into() };
        }
    }

    pub(crate) fn poll(&mut self) {
        #[cfg(feature = "experimental-dev-tunnels")]
        self.retire_files_if_cancelled();
        for _ in 0..GUI_SFTP_POLL_BUDGET {
            let Ok(event) = self.event_receiver.try_recv() else {
                break;
            };
            self.apply_event(event);
        }
        if self.file_operations.pending
            && self.command_sender.is_closed()
            && self.event_receiver.is_empty()
        {
            self.file_operations.pending = false;
            self.operation_error = Some(("File operation result is unknown".into(),
                "The worker closed. An already-started filesystem or server operation may have completed. Reopen, refresh and review before trying again.".into()));
        }
        if !self.event_receiver.is_empty() {
            self.repaint.request_repaint();
        }
    }

    fn submit_worker_command(&mut self, command: WorkerCommand) -> Result<(), String> {
        if let WorkerCommand::Enqueue(requests) = &command {
            if requests
                .iter()
                .any(|request| self.files_unavailable_path(&request.source))
            {
                let reason = "The selected remote entry is unavailable. Nothing was queued.";
                self.operation_error =
                    Some(("Could not queue the transfer.".into(), reason.into()));
                return Err(reason.into());
            }
            if requests
                .iter()
                .any(|request| request.direction() == SftpTransferDirection::Upload)
            {
                if let Some(reason) = self.files_upload_refusal() {
                    self.operation_error =
                        Some(("Could not queue the transfer.".into(), reason.into()));
                    return Err(reason.into());
                }
            }
            let maximum = SftpTransferManager::max_batch_items();
            if requests.len() > maximum {
                let details = format!(
                    "The {} batch limit is {maximum} items; this action selected {}. \
                     Select fewer items and try again.",
                    self.kind_label(),
                    requests.len(),
                );
                self.operation_error =
                    Some(("Could not queue the transfer.".to_owned(), details.clone()));
                return Err(details);
            }
        }
        self.command_sender.try_send(command).map_err(|error| {
            let details = match error {
                tokio::sync::mpsc::error::TrySendError::Full(_) => format!(
                    "The {} command queue is full ({GUI_SFTP_COMMAND_CAPACITY} queued commands). \
                     Try again after pending work finishes.",
                    self.kind_label()
                ),
                tokio::sync::mpsc::error::TrySendError::Closed(_) => {
                    format!(
                        "The {} worker has closed. Reopen this tab to retry.",
                        self.kind_label()
                    )
                }
            };
            self.operation_error = Some((
                format!("Could not queue the {} action.", self.kind_label()),
                details.clone(),
            ));
            details
        })
    }

    fn request_reconnect(&mut self) {
        if matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_)) {
            #[cfg(feature = "experimental-dev-tunnels")]
            if let Some(command) = self.files_recovery_command(
                festerm_tunnel_bridge::file_client::NavigationPreference::DefaultStart,
            ) {
                self.pending_application_command = Some(command);
                return;
            }
            self.pending_application_command = Some(crate::tabs::AppCommand::CreateProfile {
                kind: crate::tabs::NewProfileKind::DevTunnelFiles,
            });
            return;
        }
        if self.submit_worker_command(WorkerCommand::Reconnect).is_ok() {
            self.connection_state = SftpConnectionState::Connecting;
            self.remote_pane.loading = true;
        }
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn files_recovery_command(
        &self,
        navigation: festerm_tunnel_bridge::file_client::NavigationPreference,
    ) -> Option<crate::tabs::AppCommand> {
        let FileManagerLaunchTarget::HostFiles(target) = &self.launch_target else {
            return None;
        };
        Some(crate::tabs::AppCommand::ReopenDevTunnelFiles {
            target: target.clone(),
            pin: self.files_recovery_pin.clone()?,
            navigation,
        })
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn close_namespaced_remote_path_editor(&mut self) {
        if self.files_locations_scope {
            self.remote_pane.editing_path = false;
            self.remote_pane.path_focus_requested = false;
            self.repaint
                .memory_mut(|memory| memory.surrender_focus(path_field_id(PaneFocus::Remote)));
        }
    }

    pub(crate) fn set_pane_order(&mut self, pane_order: SftpPaneOrderPreference) {
        self.pane_order = pane_order;
    }

    pub(crate) fn set_status_bar_visible(&mut self, status_bar_visible: bool) {
        self.status_bar_visible = status_bar_visible;
    }

    /// The two endpoints this tab bridges, for the bottom status bar. Mirrors
    /// the mockup's `SFTP · Local + ops@prod-03.example` status line rather
    /// than restating the heading: the heading names the remote target, this
    /// names the pair the panes actually show.
    pub(crate) fn kind_label(&self) -> &'static str {
        self.launch_target.kind_label()
    }
    pub(crate) fn connection_description(&self) -> &'static str {
        match self.launch_target {
            FileManagerLaunchTarget::Sftp(_) => "GUI SFTP file manager",
            FileManagerLaunchTarget::HostFiles(_) => "Dev Tunnels Files",
        }
    }

    pub(crate) fn status_bar_endpoints(&self) -> String {
        format!("Local + {}", self.label)
    }

    /// Transport state for the bottom status bar's dot, using the same
    /// vocabulary as a session chip so SFTP and terminal tabs read alike.
    pub(crate) fn chip_status(&self) -> ChipStatus {
        match self.connection_state {
            SftpConnectionState::Ready => ChipStatus::Connected,
            SftpConnectionState::Connecting => ChipStatus::Starting,
            SftpConnectionState::AwaitingHostKey => ChipStatus::AuthRequired,
            SftpConnectionState::Disconnected { .. } => ChipStatus::Disconnected,
            SftpConnectionState::Failed { .. } => ChipStatus::Failed,
        }
    }

    pub(crate) fn status_bar_label(&self) -> &'static str {
        match self.connection_state {
            SftpConnectionState::Ready => "Connected",
            SftpConnectionState::Connecting => "Connecting",
            SftpConnectionState::AwaitingHostKey => "Trust required",
            SftpConnectionState::Disconnected { .. } => "Disconnected",
            SftpConnectionState::Failed { .. } => "Failed",
        }
    }

    pub(crate) fn host_key_prompt(&self) -> Option<&HostKeyPrompt> {
        self.pending_host_key
            .as_ref()
            .map(|pending| &pending.prompt)
    }

    pub(crate) fn resolve_host_key_trust(
        &mut self,
        decision: crate::tabs::HostKeyTrustDecision,
    ) -> Result<(), crate::tabs::HostKeyTrustResolutionError> {
        let Some(pending) = self.pending_host_key.take() else {
            return Err(crate::tabs::HostKeyTrustResolutionError::NoPendingPrompt);
        };
        self.connection_state = SftpConnectionState::Connecting;
        pending
            .resolver
            .resolve(&pending.prompt, decision.into())
            .map_err(crate::tabs::HostKeyTrustResolutionError::Transport)
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        tab_id: crate::tabs::TabId,
    ) -> Option<crate::tabs::AppCommand> {
        self.poll();
        self.handle_keyboard(ui.ctx());
        let narrow = ui.available_width() < SFTP_SPLIT_VIEW_MIN_WIDTH;
        let toolbar_command = self.show_toolbar(ui, narrow, tab_id);
        if let Some(pending) = self.pending_host_key.as_ref() {
            let target = self.launch_target.sftp()?;
            return show_host_key_prompt(ui, tab_id, target, &pending.prompt).or(toolbar_command);
        }
        if !self.has_connected_once {
            // Nothing has ever been browsed yet, so don't show empty/stale
            // local+remote panes underneath the "Connecting…"/"Connection
            // failed" status -- the banner above already carries the
            // Retry/Edit connection… actions.
            show_pre_connect_placeholder(ui, &self.connection_state);
            return self.take_pending_markdown_command().or(toolbar_command);
        }
        if narrow {
            self.show_narrow(ui);
        } else {
            let available_width = ui.available_width();
            // The narrow/split decision above and this allocation share the
            // same width budget. Do not re-apply a minimum here: a child
            // wider than the remaining budget pushes the remote pane beyond
            // the window instead of allowing the responsive narrow layout.
            let pane_width = (available_width
                - SFTP_TRANSFER_RAIL_WIDTH
                - SFTP_SECTION_GAP * 2.0
                - SFTP_PANE_OUTER_INSET * 2.0)
                / 2.0;
            // `show_transfer_drawer` below renders a variable-height block
            // only when transfers are queued/running, so its height isn't
            // known until *after* it's drawn. Reserve space for it up
            // front using its height from the previous frame (egui's
            // standard two-pass-via-cache trick) so the fixed-height pane
            // row doesn't claim the drawer's space and push it past the
            // window into the status bar.
            let drawer_height_id = ui.id().with("sftp_transfer_drawer_height");
            let reserved_drawer_height =
                ui.data(|data| data.get_temp::<f32>(drawer_height_id).unwrap_or(0.0));
            // The available UI is already bounded above the status panel.
            // Respect that bound rather than forcing a 260px minimum that
            // can overlap the status bar in a short window. Reserve the same
            // inset used on the left and right so the pane row sits in a
            // uniform frame instead of butting up against the status bar.
            let pane_height =
                (ui.available_height() - reserved_drawer_height - SFTP_PANE_OUTER_INSET).max(0.0);
            ui.horizontal_top(|ui| {
                // Keep the intended, measured gutters explicit and disable
                // egui's implicit spacing so it cannot silently expand the
                // width budget.
                ui.style_mut().spacing.item_spacing.x = 0.0;
                ui.add_space(SFTP_PANE_OUTER_INSET);
                match self.pane_order {
                    SftpPaneOrderPreference::LocalLeft => {
                        ui.allocate_ui_with_layout(
                            egui::vec2(pane_width, pane_height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, PaneFocus::Local),
                        );
                        ui.add_space(SFTP_SECTION_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(SFTP_TRANSFER_RAIL_WIDTH, pane_height),
                            Layout::top_down(Align::Center),
                            |ui| {
                                self.show_transfer_rail(
                                    ui,
                                    pane_height,
                                    TransferRailLayout::Vertical,
                                )
                            },
                        );
                        ui.add_space(SFTP_SECTION_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(pane_width, pane_height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, PaneFocus::Remote),
                        );
                    }
                    SftpPaneOrderPreference::RemoteLeft => {
                        ui.allocate_ui_with_layout(
                            egui::vec2(pane_width, pane_height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, PaneFocus::Remote),
                        );
                        ui.add_space(SFTP_SECTION_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(SFTP_TRANSFER_RAIL_WIDTH, pane_height),
                            Layout::top_down(Align::Center),
                            |ui| {
                                self.show_transfer_rail(
                                    ui,
                                    pane_height,
                                    TransferRailLayout::Vertical,
                                )
                            },
                        );
                        ui.add_space(SFTP_SECTION_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(pane_width, pane_height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, PaneFocus::Local),
                        );
                    }
                }
            });
        }
        self.show_transfer_drawer(ui);
        self.show_collision_dialog(ui.ctx());
        #[cfg(feature = "experimental-dev-tunnels")]
        self.show_rooted_delete_preparation(ui);
        self.show_file_operation_dialog(ui.ctx(), tab_id);
        self.take_pending_markdown_command().or(toolbar_command)
    }

    /// Consumes whichever pending Markdown-open state (issue #133) is set
    /// for this frame -- the synchronous local case from `open_item`, or
    /// the asynchronous remote case filled by `apply_event` earlier in this
    /// same `poll()` call -- and turns it into the `AppCommand` that opens
    /// local Markdown in editor Preview or a remote snapshot in the viewer.
    fn take_pending_markdown_command(&mut self) -> Option<crate::tabs::AppCommand> {
        if let Some(command) = self.pending_application_command.take() {
            return Some(command);
        }
        let pending = self.pending_markdown_open.take()?;
        Some(crate::tabs::AppCommand::OpenRemoteMarkdownSnapshot {
            source: pending.source,
            display_path: pending.display_path,
            content: pending.content,
        })
    }

    fn show_toolbar(
        &mut self,
        ui: &mut Ui,
        narrow: bool,
        tab_id: crate::tabs::TabId,
    ) -> Option<crate::tabs::AppCommand> {
        // Relocate, don't duplicate. When the bottom status bar is on screen
        // it already names this tab's endpoints and transport state, and the
        // tab chip names the target too, so repeating "SFTP · <target>
        // Connected" here put the same identity on screen three times and the
        // state twice -- and cost the file lists a whole band of height the
        // reference mockup doesn't spend (it has no heading above the panes,
        // only the `.fsftp-statusline` footer). The heading returns when the
        // bar is hidden (focus mode, or View ▸ Status bar off) so the state
        // never simply disappears. This mirrors how the session `detail`
        // relocates into the bar only while chips are compact.
        let show_heading = !self.status_bar_visible;
        if show_heading || narrow {
            ui.add_space(SFTP_HEADING_GAP - SFTP_HEADING_INHERITED_TOP_GAP);
            ui.horizontal(|ui| {
                ui.add_space(SFTP_TOOLBAR_LEFT_PADDING);
                if show_heading {
                    self.show_heading(ui);
                }
                if narrow {
                    if show_heading {
                        ui.add_space(16.0);
                    }
                    ui.selectable_value(&mut self.narrow_focus, PaneFocus::Local, "Local");
                    ui.selectable_value(&mut self.narrow_focus, PaneFocus::Remote, "Remote");
                }
            });
            // A `selectable_value` is its own visual box, so it needs no
            // descent compensation; `ui.heading` does.
            ui.add_space(if show_heading {
                SFTP_HEADING_GAP - SFTP_HEADING_TEXT_DESCENT
            } else {
                SFTP_HEADING_GAP
            });
        } else {
            // No heading row: the tab body's own leading gap already supplies
            // most of the pane row's top inset.
            ui.add_space((SFTP_PANE_OUTER_INSET - SFTP_TAB_BODY_LEADING_GAP).max(0.0));
        }
        self.show_operation_error_banner(ui);
        self.show_connection_status_banner(ui, tab_id)
    }

    /// Shown for a failed operation that leaves the SFTP connection usable.
    fn show_operation_error_banner(&mut self, ui: &mut Ui) {
        let Some((summary, details)) = self.operation_error.clone() else {
            return;
        };
        let labels = self.file_operation_labels();
        let details = labels.text(&details);
        let mut dismiss = false;
        ui.horizontal(|ui| {
            ui.add_space(SFTP_TOOLBAR_LEFT_PADDING);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(theme::STATUS_ERROR, &summary);
                    ui.add_space(8.0);
                    if ui.small_button("Dismiss").clicked() {
                        dismiss = true;
                    }
                });
                if !details.is_empty() {
                    ui.label(RichText::new(&details).small().color(theme::TEXT_MUTED));
                }
            });
        });
        if dismiss {
            self.operation_error = None;
        }
    }

    fn show_heading(&self, ui: &mut Ui) {
        ui.heading(format!(
            "{} · {}",
            self.launch_target.kind_label(),
            self.label
        ));
        ui.label(
            RichText::new(match &self.connection_state {
                SftpConnectionState::Connecting => "Connecting…",
                SftpConnectionState::AwaitingHostKey => "Trust required",
                SftpConnectionState::Ready => "Connected",
                SftpConnectionState::Failed { .. } => "Connection failed",
                SftpConnectionState::Disconnected { .. } => "Disconnected",
            })
            .color(match self.connection_state {
                SftpConnectionState::Ready => theme::ACCENT_PRIMARY,
                SftpConnectionState::Connecting => theme::TEXT_SECONDARY,
                SftpConnectionState::AwaitingHostKey => theme::STATUS_ERROR,
                SftpConnectionState::Failed { .. } | SftpConnectionState::Disconnected { .. } => {
                    theme::STATUS_ERROR
                }
            }),
        );
    }

    /// Renders the "Connection failed"/"Disconnected" banner along with its
    /// recovery actions:
    /// - **Retry** re-attempts the connection with the same destination and
    ///   credentials -- useful for a transient failure (network blip,
    ///   momentarily unreachable host) once the underlying problem has
    ///   cleared. Works for both a totally-failed initial connect and a
    ///   later drop, since `run_worker` keeps listening for
    ///   `WorkerCommand::Reconnect` even after the first connect attempt
    ///   fails.
    /// - **Edit connection…** (only offered for an initial connect failure,
    ///   since that's the only case where the destination itself might be
    ///   wrong, e.g. a typo'd host/port) sends the tab back to the
    ///   pre-connect authentication screen with the destination fields
    ///   editable, instead of only ever being able to retry the exact same
    ///   (possibly wrong) destination.
    fn show_connection_status_banner(
        &mut self,
        ui: &mut Ui,
        tab_id: crate::tabs::TabId,
    ) -> Option<crate::tabs::AppCommand> {
        if !matches!(
            self.connection_state,
            SftpConnectionState::Failed { .. } | SftpConnectionState::Disconnected { .. }
        ) {
            return None;
        }
        let labels = self.file_operation_labels();
        #[cfg(feature = "experimental-dev-tunnels")]
        let recovery = self.files_recovery_command(
            festerm_tunnel_bridge::file_client::NavigationPreference::ChooseLocation,
        );
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        let recovery: Option<crate::tabs::AppCommand> = None;
        let needs_host_selection =
            matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_))
                && recovery.is_none();
        let display_state = match &self.connection_state {
            SftpConnectionState::Failed { summary, details } => SftpConnectionState::Failed {
                summary: summary.clone(),
                details: labels.connection_failure(details, self.has_connected_once),
            },
            SftpConnectionState::Disconnected { summary, details } => {
                SftpConnectionState::Disconnected {
                    summary: summary.clone(),
                    details: labels.text(details),
                }
            }
            other => other.clone(),
        };
        let retry_label = if needs_host_selection {
            "Choose host again…"
        } else {
            "Retry"
        };
        let action = show_connection_status_banner_ui(
            ui,
            &display_state,
            retry_label,
            !needs_host_selection,
        );
        if let Some(command) = recovery {
            if action_button(ui, ActionButtonRole::Secondary, "Choose location…").clicked() {
                return Some(command);
            }
        }
        if action.retry {
            self.request_reconnect();
        }
        if action.edit_connection {
            if let FileManagerLaunchTarget::HostFiles(target) = &self.launch_target {
                return Some(match &target.profile_id {
                    Some(identifier) => crate::tabs::AppCommand::OpenProfileEditor {
                        identifier: identifier.clone(),
                    },
                    None => crate::tabs::AppCommand::CreateProfile {
                        kind: crate::tabs::NewProfileKind::DevTunnelFiles,
                    },
                });
            }
            return Some(crate::tabs::AppCommand::RetrySftpFileManagerConnection {
                tab_id,
                target: self.launch_target.sftp()?.clone(),
            });
        }
        None
    }

    fn show_narrow(&mut self, ui: &mut Ui) {
        // Only `self.narrow_focus`'s pane renders below, so its sibling's
        // cached rect (see `last_local_pane_rect`/`last_remote_pane_rect`)
        // would otherwise keep pointing at wherever split mode last drew it
        // -- stale enough that an external file drop landing inside that
        // leftover rect could be misrouted to a pane that isn't even on
        // screen. Invalidate it up front so a drop is only ever matched
        // against a pane actually visible as of the most recent render.
        match self.narrow_focus {
            PaneFocus::Local => self.last_remote_pane_rect = None,
            PaneFocus::Remote => self.last_local_pane_rect = None,
        }
        // The pane used to be handed `ui.available_height()` -- i.e. all of
        // it -- which left the transfer rail below it nothing to occupy, so
        // the rail rendered past the bottom of the window. Budget the rail
        // first and give the pane only what is left.
        //
        // `min_inner_size` lets the window get shorter than the pane's own
        // fixed chrome plus the rail, and a pane cannot shrink below that, so
        // the leftovers scroll instead of spilling over the window edge.
        let available_height = ui.available_height();
        let width = ui.available_width();
        let rail_height = SFTP_NARROW_RAIL_HEIGHT;
        let pane_height =
            (available_height - rail_height - SFTP_SECTION_GAP).max(SFTP_PANE_MIN_HEIGHT);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(available_height)
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, pane_height),
                    Layout::top_down(Align::Min),
                    |ui| self.show_pane(ui, self.narrow_focus),
                );
                ui.add_space(SFTP_SECTION_GAP);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, rail_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.show_transfer_rail(ui, rail_height, TransferRailLayout::Horizontal);
                    },
                );
            });
    }

    fn show_pane(&mut self, ui: &mut Ui, focus: PaneFocus) {
        // A physical label never becomes pane state, an editable request path,
        // or a breadcrumb destination. Ordinary SFTP keeps its existing labels.
        let host_files_remote = focus == PaneFocus::Remote
            && matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_));
        let display_root = if host_files_remote {
            #[cfg(feature = "experimental-dev-tunnels")]
            let root = (matches!(self.connection_state, SftpConnectionState::Ready)
                && self.file_operations.current_connection()
                && !self.host_files_retired
                && self
                    .host_files_cancel
                    .as_ref()
                    .is_none_or(|cancel| !cancel.is_cancelled()))
            .then(|| {
                self.files_source.as_ref().map(|source| {
                    source.display_root_for(
                        remote_virtual_path(&self.remote_pane.current_path).unwrap_or("/"),
                    )
                })
            })
            .flatten();
            #[cfg(not(feature = "experimental-dev-tunnels"))]
            let root: Option<String> = None;
            Some(root.unwrap_or_else(|| "Shared folder".into()))
        } else {
            None
        };
        #[cfg(feature = "experimental-dev-tunnels")]
        let location_roots = if focus == PaneFocus::Remote
            && (self.files_locations_scope
                || self
                    .files_source
                    .as_ref()
                    .is_some_and(|source| source.locations.is_some()))
        {
            if matches!(self.connection_state, SftpConnectionState::Ready)
                && self.file_operations.current_connection()
                && !self.host_files_retired
                && self
                    .host_files_cancel
                    .as_ref()
                    .is_none_or(|stop| !stop.is_cancelled())
            {
                Some(
                    self.files_source
                        .as_ref()
                        .and_then(|source| source.locations.clone())
                        .unwrap_or_default(),
                )
            } else {
                Some(Vec::new())
            }
        } else {
            None
        };
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        let location_roots: Option<Vec<()>> = None;
        #[cfg(feature = "experimental-dev-tunnels")]
        let location_base = location_roots
            .as_ref()
            .and_then(|roots| {
                roots.iter().find(|root| {
                    root.contains(
                        remote_virtual_path(&self.remote_pane.current_path).unwrap_or("/"),
                    )
                })
            })
            .map(|root| root.virtual_root());
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        let location_base: Option<String> = None;
        let location_chooser =
            focus == PaneFocus::Remote && location_roots.is_some() && location_base.is_none();
        let mut request_back = false;
        let mut request_up = false;
        let mut request_home = false;
        let mut request_refresh = false;
        let mut request_create_directory = false;
        let mut request_delete = false;
        let operations_idle = self.file_operations_idle();
        let remote_delete_supported = self.remote_delete_available();
        #[cfg(feature = "experimental-dev-tunnels")]
        let files_worker_available =
            !matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_))
                || !self.host_files_retired;
        #[cfg(not(feature = "experimental-dev-tunnels"))]
        let files_worker_available =
            !matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_));
        let remote_ready = matches!(self.connection_state, SftpConnectionState::Ready)
            && self.file_operations.current_connection();
        let mut request_open: Option<SftpDirectoryItem> = None;
        let mut request_navigate_text = false;
        let mut request_breadcrumb: Option<SftpPath> = None;
        let mut focused_this_pane = false;
        let mut request_reconnect = false;
        let pane_focused = self.focused_pane == focus;
        let remote_state =
            (focus == PaneFocus::Remote).then(|| pane_state_text(&self.connection_state));
        let remote_identity = format!("· {}", self.launch_target.identity_label());
        let reconnect_visible = matches!(
            self.connection_state,
            SftpConnectionState::Disconnected { .. }
        );
        // `allocate_ui_with_layout` gives this pane an exact column in split
        // mode. Everything below is sized from that column *minus this frame's
        // own border*, because egui folds `Frame::stroke.width` into the
        // frame's margin: children sized to the outer width are 2px too wide
        // and cascade into the transfer rail and the neighbouring pane.
        let outer_width = ui.available_width();
        let outer_height = ui.available_height();
        let pane_width = (outer_width - SFTP_HAIRLINE * 2.0).max(0.0);
        let pane_height = (outer_height - SFTP_HAIRLINE * 2.0).max(0.0);
        // Header, toolbar, filter, and footer are fixed-height pane chrome.
        // The directory listing is the only flexible region, and must never
        // grow past this budget into the application status bar. `list_height`
        // is the ScrollArea's viewport specifically, so it also excludes the
        // table's own column header and the divider beneath it.
        let table_height =
            (pane_height - SFTP_PANE_CHROME_HEIGHT - SFTP_PANE_FOOTER_HEIGHT).max(0.0);
        let available_list_height =
            (table_height - SFTP_TABLE_HEADER_HEIGHT - SFTP_HAIRLINE).max(0.0);
        // Snap the viewport down to a whole number of rows. Otherwise the
        // bottom of the list lands mid-row and the footer's border slices the
        // last entry's text in half, which reads as the listing spilling into
        // the chrome below it. The rounded-off remainder stays as pane
        // background between the list and the footer.
        let list_height =
            (available_list_height / SFTP_TABLE_ROW_HEIGHT).floor() * SFTP_TABLE_ROW_HEIGHT;
        let list_bottom_slack = available_list_height - list_height;
        let path_labels = self.file_operation_labels();
        let pane_frame_response = crate::software_background::show_frame(
            ui,
            egui::Frame::new()
                .fill(theme::SURFACE_WINDOW)
                // The mockup uses the same subtle border for every pane
                // regardless of focus (`.fsftp-pane { border-left: 1px solid
                // var(--fsftp-border); }`); highlighting the focused pane with
                // an accent border made LOCAL/REMOTE look inconsistently
                // outlined depending on which pane last had focus, so both
                // panes now always use the subtle border.
                .stroke(egui::Stroke::new(SFTP_HAIRLINE, theme::BORDER_SUBTLE))
                .corner_radius(egui::CornerRadius::same(SFTP_PANE_CORNER_RADIUS))
                .inner_margin(egui::Margin::same(SFTP_PANE_INNER_PADDING)),
            |ui| {
                ui.style_mut().spacing.item_spacing = egui::vec2(0.0, 0.0);
                let pane = pane_mut(self, focus);
                let display_path = path_labels.mapped_path(&pane.current_path);
                if location_chooser {pane.editing_path=false;pane.path_text.clear();}
                let interactions_enabled = !(focus == PaneFocus::Remote && pane.stale);
                let error_summary = pane.error.clone();
                let error_details = pane.details.as_ref().map(|text|if focus==PaneFocus::Remote {path_labels.text(text)}else{text.clone()});
                let footer_items = pane.item_count();
                let footer_selection = footer_summary(pane);
                ui.vertical(|ui| {
                    egui::Frame::new()
                        .fill(theme::SURFACE_TERMINAL)
                        .stroke(egui::Stroke::NONE)
                        // Repeat the pane's top corners; see
                        // `SFTP_PANE_CORNER_RADIUS`.
                        .corner_radius(egui::CornerRadius {
                            nw: SFTP_PANE_CORNER_RADIUS,
                            ne: SFTP_PANE_CORNER_RADIUS,
                            sw: 0,
                            se: 0,
                        })
                        .inner_margin(egui::Margin::ZERO)
                        .show(ui, |ui| {
                            pane_chrome_row(ui, pane_width, SFTP_PANE_HEADER_HEIGHT, |ui| {
                                ui.add_space(SFTP_PANE_HEAD_PADDING);
                                let (icon_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                paint_sftp_glyph(
                                    ui.painter(),
                                    match focus {
                                        PaneFocus::Local => SftpGlyph::LocalPane,
                                        PaneFocus::Remote => SftpGlyph::RemotePane,
                                    },
                                    icon_rect,
                                    if focus == PaneFocus::Remote {
                                        theme::ACCENT_PRIMARY
                                    } else {
                                        theme::TEXT_SECONDARY
                                    },
                                );
                                ui.add_space(7.0);
                                ui.label(
                                    RichText::new(focus.label().to_ascii_uppercase())
                                        .font(font_for_text_role(SftpTextRole::PaneLabel))
                                        .strong(),
                                );
                                // The pane's `item_spacing` is zeroed so the fixed
                                // row heights stay predictable, so the gap that the
                                // mockup shows around the "LOCAL · This computer"
                                // separator has to be added explicitly. Without it
                                // the label ran together as "LOCAL· This computer".
                                ui.add_space(7.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    // Mockup `.fsftp-pane-head { padding: 0 11px }`
                                    // -- the right inset has to be added by hand
                                    // because this reversed layout starts at the
                                    // row's right edge.
                                    ui.add_space(SFTP_PANE_HEAD_PADDING);
                                    if let Some((state, color)) = remote_state {
                                        if reconnect_visible
                                            && ui.small_button("Reconnect").clicked()
                                        {
                                            request_reconnect = true;
                                        }
                                        ui.label(
                                            RichText::new(state)
                                                .font(font_for_text_role(SftpTextRole::PaneMeta))
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(SFTP_STATUS_DOT_SIZE, SFTP_STATUS_DOT_SIZE),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            SFTP_STATUS_DOT_SIZE / 2.0,
                                            color,
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(if pane.is_writable() {
                                                "Writable"
                                            } else {
                                                "Read only"
                                            })
                                            .font(font_for_text_role(SftpTextRole::PaneMeta))
                                            .color(theme::TEXT_SECONDARY),
                                        );
                                    }
                                    ui.add_space(7.0);
                                    // Reserve status/actions before allowing the identity
                                    // to consume the remaining header width.
                                    ui.allocate_ui_with_layout(
                                        ui.available_size_before_wrap(),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            #[cfg(feature="experimental-dev-tunnels")]
                                            if let Some(roots)=&location_roots {
                                                ui.menu_button("Allowed locations",|ui| {
                                                    for root in roots {
                                                        let mut label=festerm_sftp::path::display_name(root.label.as_str());
                                                        if !root.available{label.push_str(" · Unavailable");}else if !root.mutations_available {label.push_str(" · Changes unavailable");}
                                                        if ui.add_enabled(root.available,egui::Button::new(label).wrap()).clicked(){request_breadcrumb=Some(SftpPath::remote(root.virtual_root()));ui.close();}
                                                    }
                                                });
                                                return;
                                            }
                                            let identity = match focus {
                                                PaneFocus::Local => "· This computer".to_owned(),
                                                PaneFocus::Remote => remote_identity.clone(),
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&identity)
                                                        .font(font_for_text_role(SftpTextRole::PaneMeta))
                                                        .color(theme::TEXT_SECONDARY),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(identity);
                                        },
                                    );
                                });
                            });
                        });
                    pane_divider(ui, pane_width);
                    ui.add_enabled_ui(interactions_enabled, |ui| {
                        egui::Frame::new()
                            .fill(theme::SURFACE_WINDOW)
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(0.0)
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| {
                                pane_chrome_row(ui, pane_width, SFTP_PANE_TOOLBAR_HEIGHT, |ui| {
                                    ui.add_space(SFTP_TOOLBAR_PADDING);
                                    if toolbar_icon_button(
                                        ui,
                                        SftpGlyph::Back,
                                        &format!("Back {} folder", focus.label()),
                                    )
                                    .clicked()
                                    {
                                        request_back = true;
                                    }
                                    if ui.add_enabled_ui(
                                        !location_chooser && (display_root.is_none() || remote_virtual_path(&pane.current_path).is_some_and(|path|path!=location_base.as_deref().unwrap_or("/"))),
                                        |ui| toolbar_icon_button(ui, SftpGlyph::Up, &format!("Up {} folder", focus.label())),
                                    ).inner.clicked()
                                    {
                                        request_up = true;
                                    }
                                    if toolbar_icon_button(
                                        ui,
                                        SftpGlyph::Home,
                                        &format!("Home {} folder", focus.label()),
                                    )
                                    .clicked()
                                    {
                                        request_home = true;
                                    }
                                    if toolbar_icon_button(
                                        ui,
                                        SftpGlyph::Refresh,
                                        &format!("Refresh {} folder", focus.label()),
                                    )
                                    .clicked()
                                    {
                                        request_refresh = true;
                                    }
                                    ui.add_space(SFTP_TOOLBAR_NAV_GAP);
                                    if pane.editing_path {
                                        let response = ui.add(
                                            TextEdit::singleline(&mut pane.path_text)
                                                .id(path_field_id(focus))
                                                .hint_text("Enter path")
                                                .desired_width(f32::INFINITY)
                                                .font(font_for_text_role(SftpTextRole::Breadcrumb)),
                                        );
                                        if pane.path_focus_requested {
                                            response.request_focus();
                                            pane.path_focus_requested = false;
                                        }
                                        if response.lost_focus()
                                            && ui.input(|input| input.key_pressed(Key::Enter))
                                        {
                                            pane.editing_path = false;
                                            request_navigate_text = true;
                                        }
                                    } else {
                                        // Pre-register a click-sensing background BEFORE the
                                        // breadcrumb buttons are painted. egui resolves overlapping
                                        // same-layer widgets by picking whichever was registered
                                        // last, so if this background sense were registered *after*
                                        // the buttons (as it previously was, via
                                        // `bar.response.interact(Sense::click())` following the
                                        // Frame::show call), it would shadow every button
                                        // underneath and permanently break single-click
                                        // breadcrumb navigation. Registering it first lets the
                                        // buttons (added afterwards) win the hit test, while empty
                                        // space in the bar still supports double-click-to-edit.
                                        // The gap between the nav buttons and the
                                        // breadcrumb has to be subtracted too, or
                                        // the bar overshoots the toolbar's right
                                        // inset and stops lining up with the filter
                                        // field directly beneath it.
                                        let breadcrumb_width = (pane_width
                                            - SFTP_TOOL_BUTTON_SIZE * 4.0
                                            - SFTP_TOOLBAR_NAV_GAP
                                            - SFTP_TOOLBAR_PADDING * 2.0)
                                            .max(0.0);
                                        let bar_rect = egui::Rect::from_min_size(
                                            ui.cursor().min,
                                            egui::vec2(breadcrumb_width, SFTP_BREADCRUMB_HEIGHT),
                                        );
                                        let bar_bg_id =
                                            ui.make_persistent_id((focus, "breadcrumb-bg"));
                                        let bar_bg_response =
                                            ui.interact(bar_rect, bar_bg_id, Sense::click());
                                        let bar = egui::Frame::new()
                                            .fill(theme::SURFACE_TAB_INACTIVE)
                                            .stroke(egui::Stroke::new(
                                                SFTP_HAIRLINE,
                                                theme::BORDER_SUBTLE,
                                            ))
                                            .corner_radius(5.0)
                                            .inner_margin(egui::Margin::symmetric(7, 0))
                                            .show(ui, |ui| {
                                                // 7px inner margin per side plus
                                                // this frame's own border, both of
                                                // which egui counts as margin.
                                                let content_width =
                                                    (breadcrumb_width - 14.0 - SFTP_HAIRLINE * 2.0)
                                                        .max(0.0);
                                                ui.set_min_width(content_width);
                                                ui.set_max_width(content_width);
                                                ui.set_min_height(SFTP_BREADCRUMB_HEIGHT);
                                                // The toolbar has a fixed height. Keep long
                                                // paths in its viewport instead of wrapping
                                                // ancestor buttons over the filter/actions.
                                                egui::ScrollArea::horizontal()
                                                    .id_salt((focus, "breadcrumb-scroll"))
                                                    .max_width(content_width)
                                                    .max_height(SFTP_BREADCRUMB_HEIGHT)
                                                    .auto_shrink([false, false])
                                                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                                                    .stick_to_right(true)
                                                    .show(ui, |ui| {
                                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                                        ui.horizontal_centered(|ui| {
                                                            let mut previous_label_was_root_slash = false;
                                                            for (index, segment) in
                                                                display_location_breadcrumb_segments(&display_path, display_root.as_deref(), location_base.as_deref(),location_chooser)
                                                                    .into_iter()
                                                                    .enumerate()
                                                            {
                                                                // The root segment's own label is already
                                                                // "/" (see `breadcrumb_segments`), so adding
                                                                // another "/" separator right after it would
                                                                // render as "//" before the next segment
                                                                // (e.g. "//config" instead of "/config").
                                                                if index > 0
                                                                    && !previous_label_was_root_slash
                                                                {
                                                                    ui.label(
                                                                        RichText::new("/")
                                                                            .font(font_for_text_role(
                                                                                SftpTextRole::Breadcrumb,
                                                                            ))
                                                                            .color(theme::TEXT_MUTED),
                                                                    );
                                                                }
                                                                previous_label_was_root_slash =
                                                                    segment.label == "/";
                                                                let text =
                                                                    RichText::new(festerm_sftp::path::display_name(&segment.label))
                                                                        .font(font_for_text_role(
                                                                            SftpTextRole::Breadcrumb,
                                                                        ))
                                                                        .color(if segment.current {
                                                                            theme::TEXT_PRIMARY
                                                                        } else {
                                                                            theme::TEXT_SECONDARY
                                                                        });
                                                                if segment.current {
                                                                    ui.label(text);
                                                                } else if ui
                                                                    .add(
                                                                        egui::Button::new(text)
                                                                            .fill(Color32::TRANSPARENT)
                                                                            .stroke(egui::Stroke::NONE)
                                                                            .min_size(egui::vec2(
                                                                                0.0, 18.0,
                                                                            )),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    request_breadcrumb = Some(segment.path);
                                                                }
                                                            }
                                                        });
                                                    });
                                            });
                                        let _ = bar.response;
                                        bar_bg_response.widget_info(|| {
                                            WidgetInfo::labeled(
                                                WidgetType::Button,
                                                true,
                                                format!(
                                                    "{} path {}",
                                                    focus.label(),
                                                    if location_chooser {"Choose an allowed location".into()}else{location_base.as_ref().and_then(|base|remote_virtual_path(&pane.current_path).and_then(|path|path.strip_prefix(base))).filter(|relative|!relative.is_empty()).map_or_else(||if location_base.is_some(){"/".into()}else{path_labels.path(&pane.current_path)},str::to_owned)}
                                                ),
                                            )
                                        });
                                        if !location_chooser && bar_bg_response.double_clicked() {
                                            if let Some(base)=&location_base {pane.path_text=remote_virtual_path(&pane.current_path).and_then(|path|path.strip_prefix(base)).filter(|path|!path.is_empty()).unwrap_or("/").to_owned();}
                                            pane.editing_path = true;
                                            pane.path_focus_requested = true;
                                        }
                                    }
                                });
                            });
                        pane_divider(ui, pane_width);
                        egui::Frame::new()
                            .fill(theme::SURFACE_WINDOW)
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(0.0)
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| {
                                let mut filter_text = pane.filter.clone();
                                let filter_response = pane_chrome_row(
                                    ui,
                                    pane_width,
                                    SFTP_PANE_FILTER_ROW_HEIGHT,
                                    |ui| {
                                        ui.add_space(SFTP_FILTER_ROW_PADDING);
                                        show_filter_field(
                                            ui,
                                            &mut filter_text,
                                            focus,
                                            (pane_width - SFTP_FILTER_ROW_PADDING * 2.0).max(0.0),
                                        )
                                    },
                                );
                                if pane.filter_focus_requested {
                                    filter_response.request_focus();
                                    pane.filter_focus_requested = false;
                                }
                                if filter_response.changed() {
                                    pane.set_filter(filter_text);
                                }
                            });
                    });
                    pane_chrome_row(ui, pane_width, SFTP_PANE_ACTION_ROW_HEIGHT, |ui| {
                        ui.add_space(SFTP_TOOLBAR_PADDING);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let writable = operations_idle && files_worker_available
                            && !pane.loading
                            && !pane.stale
                            && pane.is_writable()
                            && (focus == PaneFocus::Local || remote_ready);
                        let create = action_button_enabled(ui, writable, ActionButtonRole::Secondary, "New directory");
                        create.widget_info(|| {
                            WidgetInfo::labeled(
                                WidgetType::Button,
                                writable,
                                format!("New directory in {} folder", focus.label()),
                            )
                        });
                        request_create_directory = create.clicked();
                        let delete_enabled = writable && (focus == PaneFocus::Local || remote_delete_supported)
                            && pane.selected_count() > 0
                            && pane.selected_count() <= SftpTransferManager::max_batch_items()
                            && {
                                let selected = pane.selected_items();
                                selected.len() == pane.selected_count() && selected.iter().all(|item|
                                    item.file_type != SftpEntryType::Other
                                    && (!host_files_remote || files_item_writable(item))
                                    && item.path.parent_directory() == pane.current_path
                                    && item.path.file_name().is_ok())
                            };
                        let delete = action_button_enabled(ui, delete_enabled, ActionButtonRole::DangerOutline, "Delete");
                        delete.widget_info(|| {
                            WidgetInfo::labeled(
                                WidgetType::Button,
                                delete_enabled,
                                format!("Delete selected {} items", focus.label()),
                            )
                        });
                        request_delete = delete.clicked();
                        if focus == PaneFocus::Remote && !remote_delete_supported {
                            delete.on_disabled_hover_text("Remote delete is unavailable for this Files connection.");
                        } else {
                            delete.on_disabled_hover_text(format!("Select up to {} files, links or directories in this folder. Directories must be empty.", SftpTransferManager::max_batch_items()));
                        }
                    });
                    if let Some(error) = error_summary {
                        egui::Frame::new()
                            .fill(theme::STATUS_ERROR.gamma_multiply(0.12))
                            .stroke(egui::Stroke::new(
                                1.0,
                                theme::STATUS_ERROR.gamma_multiply(0.65),
                            ))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(9, 7))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(error)
                                            .font(font_for_text_role(SftpTextRole::Filter))
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    if let Some(details) = &error_details {
                                        ui.label(
                                            RichText::new(details)
                                                .font(font_for_text_role(SftpTextRole::Filter))
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                    }
                                    if interactions_enabled && ui.small_button("Retry").clicked() {
                                        request_refresh = true;
                                    }
                                });
                            });
                    }
                    crate::software_background::show_frame(
                        ui,
                        egui::Frame::new()
                            .fill(theme::SURFACE_WINDOW)
                            // No border here. The pane's own frame already outlines
                            // this region, so a second stroke painted a doubled
                            // hairline down the pane's left/right edges *and* stole
                            // 2px from the table's width budget (egui folds
                            // `stroke.width` into `Frame::total_margin`).
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(0.0)
                            .inner_margin(egui::Margin::ZERO),
                        |ui| {
                            ui.set_min_width(pane_width);
                            ui.set_max_width(pane_width);
                            let columns = sftp_table_columns(pane_width);
                            ui.horizontal(|ui| {
                                for (index, (title, column, align)) in [
                                    ("Name", SftpSortColumn::Name, CellAlign::Left),
                                    ("Size", SftpSortColumn::Size, CellAlign::Right),
                                    ("Modified", SftpSortColumn::Modified, CellAlign::Left),
                                    ("Type", SftpSortColumn::Type, CellAlign::Left),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    let response = show_table_header_cell(
                                        ui,
                                        columns[index],
                                        align,
                                        title,
                                        pane.sort.column == column,
                                        pane.sort.descending,
                                    );
                                    if interactions_enabled && response.clicked() {
                                        pane.set_sort(column);
                                    }
                                }
                            });
                            pane_divider(ui, pane_width);
                            let table_entries = pane.visible_entries();
                            let placeholder = pane.loading || table_entries.is_empty();
                            let scroll_area = ScrollArea::vertical()
                                .id_salt(("sftp-pane", focus))
                                .max_height(list_height)
                                .vertical_scroll_offset(pane.scroll_offset)
                                // Claim the whole listing viewport even when the
                                // directory is short, so the footer stays pinned
                                // to the pane's bottom edge instead of floating
                                // up under a half-empty table.
                                .auto_shrink([false, false]);
                            let mut show_rows = |ui: &mut Ui, range: std::ops::Range<usize>| {
                                if pane.loading {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("Loading…")
                                            .font(font_for_text_role(SftpTextRole::TableBody))
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    return;
                                }
                                if table_entries.is_empty() {
                                    ui.add_space(8.0);
                                    if pane
                                        .snapshot
                                        .as_ref()
                                        .is_some_and(|snapshot| snapshot.entries.is_empty())
                                    {
                                        ui.label(
                                            RichText::new(if location_chooser {"Choose an allowed location."}else{"This folder is empty."})
                                                .font(font_for_text_role(SftpTextRole::TableBody))
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(format!(
                                                "No items match \"{}\".",
                                                pane.filter
                                            ))
                                            .font(font_for_text_role(SftpTextRole::TableBody))
                                            .color(theme::TEXT_SECONDARY),
                                        );
                                        if interactions_enabled
                                            && action_button(ui, ActionButtonRole::Secondary, "Clear filter").clicked()
                                        {
                                            pane.clear_filter();
                                        }
                                    }
                                    return;
                                }
                                for item in &table_entries[range] {
                                    let key = path_key(&item.path);
                                    let selected = pane.selected_paths.contains(&key);
                                    let row = egui::Frame::new()
                                        .fill(if selected {
                                            theme::SURFACE_SELECTION
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        // The selection outline is painted
                                        // *inside* the row rect below rather
                                        // than set as a `Frame` stroke: a
                                        // stroke (even a transparent one)
                                        // widens every row by 2px, which made
                                        // the listing wider than its pane and
                                        // forced a horizontal scrollbar.
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(0.0)
                                        .inner_margin(egui::Margin::symmetric(0, 0))
                                        .show(ui, |ui| {
                                            ui.set_min_height(SFTP_TABLE_ROW_HEIGHT);
                                            ui.set_max_height(SFTP_TABLE_ROW_HEIGHT);
                                            ui.horizontal(|ui| {
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(columns[0], SFTP_TABLE_ROW_HEIGHT),
                                                    Layout::left_to_right(Align::Center),
                                                    |ui| {
                                                        // See show_table_text_cell: force the
                                                        // full column width so the following
                                                        // Size/Modified/Type cells line up under
                                                        // their headers instead of collapsing
                                                        // against the (usually much shorter) name.
                                                        ui.set_min_width(columns[0]);
                                                        ui.set_max_width(
                                                            (columns[0] - SFTP_TABLE_CELL_PADDING)
                                                                .max(0.0),
                                                        );
                                                        ui.add_space(SFTP_TABLE_CELL_PADDING);
                                                        // See `show_filter_field`: paint the
                                                        // icon through an allocated rect (not
                                                        // directly at `ui.cursor().min`) so this
                                                        // row's `Align::Center` layout actually
                                                        // vertically centers it against the name
                                                        // label beside it.
                                                        let (icon_rect, _) = ui
                                                            .allocate_exact_size(
                                                                egui::vec2(15.0, 15.0),
                                                                egui::Sense::hover(),
                                                            );
                                                        if host_files_remote && item.file_type == SftpEntryType::Other {
                                                            icon::paint(ui.painter(), Icon::Warning, icon_rect, theme::TEXT_SECONDARY);
                                                        } else { paint_sftp_glyph(
                                                            ui.painter(),
                                                            item_glyph(item),
                                                            icon_rect,
                                                            if selected {
                                                                theme::TEXT_PRIMARY
                                                            } else {
                                                                theme::TEXT_SECONDARY
                                                            },
                                                        ); }
                                                        ui.add_space(5.0);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&item.name)
                                                                    .font(font_for_text_role(
                                                                        SftpTextRole::TableBody,
                                                                    ))
                                                                    .color(theme::TEXT_PRIMARY),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                                show_table_text_cell(
                                                    ui,
                                                    columns[1],
                                                    CellAlign::Right,
                                                    RichText::new(format_size(item.size))
                                                        .font(font_for_text_role(
                                                            SftpTextRole::TableMetadata,
                                                        ))
                                                        .color(if selected {
                                                            theme::TEXT_PRIMARY
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        }),
                                                );
                                                show_table_text_cell(
                                                    ui,
                                                    columns[2],
                                                    CellAlign::Left,
                                                    RichText::new(format_modified(
                                                        item.modified_at,
                                                    ))
                                                    .font(font_for_text_role(
                                                        SftpTextRole::TableMetadata,
                                                    ))
                                                    .color(if selected {
                                                        theme::TEXT_PRIMARY
                                                    } else {
                                                        theme::TEXT_SECONDARY
                                                    }),
                                                );
                                                show_table_text_cell(
                                                    ui,
                                                    columns[3],
                                                    CellAlign::Left,
                                                    RichText::new(if host_files_remote && item.file_type == SftpEntryType::Other { "Unavailable" } else { item_type_label(item) })
                                                        .font(font_for_text_role(
                                                            SftpTextRole::TableBody,
                                                        ))
                                                        .color(if selected {
                                                            theme::TEXT_PRIMARY
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        }),
                                                );
                                            });
                                        });
                                    let response = row.response.interact(Sense::click_and_drag());
                                    let unavailable = host_files_remote && item.file_type == SftpEntryType::Other;
                                    let response = if unavailable {
                                        response.on_hover_text("This remote entry is unavailable. It cannot be opened or transferred.")
                                    } else { response };
                                    if interactions_enabled && !unavailable {
                                        // Dragging an item that isn't part of
                                        // the current selection starts a
                                        // fresh single-item drag (matching
                                        // Finder/Explorer), rather than
                                        // silently dragging whatever was
                                        // selected before.
                                        if response.drag_started() && !selected {
                                            pane.select_single(&item.path);
                                            pane.cursor_path = Some(key.clone());
                                        }
                                        response.dnd_set_drag_payload(SftpPaneDragPayload {
                                            source: focus,
                                        });
                                    }
                                    // Reveal in Finder/Explorer (issue #137's
                                    // follow-up comment): local-pane-only,
                                    // matches Finder/Explorer's own
                                    // single-item-or-first-of-selection
                                    // semantics rather than acting on every
                                    // selected item at once.
                                    if interactions_enabled && focus == PaneFocus::Local {
                                        let reveal_target =
                                            if selected && pane.selected_paths.len() > 1 {
                                                table_entries
                                                    .iter()
                                                    .find(|candidate| {
                                                        pane.selected_paths
                                                            .contains(&path_key(&candidate.path))
                                                    })
                                                    .map(|candidate| candidate.path.clone())
                                                    .unwrap_or_else(|| item.path.clone())
                                            } else {
                                                item.path.clone()
                                            };
                                        response.context_menu(|ui| {
                                            if ui.button(reveal_in_file_manager_label()).clicked() {
                                                if let SftpPath::Local(path) = &reveal_target {
                                                    if let Err(error) = reveal_in_file_manager(path)
                                                    {
                                                        pane.set_error(
                                                            "Couldn't reveal the item.".to_owned(),
                                                            error,
                                                        );
                                                    }
                                                }
                                                ui.close();
                                            }
                                        });
                                    }
                                    // Mockup `.fsftp-table td { border-bottom:
                                    // 1px solid rgba(53,65,78,.46) }` -- the
                                    // row rules the mockup uses to keep long
                                    // listings scannable.
                                    ui.painter().hline(
                                        response.rect.x_range(),
                                        response.rect.bottom() - 0.5,
                                        egui::Stroke::new(
                                            SFTP_HAIRLINE,
                                            theme::BORDER_SUBTLE.gamma_multiply(0.46),
                                        ),
                                    );
                                    if selected && pane_focused {
                                        ui.painter().rect_stroke(
                                            response.rect,
                                            0.0,
                                            egui::Stroke::new(SFTP_HAIRLINE, theme::ACCENT_PRIMARY),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    response.widget_info(|| {
                                        WidgetInfo::labeled(
                                            WidgetType::SelectableLabel,
                                            true,
                                            format!("{} {}", focus.label(), item.name),
                                        )
                                    });
                                    if interactions_enabled && response.clicked() {
                                        focused_this_pane = true;
                                        if ui.input(|input| input.modifiers.shift) {
                                            let anchor_key = pane
                                                .selected_anchor
                                                .clone()
                                                .or_else(|| pane.cursor_path.clone())
                                                .unwrap_or_else(|| key.clone());
                                            let anchor_index = table_entries
                                                .iter()
                                                .position(|candidate| {
                                                    path_key(&candidate.path) == anchor_key
                                                })
                                                .unwrap_or_default();
                                            let current_index = table_entries
                                                .iter()
                                                .position(|candidate| {
                                                    path_key(&candidate.path) == key
                                                })
                                                .unwrap_or(anchor_index);
                                            let start = anchor_index.min(current_index);
                                            let end = anchor_index.max(current_index);
                                            pane.selected_paths = table_entries[start..=end]
                                                .iter()
                                                .map(|candidate| path_key(&candidate.path))
                                                .collect();
                                            pane.selected_anchor = Some(anchor_key);
                                        } else if ui.input(|input| input.modifiers.command) {
                                            if !pane.selected_paths.remove(&key) {
                                                pane.selected_paths.insert(key.clone());
                                            }
                                            pane.selected_anchor = Some(key.clone());
                                        } else {
                                            pane.select_single(&item.path);
                                        }
                                        pane.cursor_path = Some(key.clone());
                                    }
                                    if interactions_enabled && response.double_clicked() {
                                        request_open = Some(item.clone());
                                    }
                                }
                            };
                            let scroll_output = if placeholder {
                                scroll_area.show(ui, |ui| show_rows(ui, 0..0))
                            } else {
                                scroll_area.show_rows(
                                    ui,
                                    SFTP_TABLE_ROW_HEIGHT,
                                    table_entries.len(),
                                    show_rows,
                                )
                            };
                            pane.update_scroll_offset(scroll_output.state.offset.y);
                            // ScrollArea only claims the height its content
                            // needs. Reserve its remaining viewport explicitly
                            // so the footer is anchored to the pane bottom,
                            // instead of floating beneath a short listing.
                            // ScrollArea now claims its full viewport via
                            // `auto_shrink([false, false])`, so no residual space
                            // needs reserving here.
                        },
                    );
                    ui.add_space(list_bottom_slack);
                    // A full bordered "chip" here (as previously drawn with
                    // `.stroke(...)` on all sides plus rounded corners) reads as
                    // an unrelated boxed-in outline sitting awkwardly below the
                    // file list. The mockup instead uses a flat `border-top`
                    // divider, so match that: no corner radius/side borders, and
                    // a single hairline painted along the top edge only.
                    let footer_response = egui::Frame::new()
                        .fill(theme::SURFACE_WINDOW)
                        .stroke(egui::Stroke::NONE)
                        // Repeat the pane's bottom corners; see
                        // `SFTP_PANE_CORNER_RADIUS`.
                        .corner_radius(egui::CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: SFTP_PANE_CORNER_RADIUS,
                            se: SFTP_PANE_CORNER_RADIUS,
                        })
                        .inner_margin(egui::Margin::ZERO)
                        .show(ui, |ui| {
                            pane_chrome_row(ui, pane_width, SFTP_PANE_FOOTER_HEIGHT, |ui| {
                                ui.add_space(SFTP_PANE_FOOTER_PADDING);
                                ui.label(
                                    RichText::new(format!("{footer_items} items"))
                                        .font(font_for_text_role(SftpTextRole::Footer))
                                        .color(theme::TEXT_MUTED),
                                );
                                // Mockup `.fsftp-pane-foot { gap: 8px }`. The
                                // pane zeroes `item_spacing`, so without these the
                                // footer ran together as "35 items\u{b7}0 selected".
                                ui.add_space(SFTP_PANE_FOOTER_GAP);
                                ui.label(
                                    RichText::new("·")
                                        .font(font_for_text_role(SftpTextRole::Footer))
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(SFTP_PANE_FOOTER_GAP);
                                ui.label(
                                    RichText::new(footer_selection)
                                        .font(font_for_text_role(SftpTextRole::Footer))
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                        })
                        .response;
                    ui.painter().hline(
                        footer_response.rect.x_range(),
                        footer_response.rect.top(),
                        egui::Stroke::new(1.0, theme::BORDER_SUBTLE),
                    );
                });
            },
        )
        .response;
        // A pane-to-pane drag (issue #137) lands here: any item drag started
        // in `focus`'s row loop above sets an `SftpPaneDragPayload` via
        // `dnd_set_drag_payload`; releasing it anywhere inside the *other*
        // pane's frame reads it back via `dnd_release_payload` (which
        // already gates on `contains_pointer()` and the mouse actually
        // having been released this frame) and reuses `queue_transfer`'s
        // existing selection-based transfer pipeline -- the same one the
        // toolbar/rail buttons use -- so a drag enqueues exactly what a
        // click on those buttons would have.
        if let Some(payload) = pane_frame_response.dnd_release_payload::<SftpPaneDragPayload>() {
            if pane_drop_should_transfer(payload.source, focus) {
                self.queue_transfer(payload.source);
            }
        }
        match focus {
            PaneFocus::Local => self.last_local_pane_rect = Some(pane_frame_response.rect),
            PaneFocus::Remote => self.last_remote_pane_rect = Some(pane_frame_response.rect),
        }
        if focused_this_pane {
            self.focused_pane = focus;
        }
        if request_reconnect {
            self.request_reconnect();
        }
        if request_back {
            self.navigate_back(focus);
        }
        if request_up {
            self.navigate_up(focus);
        }
        if request_home {
            self.navigate_home(focus);
        }
        if request_create_directory {
            self.review_file_operation(focus, false);
        }
        if request_delete {
            self.review_file_operation(focus, true);
        }
        if request_refresh {
            self.refresh_pane(focus);
        }
        if request_navigate_text {
            self.navigate_to_text(focus);
        }
        if let Some(path) = request_breadcrumb {
            self.navigate_to_path(focus, path);
        }
        if let Some(item) = request_open {
            self.open_item(focus, &item);
        }
    }

    fn show_transfer_rail(&mut self, ui: &mut Ui, rail_height: f32, layout: TransferRailLayout) {
        // In split mode this is rendered inside an explicitly allocated
        // `SFTP_TRANSFER_RAIL_WIDTH` column. `vertical_centered` can
        // otherwise inherit the parent window's unconstrained width and
        // cause its Frame to grow, pushing the remote pane off-screen.
        let rail_width = match layout {
            TransferRailLayout::Vertical => SFTP_TRANSFER_RAIL_WIDTH,
            TransferRailLayout::Horizontal => ui.available_width(),
        };
        ui.set_min_width(rail_width);
        ui.set_max_width(rail_width);
        let upload = self.pane_transfer_action(PaneFocus::Local);
        let download = self.pane_transfer_action(PaneFocus::Remote);
        // Mockup `.fsftp-transferrail` is a *full-height* column with
        // `justify-content: center`, so the two buttons sit as a centred
        // group. The previous fixed 24px top pad left visibly more space
        // above the buttons than below them.
        let rail_padding = SFTP_TRANSFER_RAIL_PADDING;
        let inner_width = (rail_width - rail_padding * 2.0 - SFTP_HAIRLINE * 2.0).max(0.0);
        let content_height = match layout {
            TransferRailLayout::Vertical => {
                SFTP_TRANSFER_BUTTON_HEIGHT * 2.0 + SFTP_TRANSFER_RAIL_BUTTON_GAP
            }
            TransferRailLayout::Horizontal => SFTP_TRANSFER_BUTTON_HEIGHT,
        };
        let content_width = SFTP_TRANSFER_BUTTON_WIDTH * 2.0 + SFTP_TRANSFER_RAIL_BUTTON_GAP;
        let inner_height =
            (rail_height - rail_padding * 2.0 - SFTP_HAIRLINE * 2.0).max(content_height);
        egui::Frame::new()
            .fill(theme::SURFACE_TERMINAL)
            .stroke(egui::Stroke::new(SFTP_HAIRLINE, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(SFTP_PANE_CORNER_RADIUS))
            .inner_margin(egui::Margin::same(rail_padding as i8))
            .show(ui, |ui| {
                // The 8px inner margin per side *plus* this frame's own
                // border, which egui counts as margin too. Without the
                // border term the rail rendered 78px wide inside its 76px
                // column and nudged both panes outward.
                ui.set_min_width(inner_width);
                ui.set_max_width(inner_width);
                ui.set_min_height(inner_height);
                let mut add_buttons = |ui: &mut Ui, gap: f32| {
                    let upload_button = transfer_button(
                        ui,
                        SftpGlyph::TransferToRemote,
                        "Upload\nto Remote",
                        "Upload to Remote",
                        upload.enabled,
                    );
                    if let Some(reason) = &upload.reason {
                        upload_button.clone().on_disabled_hover_text(reason);
                    }
                    if upload_button.clicked() {
                        self.queue_transfer(PaneFocus::Local);
                    }
                    ui.add_space(gap);
                    let download_button = transfer_button(
                        ui,
                        SftpGlyph::TransferToLocal,
                        "Download\nto Local",
                        "Download to Local",
                        download.enabled,
                    );
                    if let Some(reason) = &download.reason {
                        download_button.clone().on_disabled_hover_text(reason);
                    }
                    if download_button.clicked() {
                        self.queue_transfer(PaneFocus::Remote);
                    }
                };
                match layout {
                    TransferRailLayout::Vertical => {
                        ui.add_space(((inner_height - content_height) / 2.0).max(0.0));
                        ui.vertical_centered(|ui| {
                            add_buttons(ui, SFTP_TRANSFER_RAIL_BUTTON_GAP);
                        });
                    }
                    // Stacked (narrow) mode puts the rail under the pane as a
                    // short bar, so the buttons run across it instead of down
                    // it and are centred horizontally as a group.
                    TransferRailLayout::Horizontal => {
                        ui.horizontal(|ui| {
                            ui.add_space(((inner_width - content_width) / 2.0).max(0.0));
                            add_buttons(ui, SFTP_TRANSFER_RAIL_BUTTON_GAP);
                        });
                    }
                }
            });
    }

    fn show_transfer_drawer(&mut self, ui: &mut Ui) {
        let drawer_height_id = ui.id().with("sftp_transfer_drawer_height");
        if !self.transfer_drawer.has_work() {
            ui.data_mut(|data| data.remove::<f32>(drawer_height_id));
            return;
        }
        let top = ui.cursor().top();
        let summary = self
            .transfer_drawer
            .summary()
            .expect("non-empty transfer drawer has a summary");
        let path_labels = self.file_operation_labels();
        let upload_retry_refusal = self.files_upload_refusal();
        let mut commands = Vec::new();
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(theme::SURFACE_TERMINAL)
            .stroke(egui::Stroke::new(1.0, theme::BORDER_SUBTLE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                if let Some(command) =
                    show_transfer_drawer_heading(ui, &mut self.transfer_drawer, &summary)
                {
                    commands.push(command);
                }
                if let Some(notice) = self.transfer_drawer.retirement_notice() {
                    ui.label(
                        RichText::new(notice)
                            .font(font_for_text_role(SftpTextRole::TransferMeta))
                            .color(theme::TEXT_SECONDARY),
                    );
                }
                if let Some(progress) = summary.progress {
                    show_transfer_progress(ui, progress, &summary.current_state, None);
                }
                ScrollArea::vertical()
                    .id_salt("sftp_transfer_history")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        show_transfer_history_rows(ui, &self.transfer_drawer.items, |ui, item| {
                            ui.separator();
                            show_transfer_history_heading(
                                ui,
                                item,
                                &path_labels.path(&item.request.source),
                                &path_labels.path(
                                    item.destination
                                        .as_ref()
                                        .unwrap_or(&item.request.destination),
                                ),
                            );
                            if let Some(total) = item.total_bytes {
                                let progress = if total == 0 {
                                    0.0
                                } else {
                                    item.bytes_transferred as f32 / total as f32
                                };
                                show_transfer_progress(
                                    ui,
                                    progress,
                                    &item.state,
                                    Some(format!(
                                        "{} / {}",
                                        format_size(Some(item.bytes_transferred)),
                                        format_size(Some(total))
                                    )),
                                );
                            }
                            if let Some(details) = &item.details {
                                ui.label(
                                    RichText::new(path_labels.text(details))
                                        .font(font_for_text_role(SftpTextRole::TransferMeta))
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                            ui.horizontal(|ui| {
                                if matches!(item.state, SftpTransferState::AwaitingCollision(_))
                                    && item.pending_collision.is_some()
                                    && action_button(ui, ActionButtonRole::Secondary, "Resolve…")
                                        .clicked()
                                {
                                    self.collision_dialog = Some(SftpCollisionDialogState {
                                        collision: item
                                            .pending_collision
                                            .clone()
                                            .expect("checked pending collision"),
                                    });
                                }
                                if matches!(
                                    item.state,
                                    SftpTransferState::Queued
                                        | SftpTransferState::Planning
                                        | SftpTransferState::Running
                                        | SftpTransferState::AwaitingCollision(_)
                                ) && action_button(ui, ActionButtonRole::Secondary, "Cancel")
                                    .clicked()
                                {
                                    commands.push(WorkerCommand::CancelTransfer(item.transfer_id));
                                }
                                if matches!(item.state, SftpTransferState::Failed { .. }) {
                                    let refusal = upload_retry_refusal.filter(|_| {
                                        item.request.direction() == SftpTransferDirection::Upload
                                    });
                                    let retry = action_button_enabled(
                                        ui,
                                        refusal.is_none(),
                                        ActionButtonRole::Secondary,
                                        "Retry",
                                    );
                                    if let Some(reason) = refusal {
                                        retry.clone().on_disabled_hover_text(reason);
                                    }
                                    if retry.clicked() {
                                        commands.push(WorkerCommand::Enqueue(vec![item
                                            .request
                                            .clone()]));
                                    }
                                }
                            });
                        });
                    });
            });
        for command in commands {
            let _ = self.submit_worker_command(command);
        }
        let height = ui.cursor().top() - top;
        ui.data_mut(|data| data.insert_temp(drawer_height_id, height));
    }

    fn show_collision_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.collision_dialog.as_mut() else {
            return;
        };
        if !self
            .transfer_drawer
            .has_active_transfer(dialog.collision.transfer_id)
        {
            self.collision_dialog = None;
            return;
        }
        let collision = dialog.collision.clone();
        let (decision, close) = show_collision_modal(
            ctx,
            &self.label,
            &collision.source,
            &collision.destination,
            &collision.allowed_decisions,
            collision.can_apply_to_all,
        );
        if let Some((decision, scope)) = decision {
            let resolution = SftpCollisionResolution {
                collision_id: collision.id,
                decision,
                scope,
            };
            if self
                .submit_worker_command(WorkerCommand::ResolveCollision(resolution))
                .is_ok()
            {
                self.collision_dialog = None;
            }
        } else if close {
            self.collision_dialog = None;
        }
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        if self.collision_dialog.is_some() || self.file_operation_open() {
            return;
        }
        let command = ctx.input(|input| input.modifiers.command);
        let alt = ctx.input(|input| input.modifiers.alt);
        let shift = ctx.input(|input| input.modifiers.shift);
        let editing_path = self.focused_pane_ref().editing_path;
        let filter_focused =
            ctx.memory(|memory| memory.has_focus(filter_field_id(self.focused_pane)));
        if ctx.input(|input| input.key_pressed(Key::Tab)) {
            self.focused_pane = self.focused_pane.opposite();
        }
        if command && ctx.input(|input| input.key_pressed(Key::Enter)) {
            self.queue_transfer(self.focused_pane);
        }
        if command && ctx.input(|input| input.key_pressed(Key::F)) {
            let pane = self.focused_pane_mut();
            pane.editing_path = false;
            pane.filter_focus_requested = true;
        }
        if command && ctx.input(|input| input.key_pressed(Key::L)) {
            #[cfg(feature = "experimental-dev-tunnels")]
            let relative = if self.focused_pane == PaneFocus::Remote && self.files_locations_scope {
                let Some(source) = &self.files_source else {
                    return;
                };
                let path = remote_virtual_path(&self.remote_pane.current_path).unwrap_or("/");
                if source.location(path).is_none() {
                    return;
                }
                Some(source.visible_path(path))
            } else {
                None
            };
            #[cfg(not(feature = "experimental-dev-tunnels"))]
            let relative: Option<String> = None;
            let pane = self.focused_pane_mut();
            if let Some(relative) = relative {
                pane.path_text = relative;
            }
            pane.editing_path = true;
            pane.path_focus_requested = true;
        }
        if command && ctx.input(|input| input.key_pressed(Key::R)) {
            self.refresh_pane(self.focused_pane);
        }
        if alt && ctx.input(|input| input.key_pressed(Key::ArrowUp)) {
            self.navigate_up(self.focused_pane);
        }
        if alt && ctx.input(|input| input.key_pressed(Key::Home)) {
            self.navigate_home(self.focused_pane);
        }
        if alt && ctx.input(|input| input.key_pressed(Key::ArrowLeft)) {
            self.navigate_back(self.focused_pane);
        }
        if !editing_path && !filter_focused {
            if ctx.input(|input| input.key_pressed(Key::ArrowDown)) {
                let _ = self.focused_pane_mut().move_cursor(1, shift);
            }
            if ctx.input(|input| input.key_pressed(Key::ArrowUp)) {
                let _ = self.focused_pane_mut().move_cursor(-1, shift);
            }
            if ctx.input(|input| input.key_pressed(Key::Space)) {
                let _ = self.focused_pane_mut().toggle_cursor_selection();
            }
            if !command && ctx.input(|input| input.key_pressed(Key::Enter)) {
                if let Some(item) = self.focused_pane_mut().activate_cursor() {
                    self.open_item(self.focused_pane, &item);
                }
            }
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            if self.focused_pane_mut().editing_path {
                let pane = self.focused_pane_mut();
                pane.editing_path = false;
                pane.path_text = pane.current_path.display();
            } else if !self.focused_pane_ref().filter.is_empty() {
                self.focused_pane_mut().clear_filter();
            } else {
                self.focused_pane_mut().clear_selection();
            }
        }
    }

    fn focused_pane_mut(&mut self) -> &mut SftpPaneState {
        match self.focused_pane {
            PaneFocus::Local => &mut self.local_pane,
            PaneFocus::Remote => &mut self.remote_pane,
        }
    }

    fn focused_pane_ref(&self) -> &SftpPaneState {
        match self.focused_pane {
            PaneFocus::Local => &self.local_pane,
            PaneFocus::Remote => &self.remote_pane,
        }
    }

    fn navigate_back(&mut self, focus: PaneFocus) {
        let pane = pane_ref(self, focus);
        let target = pane
            .history
            .len()
            .checked_sub(2)
            .and_then(|index| pane.history.get(index))
            .cloned();
        if let Some(target) = target {
            if load_path(self, focus, target, false) {
                let _ = pane_mut(self, focus).pop_history();
            }
        }
    }

    fn navigate_to_path(&mut self, focus: PaneFocus, path: SftpPath) {
        let pane = pane_ref(self, focus);
        let restore = pane
            .history
            .iter()
            .rposition(|entry| entry == &path)
            .is_some_and(|index| index + 1 < pane.history.len());
        if load_path(self, focus, path.clone(), !restore) && restore {
            let _ = pane_mut(self, focus).restore_history_path(&path);
        }
    }

    fn navigate_up(&mut self, focus: PaneFocus) {
        #[cfg(feature = "experimental-dev-tunnels")]
        if focus == PaneFocus::Remote {
            if let Some(source) = &self.files_source {
                if source.locations.is_some() {
                    let path = remote_virtual_path(&self.remote_pane.current_path).unwrap_or("/");
                    let Some(root) = source.location(path) else {
                        return;
                    };
                    if path == root.virtual_root() {
                        return;
                    }
                }
            }
        }
        let path = pane_ref(self, focus).current_path.parent_directory();
        self.navigate_to_path(focus, path);
    }

    fn navigate_home(&mut self, focus: PaneFocus) {
        match focus {
            PaneFocus::Local => {
                load_path(self, focus, SftpPath::local(local_home_directory()), true);
            }
            PaneFocus::Remote => {
                load_path(self, focus, SftpPath::remote("/"), true);
            }
        }
    }

    fn navigate_to_text(&mut self, focus: PaneFocus) {
        let text = pane_ref(self, focus).path_text.trim().to_owned();
        #[cfg(feature = "experimental-dev-tunnels")]
        let text = if focus == PaneFocus::Remote {
            if let Some(source) = &self.files_source {
                let Some(path) = source.path_from_text(
                    remote_virtual_path(&self.remote_pane.current_path).unwrap_or("/"),
                    &text,
                ) else {
                    return;
                };
                path
            } else {
                text
            }
        } else {
            text
        };
        if text.is_empty() {
            return;
        }
        let path = match focus {
            PaneFocus::Local => SftpPath::local(PathBuf::from(text)),
            PaneFocus::Remote => SftpPath::remote(text),
        };
        load_path(self, focus, path, true);
    }

    fn refresh_pane(&mut self, focus: PaneFocus) {
        let target = pane_ref(self, focus).current_path.clone();
        load_path(self, focus, target, false);
    }

    fn open_item(&mut self, focus: PaneFocus, item: &SftpDirectoryItem) {
        if focus == PaneFocus::Remote && self.files_unavailable_path(&item.path) {
            return;
        }
        if item.file_type == SftpEntryType::Directory {
            load_path(self, focus, item.path.clone(), true);
            return;
        }
        if !is_markdown_file(item) {
            return;
        }
        match &item.path {
            SftpPath::Local(path) => {
                self.pending_application_command =
                    Some(crate::tabs::AppCommand::OpenLocalMarkdownFile {
                        path: path.clone(),
                        replacing: None,
                    });
            }
            SftpPath::Remote(path) => {
                self.request_remote_markdown_snapshot(path.clone());
            }
        }
    }

    /// Kicks off fetching a remote Markdown file's full bytes so it can be
    /// opened in the Markdown viewer (issue #133). The result comes back
    /// asynchronously as `WorkerEvent::MarkdownSnapshotLoaded`/`Failed`,
    /// consumed by `apply_event` and then surfaced as an `AppCommand` from
    /// `show`'s tail.
    fn request_remote_markdown_snapshot(&mut self, path: String) {
        let request_id = self.next_markdown_request_id;
        if self
            .submit_worker_command(WorkerCommand::ReadMarkdownSnapshot {
                request_id,
                path: path.clone(),
                max_bytes: MarkdownBounds::default().max_source_bytes(),
            })
            .is_ok()
        {
            self.next_markdown_request_id += 1;
            self.operation_error = None;
            self.pending_markdown_request = Some(PendingMarkdownRequest { request_id, path });
        }
    }

    /// Builds the `RemoteMarkdownSource` identity pinning a freshly fetched
    /// snapshot to this tab's verified connection. Returns `None` if the
    /// host-key fingerprint hasn't been cached yet (shouldn't happen in
    /// practice -- a Markdown double-click can only reach a connected
    /// remote pane -- but this keeps the identity's validated invariants
    /// honest rather than fabricating a fingerprint).
    fn remote_markdown_identity(&self, remote_path: &str) -> Option<RemoteMarkdownSource> {
        #[cfg(feature = "experimental-dev-tunnels")]
        if let Some(source) = &self.files_source {
            return source.markdown(self.profile_identifier.as_deref(), remote_path);
        }
        let fingerprint = self.verified_host_key_fingerprint.as_deref()?;
        build_remote_markdown_source(self.launch_target.sftp()?, fingerprint, remote_path)
    }

    fn files_upload_refusal(&self) -> Option<&'static str> {
        if !matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_)) {
            return None;
        }
        if !matches!(self.connection_state, SftpConnectionState::Ready)
            || !self.file_operations.current_connection()
        {
            return Some("The remote Files connection is unavailable.");
        }
        #[cfg(feature = "experimental-dev-tunnels")]
        if self.host_files_retired
            || self
                .host_files_cancel
                .as_ref()
                .is_some_and(|stop| stop.is_cancelled())
        {
            return Some("The remote Files connection is unavailable.");
        }
        let pane = &self.remote_pane;
        if pane.loading
            || pane.stale
            || pane
                .snapshot
                .as_ref()
                .is_none_or(|snapshot| snapshot.path != pane.current_path)
            || pane.directory_metadata.as_ref().is_none_or(|metadata| {
                metadata.path != pane.current_path || metadata.file_type != SftpEntryType::Directory
            })
        {
            return Some("Wait for the remote Files folder to finish loading before uploading.");
        }
        None
    }

    fn pane_transfer_action(&self, source: PaneFocus) -> TransferActionState {
        if source == PaneFocus::Remote
            && matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_))
            && self.remote_pane.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.entries.iter().any(|item| {
                    item.file_type == SftpEntryType::Other
                        && self
                            .remote_pane
                            .selected_paths
                            .contains(&path_key(&item.path))
                })
            })
        {
            return TransferActionState {
                enabled: false,
                reason: Some("The selected remote entry is unavailable.".into()),
            };
        }
        if source == PaneFocus::Local {
            if let Some(reason) = self.files_upload_refusal() {
                return TransferActionState {
                    enabled: false,
                    reason: Some(reason.into()),
                };
            }
        }
        transfer_action(
            source,
            pane_ref(self, source),
            pane_ref(self, source.opposite()),
            &self.connection_state,
        )
    }

    // Only the authenticated Files adapter maps a server Unsupported entry to
    // Other. Generic SFTP Other may merely lack type attributes and keeps its
    // existing behavior. This is presentation/admission, never server authority.
    fn files_unavailable_path(&self, path: &SftpPath) -> bool {
        matches!(self.launch_target, FileManagerLaunchTarget::HostFiles(_))
            && self.remote_pane.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .entries
                    .iter()
                    .any(|entry| &entry.path == path && entry.file_type == SftpEntryType::Other)
            })
    }

    fn queue_transfer(&mut self, source_focus: PaneFocus) {
        if !self.pane_transfer_action(source_focus).enabled {
            return;
        }
        let destination_path = pane_ref(self, source_focus.opposite()).current_path.clone();
        let requests = pane_mut(self, source_focus)
            .selected_items()
            .into_iter()
            .filter_map(|item| SftpTransferRequest::new(item.path, destination_path.clone()).ok())
            .collect::<Vec<_>>();
        if !requests.is_empty() {
            let _ = self.submit_worker_command(WorkerCommand::Enqueue(requests));
        }
    }

    /// Enqueue an OS-native file drop (issue #137's Finder/Explorer →
    /// remote pane drag-in) as uploads into the remote pane's current
    /// directory. Unlike `queue_transfer`, the source items never touch a
    /// pane's own selection state -- they come from outside the app
    /// entirely -- so this only reuses `transfer_action`'s enable/reject
    /// rules (connection readiness, destination writability) rather than
    /// its selection check.
    pub(crate) fn enqueue_external_drop_upload(
        &mut self,
        paths: Vec<PathBuf>,
    ) -> Result<usize, String> {
        if let Some(reason) = self.files_upload_refusal() {
            return Err(reason.into());
        }
        if !matches!(self.connection_state, SftpConnectionState::Ready) {
            return Err(format!(
                "The remote {} connection is unavailable.",
                self.kind_label()
            ));
        }
        if !self.remote_pane.is_writable() {
            return Err("The remote destination is read-only.".to_owned());
        }
        let destination_path = self.remote_pane.current_path.clone();
        let requests = paths
            .into_iter()
            .filter_map(|path| {
                SftpTransferRequest::new(SftpPath::local(path), destination_path.clone()).ok()
            })
            .collect::<Vec<_>>();
        let count = requests.len();
        if !requests.is_empty() {
            self.submit_worker_command(WorkerCommand::Enqueue(requests))?;
        }
        Ok(count)
    }

    fn apply_event(&mut self, event: WorkerEvent) {
        #[cfg(feature = "experimental-dev-tunnels")]
        self.retire_files_if_cancelled();
        #[cfg(feature = "experimental-dev-tunnels")]
        if self.host_files_retired
            && matches!(
                &event,
                WorkerEvent::FilesConnected { .. }
                    | WorkerEvent::FilesDirectoryLoaded { .. }
                    | WorkerEvent::FilesDirectoryFailed { .. }
                    | WorkerEvent::FilesDirectoryMissing { .. }
                    | WorkerEvent::ReviewedDeletePrepared { .. }
                    | WorkerEvent::Connected { .. }
                    | WorkerEvent::RemoteDirectoryLoaded { .. }
                    | WorkerEvent::MarkdownSnapshotLoaded { .. }
                    | WorkerEvent::HostKeyVerificationRequired { .. }
            )
        {
            return;
        }
        match event {
            WorkerEvent::UploadLocationInspected { request, result } => {
                self.apply_upload_inspection(request, result)
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::FilesAuthenticated { pin, namespaced } => {
                self.files_recovery_pin = Some(pin);
                self.files_locations_scope = namespaced;
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::FilesConnected {
                connection_scope,
                snapshot,
                metadata,
                source,
                skipped,
            } => {
                self.files_locations_scope = source.locations.is_some();
                self.close_namespaced_remote_path_editor();
                self.files_source = Some(source);
                self.apply_event(WorkerEvent::Connected {
                    connection_scope,
                    remote_directory: snapshot,
                    remote_metadata: Some(metadata),
                    verified_host_key_fingerprint: String::new(),
                });
                if skipped > 0 {
                    self.operation_error = Some(("Some entries are unavailable".into(), format!("{skipped} unsupported or inaccessible entries were omitted by the host.")));
                }
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::FilesDirectoryLoaded {
                request_id,
                connection_scope,
                snapshot,
                metadata,
                skipped,
            } => {
                if request_id != self.remote_pane.pending_request_id {
                    return;
                }
                self.close_namespaced_remote_path_editor();
                self.apply_event(WorkerEvent::RemoteDirectoryLoaded {
                    connection_scope,
                    snapshot,
                    metadata: Some(metadata),
                    verified_host_key_fingerprint: String::new(),
                });
                if skipped > 0 {
                    self.operation_error = Some(("Some entries are unavailable".into(), format!("{skipped} unsupported or inaccessible entries were omitted by the host.")));
                }
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::FilesDirectoryMissing {
                request_id,
                connection_scope,
                details,
            } => {
                if request_id != self.remote_pane.pending_request_id
                    || !self.file_operations.connection.matches(&connection_scope)
                    || !matches!(self.connection_state, SftpConnectionState::Ready)
                {
                    return;
                }
                self.close_namespaced_remote_path_editor();
                self.remote_pane
                    .set_error("Could not load this Files folder.".into(), details);
                // Keep navigation/recovery available, but no mutation may use
                // the old snapshot until a fresh successful listing arrives.
                self.remote_pane.stale = true;
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::FilesDirectoryFailed {
                request_id,
                details,
            } => {
                if request_id == self.remote_pane.pending_request_id {
                    self.close_namespaced_remote_path_editor();
                    self.apply_event(WorkerEvent::RemoteDirectoryFailed {
                        summary: "Could not load this Files folder.".into(),
                        details,
                    });
                }
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::ReviewedDeletePrepared {
                request,
                id,
                result,
            } => self.rooted_delete_prepared(request, id, result),
            #[cfg(feature = "experimental-dev-tunnels")]
            WorkerEvent::ReviewedDeleteFinished { request, outcome } => {
                self.rooted_delete_finished(request, outcome)
            }
            WorkerEvent::FileOperationFinished { request, result } => {
                self.file_operation_finished(request, result)
            }
            WorkerEvent::HostKeyVerificationRequired { prompt, resolver } => {
                self.connection_state = SftpConnectionState::AwaitingHostKey;
                self.pending_host_key = Some(PendingHostKeyDecision { prompt, resolver });
                self.remote_pane.loading = false;
            }
            WorkerEvent::Connected {
                connection_scope,
                remote_directory,
                remote_metadata,
                verified_host_key_fingerprint,
            } => {
                self.file_operations.displayed = connection_scope;
                self.connection_state = SftpConnectionState::Ready;
                self.has_connected_once = true;
                self.pending_host_key = None;
                self.verified_host_key_fingerprint = Some(verified_host_key_fingerprint);
                self.remote_pane
                    .set_snapshot(remote_directory, remote_metadata);
                self.remote_pane
                    .push_history(self.remote_pane.current_path.clone());
            }
            WorkerEvent::LocalDirectoryLoaded {
                focus,
                request_id,
                snapshot,
                metadata,
            } => {
                let pane = pane_mut(self, focus);
                if pane.pending_request_id == request_id {
                    pane.set_snapshot(snapshot, metadata);
                }
            }
            WorkerEvent::LocalDirectoryFailed {
                focus,
                request_id,
                summary,
                details,
            } => {
                let pane = pane_mut(self, focus);
                if pane.pending_request_id == request_id {
                    pane.set_error(summary, details);
                }
            }
            WorkerEvent::RemoteDirectoryLoaded {
                connection_scope,
                snapshot,
                metadata,
                verified_host_key_fingerprint,
            } => {
                self.file_operations.displayed = connection_scope;
                self.connection_state = SftpConnectionState::Ready;
                self.pending_host_key = None;
                self.verified_host_key_fingerprint = Some(verified_host_key_fingerprint);
                self.remote_pane.set_snapshot(snapshot, metadata);
            }
            WorkerEvent::RemoteDirectoryFailed { summary, details } => {
                self.pending_host_key = None;
                self.remote_pane.set_error(summary.clone(), details.clone());
                self.connection_state = SftpConnectionState::Disconnected { summary, details };
                self.remote_pane.stale = true;
            }
            WorkerEvent::TransferBatchAdmitted {
                transfer_ids,
                requests,
            } => {
                assert_eq!(
                    transfer_ids.len(),
                    requests.len(),
                    "admission must cover the entire batch"
                );
                self.transfer_drawer
                    .record_admitted(transfer_ids.into_iter().zip(requests));
            }
            WorkerEvent::Transfer(event) => self.apply_transfer_event(event),
            WorkerEvent::ConnectionFailed { summary, details } => {
                #[cfg(feature = "experimental-dev-tunnels")]
                self.close_namespaced_remote_path_editor();
                self.pending_host_key = None;
                self.connection_state = SftpConnectionState::Failed { summary, details };
                self.remote_pane.loading = false;
            }
            WorkerEvent::MarkdownSnapshotLoaded {
                request_id,
                path,
                content,
                verified_host_key_fingerprint,
            } => {
                let Some(pending) = self.pending_markdown_request.as_ref() else {
                    return;
                };
                if pending.request_id != request_id {
                    return;
                }
                self.pending_markdown_request = None;
                self.verified_host_key_fingerprint = Some(verified_host_key_fingerprint);
                match self.remote_markdown_identity(&path) {
                    Some(source) => {
                        self.pending_markdown_open = Some(PendingMarkdownOpen {
                            source,
                            display_path: {
                                #[cfg(feature = "experimental-dev-tunnels")]
                                if let Some(files) = &self.files_source {
                                    if files.locations.is_some() {
                                        let root = files.display_root_for(&path);
                                        let relative = files.visible_path(&path);
                                        format!("{}{}", root.trim_end_matches('/'), relative)
                                    } else {
                                        path
                                    }
                                } else {
                                    path
                                }
                                #[cfg(not(feature = "experimental-dev-tunnels"))]
                                {
                                    path
                                }
                            },
                            content,
                        });
                    }
                    None => {
                        self.operation_error = Some((
                            "Could not open this file in the Markdown viewer.".to_owned(),
                            "The remote connection's verified identity is not available yet."
                                .to_owned(),
                        ));
                    }
                }
            }
            WorkerEvent::MarkdownSnapshotFailed {
                request_id,
                summary,
                details,
            } => {
                let Some(pending) = self.pending_markdown_request.as_ref() else {
                    return;
                };
                if pending.request_id != request_id {
                    return;
                }
                self.pending_markdown_request = None;
                self.operation_error = Some((summary, details));
            }
            WorkerEvent::TransferCommandFailed { action, details } => {
                self.operation_error = Some((format!("Could not {action}."), details));
            }
        }
    }

    fn apply_transfer_event(&mut self, event: SftpTransferEvent) {
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            self.retire_files_if_cancelled();
            if self.host_files_retired
                && (matches!(&event, SftpTransferEvent::Collision(_))
                    || matches!(&event, SftpTransferEvent::DestinationDirectoryRefreshRequested { directory, .. }
                        if directory.location() == SftpLocation::Remote))
            {
                return;
            }
        }

        let finished_id = match &event {
            SftpTransferEvent::ItemCompleted { transfer_id, .. }
            | SftpTransferEvent::ItemFailed { transfer_id, .. }
            | SftpTransferEvent::ItemPublicationUncertain { transfer_id, .. }
            | SftpTransferEvent::ItemCancelled { transfer_id, .. }
            | SftpTransferEvent::ItemSkipped { transfer_id, .. } => Some(*transfer_id),
            _ => None,
        };
        match event {
            SftpTransferEvent::BatchQueued { .. } | SftpTransferEvent::BatchFinished { .. } => {}
            SftpTransferEvent::CleanupIncomplete { error } => {
                self.operation_error = Some((
                    format!("{} cleanup is incomplete", self.kind_label()),
                    error.to_string(),
                ));
            }
            SftpTransferEvent::ItemStarted {
                transfer_id,
                source,
                destination,
                ..
            } => {
                let request = SftpTransferRequest::new(source, destination.clone())
                    .expect("transfer event path pair stays valid");
                let item = self.transfer_drawer.upsert(transfer_id, request);
                item.state = SftpTransferState::Running;
                item.destination = Some(destination);
                item.pending_collision = None;
            }
            SftpTransferEvent::ItemProgress {
                transfer_id,
                bytes_transferred,
                total_bytes,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.bytes_transferred = bytes_transferred;
                    item.total_bytes = total_bytes;
                    item.state = SftpTransferState::Running;
                }
            }
            SftpTransferEvent::Collision(collision) => {
                if let Some(item) = self.transfer_drawer.item_mut(collision.transfer_id) {
                    item.pending_collision = Some(collision.clone());
                    item.state = SftpTransferState::AwaitingCollision(collision.id);
                }
                self.collision_dialog = Some(SftpCollisionDialogState { collision });
            }
            SftpTransferEvent::DestinationDirectoryRefreshRequested { directory, .. } => {
                if directory.location() == SftpLocation::Local
                    && directory == self.local_pane.current_path
                {
                    self.refresh_pane(PaneFocus::Local);
                }
                if directory.location() == SftpLocation::Remote
                    && directory == self.remote_pane.current_path
                {
                    self.refresh_pane(PaneFocus::Remote);
                }
            }
            SftpTransferEvent::ItemCompleted {
                transfer_id,
                destination,
                bytes_transferred,
                total_bytes,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.state = SftpTransferState::Completed;
                    item.destination = Some(destination);
                    item.bytes_transferred = bytes_transferred;
                    item.total_bytes = total_bytes;
                    item.pending_collision = None;
                }
            }
            SftpTransferEvent::ItemFailed {
                transfer_id,
                destination,
                reason,
                kind,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.state = SftpTransferState::Failed {
                        reason: reason.clone(),
                        kind,
                    };
                    item.destination = destination;
                    item.details = Some(reason);
                    item.pending_collision = None;
                }
            }
            SftpTransferEvent::ItemPublicationUncertain {
                transfer_id,
                destination,
                reason,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.state = SftpTransferState::PublicationUncertain {
                        reason: reason.clone(),
                    };
                    item.destination = destination;
                    item.details = Some(reason);
                    item.pending_collision = None;
                }
            }
            SftpTransferEvent::ItemCancelled {
                transfer_id,
                destination,
                bytes_transferred,
                total_bytes,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.state = SftpTransferState::Cancelled;
                    item.destination = destination;
                    item.bytes_transferred = bytes_transferred;
                    item.total_bytes = total_bytes;
                    item.pending_collision = None;
                }
            }
            SftpTransferEvent::ItemSkipped {
                transfer_id,
                destination,
                ..
            } => {
                if let Some(item) = self.transfer_drawer.item_mut(transfer_id) {
                    item.state = SftpTransferState::Skipped;
                    item.destination = destination;
                    item.pending_collision = None;
                }
            }
        }
        if let Some(id) = finished_id {
            self.transfer_drawer.record_finished(id);
        }
    }
}

impl Drop for SftpFileManagerTab {
    fn drop(&mut self) {
        #[cfg(feature = "experimental-dev-tunnels")]
        if let Some(cancel) = &self.host_files_cancel {
            cancel.cancel();
        }
        if let Some(pending) = self.pending_host_key.take() {
            let _ = pending.resolver.cancel(&pending.prompt);
        }
        if let Some(shutdown) = self.shutdown_sender.take() {
            tracing::info!(
                target: "festerm::sftp",
                "GUI SFTP owner closed; cancellation cleanup requested but not yet confirmed"
            );
            let _ = shutdown.send(());
        }
    }
}

#[derive(Debug)]
enum WorkerCommand {
    InspectUploadLocation(upload_inspection::Request),
    FileOperation(file_operations::Request),
    #[cfg(feature = "experimental-dev-tunnels")]
    PrepareReviewedDelete {
        request: file_operations::Request,
        id: uuid::Uuid,
        stop: tokio_util::sync::CancellationToken,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    CommitReviewedDelete {
        request: file_operations::Request,
        batch: u64,
    },
    LoadRemote {
        path: String,
        #[cfg(feature = "experimental-dev-tunnels")]
        request_id: u64,
    },
    /// Fetches a remote file's full bytes for the Markdown viewer
    /// (issue #133), bounded by `max_bytes` so a huge file can't be pulled
    /// into memory whole. `request_id` lets the tab discard a stale
    /// response if the user double-clicked a different file before this
    /// one came back.
    ReadMarkdownSnapshot {
        request_id: u64,
        path: String,
        max_bytes: usize,
    },
    Enqueue(Vec<SftpTransferRequest>),
    CancelTransfer(SftpTransferId),
    CancelAllTransfers,
    ResolveCollision(SftpCollisionResolution),
    Reconnect,
}

#[derive(Debug)]
enum WorkerEvent {
    UploadLocationInspected {
        request: upload_inspection::Request,
        result: Result<SftpDirectorySnapshot, String>,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    FilesAuthenticated {
        pin: crate::app::host_files::FilesRecoveryPin,
        namespaced: bool,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    FilesConnected {
        connection_scope: Arc<()>,
        snapshot: SftpDirectorySnapshot,
        metadata: SftpPathMetadata,
        source: host_files::FilesSource,
        skipped: usize,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    FilesDirectoryLoaded {
        request_id: u64,
        connection_scope: Arc<()>,
        snapshot: SftpDirectorySnapshot,
        metadata: SftpPathMetadata,
        skipped: usize,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    FilesDirectoryMissing {
        request_id: u64,
        connection_scope: Arc<()>,
        details: String,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    FilesDirectoryFailed {
        request_id: u64,
        details: String,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    ReviewedDeletePrepared {
        request: file_operations::Request,
        id: uuid::Uuid,
        result: Result<(u64, Vec<SftpDirectoryItem>), String>,
    },
    #[cfg(feature = "experimental-dev-tunnels")]
    ReviewedDeleteFinished {
        request: file_operations::Request,
        outcome: crate::app::host_files::DeleteOutcome,
    },
    FileOperationFinished {
        request: file_operations::Request,
        result: Result<(), String>,
    },
    HostKeyVerificationRequired {
        prompt: HostKeyPrompt,
        resolver: HostKeyDecisionResolver,
    },
    Connected {
        connection_scope: Arc<()>,
        remote_directory: SftpDirectorySnapshot,
        remote_metadata: Option<SftpPathMetadata>,
        /// The host-key fingerprint accepted for this session, cached so a
        /// later remote Markdown open (issue #133) can pin its
        /// `RemoteMarkdownSource` identity to the exact origin the user
        /// verified, without re-deriving or re-prompting for it.
        verified_host_key_fingerprint: String,
    },
    LocalDirectoryLoaded {
        focus: PaneFocus,
        request_id: u64,
        snapshot: SftpDirectorySnapshot,
        metadata: Option<SftpPathMetadata>,
    },
    LocalDirectoryFailed {
        focus: PaneFocus,
        request_id: u64,
        summary: String,
        details: String,
    },
    RemoteDirectoryLoaded {
        connection_scope: Arc<()>,
        snapshot: SftpDirectorySnapshot,
        metadata: Option<SftpPathMetadata>,
        /// The fingerprint currently accepted for this session. A
        /// reconnect (transparent or explicit) can legitimately update
        /// this if the host key rotated and the user approved the new
        /// key, so every load carries the current value rather than
        /// relying solely on the one-time `Connected` event (see #135).
        verified_host_key_fingerprint: String,
    },
    RemoteDirectoryFailed {
        summary: String,
        details: String,
    },
    ConnectionFailed {
        summary: String,
        details: String,
    },
    MarkdownSnapshotLoaded {
        request_id: u64,
        path: String,
        content: Vec<u8>,
        /// See `RemoteDirectoryLoaded::verified_host_key_fingerprint`;
        /// kept current across reconnects for the same reason (#135).
        verified_host_key_fingerprint: String,
    },
    MarkdownSnapshotFailed {
        request_id: u64,
        summary: String,
        details: String,
    },
    TransferCommandFailed {
        action: &'static str,
        details: String,
    },
    TransferBatchAdmitted {
        transfer_ids: Vec<SftpTransferId>,
        requests: Vec<SftpTransferRequest>,
    },
    Transfer(SftpTransferEvent),
}

fn show_transfer_progress(
    ui: &mut Ui,
    progress: f32,
    state: &SftpTransferState,
    text: Option<String>,
) {
    ui.scope(|ui| {
        ui.visuals_mut().extreme_bg_color = theme::SURFACE_TAB_INACTIVE;
        let bar = egui::ProgressBar::new(progress)
            .desired_width(ui.available_width())
            .corner_radius(0)
            .fill(transfer_state_color(state));
        ui.add(match text {
            Some(text) => bar.text(text),
            None => bar.show_percentage(),
        });
    });
}

fn show_transfer_drawer_heading<Id: Copy + Eq + std::hash::Hash>(
    ui: &mut Ui,
    history: &mut TransferDrawerState<Id>,
    summary: &TransferDrawerSummary,
) -> Option<WorkerCommand> {
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("Transfers")
                .font(FontId::new(12.0, FontFamily::Proportional))
                .strong(),
        );
        ui.label(
            RichText::new(&summary.summary)
                .font(font_for_text_role(SftpTextRole::TransferMeta))
                .color(theme::TEXT_SECONDARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if action_button(
                ui,
                ActionButtonRole::Secondary,
                summary.header_action.label(),
            )
            .clicked()
            {
                match summary.header_action {
                    TransferDrawerHeaderAction::CancelActive => {
                        command = Some(WorkerCommand::CancelAllTransfers);
                    }
                    TransferDrawerHeaderAction::ClearFinished
                    | TransferDrawerHeaderAction::ClearCompleted => {
                        history.clear_finished();
                    }
                }
            }
        });
    });
    command
}

fn show_transfer_history_heading<Id>(
    ui: &mut Ui,
    item: &TransferHistoryItem<Id>,
    source_label: &str,
    destination_label: &str,
) {
    let state = ui.painter().layout_no_wrap(
        transfer_state_label(&item.state).to_owned(),
        font_for_text_role(SftpTextRole::TransferMeta),
        transfer_state_color(&item.state),
    );
    let mut paths = egui::text::LayoutJob::default();
    paths.append(
        source_label,
        0.0,
        egui::TextFormat {
            font_id: font_for_text_role(SftpTextRole::TableBody),
            color: theme::TEXT_PRIMARY,
            ..Default::default()
        },
    );
    paths.append(
        &format!(" → {destination_label}"),
        0.0,
        egui::TextFormat {
            font_id: font_for_text_role(SftpTextRole::TableMetadata),
            color: theme::TEXT_SECONDARY,
            ..Default::default()
        },
    );
    let path_width = ui.available_width() - state.size().x - ui.spacing().item_spacing.x;
    if path_width < 80.0 {
        // Keep the state visible even when a long path needs many wrapped lines.
        ui.label(state);
        ui.add(egui::Label::new(paths).wrap());
    } else {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(path_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(path_width);
                    ui.add(egui::Label::new(paths).wrap());
                },
            );
            ui.label(state);
        });
    }
}

fn show_transfer_history_rows<Id: std::hash::Hash + std::fmt::Debug>(
    ui: &mut Ui,
    items: &[TransferHistoryItem<Id>],
    mut show_row: impl FnMut(&mut Ui, &TransferHistoryItem<Id>),
) {
    for item in items {
        // push_id's child auto-IDs still depend on row position; explicit IDs do not.
        let id = ui.id().with(("sftp-transfer-row", &item.transfer_id));
        ui.scope_builder(egui::UiBuilder::new().id(id), |ui| show_row(ui, item));
    }
}

fn push_coalescing_progress<Event>(
    events: &mut Vec<Event>,
    event: Event,
    key: impl Fn(&Event) -> Option<(u64, u64)>,
) {
    if let Some(next_key) = key(&event) {
        if let Some(previous) = events.last_mut() {
            if key(previous) == Some(next_key) {
                *previous = event;
                return;
            }
        }
    }
    events.push(event);
}

fn transfer_progress_key(event: &SftpTransferEvent) -> Option<(u64, u64)> {
    match event {
        SftpTransferEvent::ItemProgress {
            batch_id,
            transfer_id,
            ..
        } => Some((batch_id.raw(), transfer_id.raw())),
        _ => None,
    }
}

fn buffer_transfer_event(
    events: &mut Vec<Option<SftpTransferEvent>>,
    event: SftpTransferEvent,
    reporter: &SftpCleanupReporter,
    label: &str,
    repaint: &egui::Context,
) {
    let event = match event {
        SftpTransferEvent::CleanupIncomplete { error } => {
            reporter.report(label.to_owned(), error, repaint);
            None
        }
        event => Some(event),
    };
    // Report before a GUI-capacity await; retain a barrier so progress cannot cross the notice.
    push_coalescing_progress(events, event, |event| {
        event.as_ref().and_then(transfer_progress_key)
    });
}

/// Waits for remote `Reconnect`, while servicing Local file operations even
/// when the remote endpoint is unavailable. Other remote commands have no
/// authenticated session before the first successful connect. Returns `true` once a retry is
/// requested, or `false` if the command channel closed (the tab was
/// dropped/closed), so the caller can give up instead of waiting forever.
async fn wait_for_initial_connect_retry(
    command_receiver: &mut tokio::sync::mpsc::Receiver<WorkerCommand>,
    events: &WorkerEventSender,
    repaint: &egui::Context,
) -> bool {
    loop {
        match command_receiver.recv().await {
            Some(WorkerCommand::Reconnect) => return true,
            Some(WorkerCommand::FileOperation(request)) if request.focus == PaneFocus::Local => {
                let result = file_operations::local(&request).await;
                file_operations::report(request, result, events, repaint).await;
            }
            Some(_) => continue,
            None => return false,
        }
    }
}

async fn run_worker(
    target: SftpFileManagerLaunchTarget,
    authentication: SftpFileManagerAuthentication,
    known_host_fingerprint: Option<String>,
    command_receiver: tokio::sync::mpsc::Receiver<WorkerCommand>,
    event_sender: WorkerEventSender,
    repaint: egui::Context,
    owner: SftpWorkerOwner,
) {
    let SftpWorkerOwner {
        connection_scope,
        mut shutdown,
        reporter,
    } = owner;
    let label = target.label.clone();
    let closed = Arc::new(AtomicBool::new(false));
    let mut transfers = None;
    let work = run_worker_operations(
        target,
        authentication,
        known_host_fingerprint,
        command_receiver,
        SftpWorkerNotifications {
            connection_scope,
            events: event_sender,
            repaint: repaint.clone(),
            reporter: reporter.clone(),
        },
        &mut transfers,
        closed.clone(),
    );
    let _ = wait_for_sftp_tab_owner(work, &mut shutdown).await;
    closed.store(true, AtomicOrdering::Release);
    if let Some(transfers) = transfers {
        match transfers.shutdown().await {
            Ok(()) => tracing::info!(
                target: "festerm::sftp",
                "GUI SFTP owner work stopped and cancellation cleanup completed"
            ),
            Err(error) => reporter.report(label, error, &repaint),
        }
    }
}

async fn run_worker_operations(
    target: SftpFileManagerLaunchTarget,
    authentication: SftpFileManagerAuthentication,
    known_host_fingerprint: Option<String>,
    mut command_receiver: tokio::sync::mpsc::Receiver<WorkerCommand>,
    notifications: SftpWorkerNotifications,
    transfers: &mut Option<SftpTransferManager>,
    closed: Arc<AtomicBool>,
) {
    let SftpWorkerNotifications {
        connection_scope,
        events: event_sender,
        repaint,
        reporter,
    } = notifications;
    let mut session_known_host_fingerprint = known_host_fingerprint;
    // Retry the initial connect (both the browsing session and the
    // dedicated transfer session) in place, instead of giving up and
    // letting the whole worker task -- and with it the command channel --
    // end the moment the first attempt fails. This is what lets a
    // `WorkerCommand::Reconnect` (sent when the user clicks "Retry" on the
    // connection-failed banner) recover from a failed first attempt (a
    // momentarily unreachable host, a typo the user just fixed via "Edit
    // connection", etc.) without needing to spin up a brand new worker/tab.
    let (mut browsing, transfer_session) = loop {
        let browsing = match connect_remote_session(
            &target,
            &authentication,
            session_known_host_fingerprint.as_deref(),
            &event_sender,
            &repaint,
        )
        .await
        {
            Ok((session, accepted_fingerprint)) => {
                if let Some(fingerprint) = accepted_fingerprint {
                    session_known_host_fingerprint = Some(fingerprint);
                }
                session
            }
            Err(error) => {
                let _ = event_sender
                    .send(WorkerEvent::ConnectionFailed {
                        summary: "Could not connect the SFTP file manager.".to_owned(),
                        details: error,
                    })
                    .await;
                repaint.request_repaint();
                if !wait_for_initial_connect_retry(&mut command_receiver, &event_sender, &repaint)
                    .await
                {
                    return;
                }
                continue;
            }
        };
        let transfer_session = match connect_remote_session(
            &target,
            &authentication,
            session_known_host_fingerprint.as_deref(),
            &event_sender,
            &repaint,
        )
        .await
        {
            Ok((session, accepted_fingerprint)) => {
                if let Some(fingerprint) = accepted_fingerprint {
                    session_known_host_fingerprint = Some(fingerprint);
                }
                session
            }
            Err(error) => {
                let _ = event_sender
                    .send(WorkerEvent::ConnectionFailed {
                        summary: "Could not start the SFTP transfer worker.".to_owned(),
                        details: error,
                    })
                    .await;
                repaint.request_repaint();
                if !wait_for_initial_connect_retry(&mut command_receiver, &event_sender, &repaint)
                    .await
                {
                    return;
                }
                continue;
            }
        };
        break (browsing, transfer_session);
    };
    let mut transfer_session = transfer_session;
    let endpoint = crate::app::sftp_recovery::Endpoint {
        host: target.host.clone(),
        port: target.port,
        username: target.username.clone(),
        label: target.label.clone(),
        profile: target.profile_id.clone(),
        fingerprint: transfer_session
            .verified_gui_fingerprint()
            .unwrap_or_default()
            .to_owned(),
    };
    let recovery_reporter = reporter.clone();
    let recovery_label = target.label.clone();
    let recovery_wake = repaint.clone();
    let recovery_scope = connection_scope.clone();
    let scope_factory: crate::app::sftp_recovery::ScopeFactory = Arc::new(move || {
        let expected = recovery_scope.capture();
        let current = recovery_scope.clone();
        Arc::new(move || Arc::ptr_eq(&current.capture(), &expected))
    });
    transfer_session.set_upload_recovery_sink(crate::app::sftp_recovery::sink(
        endpoint,
        closed,
        Arc::new(move |temporary, destination| {
            recovery_reporter.report_recovery_update(
                &recovery_label,
                temporary,
                destination,
                &recovery_wake,
            );
        }),
        scope_factory,
    ));
    *transfers = Some(SftpTransferManager::new(transfer_session));
    let transfer_manager = transfers.as_mut().expect("transfer manager was installed");
    let mut current_remote = browsing.remote_working_directory().to_owned();
    if let Ok(snapshot) = browsing.remote_directory_snapshot(None).await {
        let metadata = browsing
            .remote_path_metadata(&current_remote)
            .await
            .ok()
            .flatten();
        let _ = event_sender
            .send(WorkerEvent::Connected {
                connection_scope: connection_scope.capture(),
                remote_directory: snapshot,
                remote_metadata: metadata,
                verified_host_key_fingerprint: session_known_host_fingerprint
                    .clone()
                    .unwrap_or_default(),
            })
            .await;
        repaint.request_repaint();
    }

    // Fires periodically so a connection that silently died (dropped
    // network, VPN hiccup, or the whole machine coming back from sleep) is
    // noticed and reconnected in the background, instead of only being
    // discovered the next time the user happens to navigate or run a
    // command. `Delay` (rather than the default `Burst`) means a long gap
    // -- e.g. the laptop sleeping for hours -- produces one immediate tick
    // on wake instead of a burst of queued-up ticks firing back to back.
    let mut liveness_interval = tokio::time::interval(SFTP_LIVENESS_CHECK_INTERVAL);
    liveness_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    liveness_interval.reset();
    let mut transfer_events = Vec::with_capacity(GUI_SFTP_POLL_BUDGET);

    loop {
        tokio::select! {
            maybe_command = command_receiver.recv() => {
                let Some(command) = maybe_command else { break; };
                match command {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    WorkerCommand::PrepareReviewedDelete { .. } | WorkerCommand::CommitReviewedDelete { .. } => {
                        let _ = event_sender.send(WorkerEvent::TransferCommandFailed { action: "delete through Files", details: "Reviewed Files deletion is unavailable on an SFTP connection.".into() }).await;
                    }
                    WorkerCommand::FileOperation(request) => {
                        let result = if request.focus == PaneFocus::Local {
                            file_operations::local(&request).await
                        } else {
                            file_operations::remote(&request, &connection_scope, &mut browsing).await
                        };
                        file_operations::report(request, result, &event_sender, &repaint).await;
                    }
                    WorkerCommand::InspectUploadLocation(request) => {
                        let verified = browsing.verified_gui_fingerprint().map(str::to_owned);
                        let session = &mut browsing;
                        let result = upload_inspection::read_once(&request, &connection_scope, verified.as_deref(), &mut current_remote, |path| async move {
                            session.remote_directory_snapshot(Some(&path)).await.map_err(|error| error.to_string())
                        }).await;
                        let _ = event_sender.send(WorkerEvent::UploadLocationInspected { request, result }).await;
                        repaint.request_repaint();
                    }
                    WorkerCommand::LoadRemote { path, .. } => {
                        match browsing.remote_directory_snapshot(Some(&path)).await {
                            Ok(snapshot) => {
                                current_remote = path;
                                let metadata = browsing.remote_path_metadata(&current_remote).await.ok().flatten();
                                let _ = event_sender.send(WorkerEvent::RemoteDirectoryLoaded {
                                    connection_scope: connection_scope.capture(),
                                    snapshot,
                                    metadata,
                                    verified_host_key_fingerprint: session_known_host_fingerprint
                                        .clone()
                                        .unwrap_or_default(),
                                }).await;
                            }
                            Err(error) => {
                                // The session may have died silently (e.g.
                                // the machine slept, or the network blipped)
                                // since the last successful operation.
                                // Transparently try one reconnect-and-retry
                                // before bothering the user with a failure:
                                // if the underlying connection really is
                                // gone, this recovers it without the user
                                // having to click "Reconnect" themselves; if
                                // the error was something else entirely
                                // (e.g. the path really doesn't exist), the
                                // retry fails the same way and the original
                                // failure is still reported below.
                                match reconnect_browsing_session(
                            &connection_scope,
                                    &target,
                                    &authentication,
                                    &mut session_known_host_fingerprint,
                                    &event_sender,
                                    &repaint,
                                )
                                .await
                                {
                                    Ok(session) => {
                                        browsing = session;
                                        liveness_interval.reset();
                                        match browsing.remote_directory_snapshot(Some(&path)).await {
                                            Ok(snapshot) => {
                                                current_remote = path;
                                                let metadata = browsing.remote_path_metadata(&current_remote).await.ok().flatten();
                                                let _ = event_sender.send(WorkerEvent::RemoteDirectoryLoaded {
                                    connection_scope: connection_scope.capture(),
                                                    snapshot,
                                                    metadata,
                                                    verified_host_key_fingerprint: session_known_host_fingerprint
                                                        .clone()
                                                        .unwrap_or_default(),
                                                }).await;
                                            }
                                            Err(retry_error) => {
                                                let _ = event_sender.send(WorkerEvent::RemoteDirectoryFailed {
                                                    summary: "Could not load the remote folder.".to_owned(),
                                                    details: retry_error.to_string(),
                                                }).await;
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let _ = event_sender.send(WorkerEvent::RemoteDirectoryFailed {
                                            summary: "Could not load the remote folder.".to_owned(),
                                            details: error.to_string(),
                                        }).await;
                                    }
                                }
                            }
                        }
                        repaint.request_repaint();
                    }
                    WorkerCommand::ReadMarkdownSnapshot { request_id, path, max_bytes } => {
                        match browsing.read_markdown_snapshot(&path, max_bytes).await {
                            Ok(content) => {
                                let _ = event_sender.send(WorkerEvent::MarkdownSnapshotLoaded {
                                    request_id,
                                    path,
                                    content,
                                    verified_host_key_fingerprint: session_known_host_fingerprint
                                        .clone()
                                        .unwrap_or_default(),
                                }).await;
                            }
                            Err(error) => {
                                // Same resilience pattern as `LoadRemote`
                                // above: the session may have silently died
                                // since the last operation, so try one
                                // reconnect-and-retry before reporting a
                                // failure to the user.
                                match reconnect_browsing_session(
                            &connection_scope,
                                    &target,
                                    &authentication,
                                    &mut session_known_host_fingerprint,
                                    &event_sender,
                                    &repaint,
                                )
                                .await
                                {
                                    Ok(session) => {
                                        browsing = session;
                                        liveness_interval.reset();
                                        match browsing.read_markdown_snapshot(&path, max_bytes).await {
                                            Ok(content) => {
                                                let _ = event_sender.send(WorkerEvent::MarkdownSnapshotLoaded {
                                                    request_id,
                                                    path,
                                                    content,
                                                    verified_host_key_fingerprint: session_known_host_fingerprint
                                                        .clone()
                                                        .unwrap_or_default(),
                                                }).await;
                                            }
                                            Err(retry_error) => {
                                                let _ = event_sender.send(WorkerEvent::MarkdownSnapshotFailed {
                                                    request_id,
                                                    summary: "Could not open this file in the Markdown viewer.".to_owned(),
                                                    details: retry_error.to_string(),
                                                }).await;
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        let _ = event_sender.send(WorkerEvent::MarkdownSnapshotFailed {
                                            request_id,
                                            summary: "Could not open this file in the Markdown viewer.".to_owned(),
                                            details: error.to_string(),
                                        }).await;
                                    }
                                }
                            }
                        }
                        repaint.request_repaint();
                    }
                    WorkerCommand::Enqueue(requests) => {
                        let metadata = requests.clone();
                        match transfer_manager.enqueue_batch(requests) {
                            Ok(batch) => {
                                // Publish row metadata before forwarding any engine events.
                                let _ = event_sender.send(WorkerEvent::TransferBatchAdmitted {
                                    transfer_ids: batch.transfer_ids,
                                    requests: metadata,
                                }).await;
                            }
                            Err(error) => {
                                drop(metadata);
                                let _ = event_sender.send(WorkerEvent::TransferCommandFailed {
                                    action: "queue the transfer",
                                    details: error.to_string(),
                                }).await;
                            }
                        }
                        repaint.request_repaint();
                    }
                    WorkerCommand::CancelAllTransfers => {
                        if let Err(error) = transfer_manager.cancel_all_transfers() {
                            let _ = event_sender.send(WorkerEvent::TransferCommandFailed {
                                action: "cancel the transfers",
                                details: error.to_string(),
                            }).await;
                            repaint.request_repaint();
                        }
                    }
                    WorkerCommand::CancelTransfer(transfer_id) => {
                        if let Err(error) = transfer_manager.cancel_transfer(transfer_id) {
                            let _ = event_sender.send(WorkerEvent::TransferCommandFailed {
                                action: "cancel the transfer",
                                details: error.to_string(),
                            }).await;
                            repaint.request_repaint();
                        }
                    }
                    WorkerCommand::ResolveCollision(resolution) => {
                        if let Err(error) = transfer_manager.resolve_collision(resolution) {
                            let _ = event_sender.send(WorkerEvent::TransferCommandFailed {
                                action: "resolve the transfer conflict",
                                details: error.to_string(),
                            }).await;
                            repaint.request_repaint();
                        }
                    }
                    WorkerCommand::Reconnect => {
                        match reconnect_browsing_session(
                            &connection_scope,
                            &target,
                            &authentication,
                            &mut session_known_host_fingerprint,
                            &event_sender,
                            &repaint,
                        )
                        .await
                        {
                            Ok(session) => {
                                browsing = session;
                                liveness_interval.reset();
                                match browsing.remote_directory_snapshot(Some(&current_remote)).await {
                                    Ok(snapshot) => {
                                        let metadata = browsing.remote_path_metadata(&current_remote).await.ok().flatten();
                                        let _ = event_sender.send(WorkerEvent::RemoteDirectoryLoaded {
                                    connection_scope: connection_scope.capture(),
                                            snapshot,
                                            metadata,
                                            verified_host_key_fingerprint: session_known_host_fingerprint
                                                .clone()
                                                .unwrap_or_default(),
                                        }).await;
                                    }
                                    Err(error) => {
                                        let _ = event_sender.send(WorkerEvent::RemoteDirectoryFailed {
                                            summary: "Could not reconnect the remote SFTP session.".to_owned(),
                                            details: error.to_string(),
                                        }).await;
                                    }
                                }
                            }
                            Err(error) => {
                                let _ = event_sender.send(WorkerEvent::RemoteDirectoryFailed {
                                    summary: "Could not reconnect the remote SFTP session.".to_owned(),
                                    details: error,
                                }).await;
                            }
                        }
                        repaint.request_repaint();
                    }
                }
            }
            transfer_event = transfer_manager.recv_event() => {
                let Some(transfer_event) = transfer_event else { break; };
                buffer_transfer_event(&mut transfer_events, transfer_event, &reporter, &target.label, &repaint);
                for _ in 1..GUI_SFTP_POLL_BUDGET {
                    let Ok(event) = transfer_manager.try_recv_event() else { break; };
                    buffer_transfer_event(&mut transfer_events, event, &reporter, &target.label, &repaint);
                }
                for event in transfer_events.drain(..) {
                    if let Some(event) = event {
                        if event_sender.send(WorkerEvent::Transfer(event)).await.is_err() {
                            return;
                        }
                    }
                    repaint.request_repaint();
                }
            }
            _ = liveness_interval.tick() => {
                if browsing.remote_path_metadata(&current_remote).await.is_err() {
                    // Reconnect silently in the background: this path is
                    // meant to catch problems (dropped network, sleep/wake)
                    // before the user notices, not to interrupt them with a
                    // failure banner every 20 seconds while offline. If the
                    // reconnect itself fails, just leave `browsing` as-is
                    // and try again on the next tick or the next time the
                    // user issues a command.
                    if let Ok(session) = reconnect_browsing_session(
                        &connection_scope,
                        &target,
                        &authentication,
                        &mut session_known_host_fingerprint,
                        &event_sender,
                        &repaint,
                    )
                    .await
                    {
                        browsing = session;
                        if let Ok(snapshot) = browsing.remote_directory_snapshot(Some(&current_remote)).await {
                            let metadata = browsing.remote_path_metadata(&current_remote).await.ok().flatten();
                            let _ = event_sender.send(WorkerEvent::RemoteDirectoryLoaded {
                                    connection_scope: connection_scope.capture(),
                                snapshot,
                                metadata,
                                verified_host_key_fingerprint: session_known_host_fingerprint
                                    .clone()
                                    .unwrap_or_default(),
                            }).await;
                            repaint.request_repaint();
                        }
                    }
                }
            }
        }
    }
}

enum SftpTabWork<T> {
    Completed(T),
    OwnerClosed,
}

async fn wait_for_sftp_tab_owner<T>(
    work: impl std::future::Future<Output = T>,
    shutdown: &mut tokio::sync::oneshot::Receiver<()>,
) -> SftpTabWork<T> {
    tokio::select! {
        biased;
        _ = shutdown => SftpTabWork::OwnerClosed,
        result = work => SftpTabWork::Completed(result),
    }
}

/// Reconnects the long-lived browsing session used for directory listings
/// and metadata lookups, updating the accepted host-key fingerprint (if the
/// host key changed since the last connect) so subsequent reconnects don't
/// re-prompt unnecessarily.
async fn reconnect_browsing_session(
    connection_scope: &file_operations::ConnectionScope,
    target: &SftpFileManagerLaunchTarget,
    authentication: &SftpFileManagerAuthentication,
    known_host_fingerprint: &mut Option<String>,
    event_sender: &WorkerEventSender,
    repaint: &egui::Context,
) -> Result<festerm_ssh::SftpSession, String> {
    connection_scope.retire();
    let (session, accepted_fingerprint) = connect_remote_session(
        target,
        authentication,
        known_host_fingerprint.as_deref(),
        event_sender,
        repaint,
    )
    .await?;
    if let Some(fingerprint) = accepted_fingerprint {
        *known_host_fingerprint = Some(fingerprint);
    }
    Ok(session)
}

async fn connect_remote_session(
    target: &SftpFileManagerLaunchTarget,
    authentication: &SftpFileManagerAuthentication,
    known_host_fingerprint: Option<&str>,
    event_sender: &WorkerEventSender,
    repaint: &egui::Context,
) -> Result<(festerm_ssh::SftpSession, Option<String>), String> {
    let profile = target.connection_profile()?;
    let authentication = match authentication {
        SftpFileManagerAuthentication::Password(password) => {
            SshAuthentication::password(password.clone())
        }
        SftpFileManagerAuthentication::PrivateKey {
            key_text,
            passphrase,
        } => {
            let key = match passphrase {
                Some(passphrase) if !passphrase.is_empty() => {
                    SshPrivateKey::from_encrypted_openssh(
                        key_text.as_bytes(),
                        festerm_ssh::SshKeyPassphrase::new(passphrase.clone()),
                    )
                }
                _ => SshPrivateKey::from_openssh(key_text.as_bytes()),
            }
            .map_err(|error| error.to_string())?;
            SshAuthentication::public_key(key)
        }
        SftpFileManagerAuthentication::StoredPassword { store, reference } => {
            SshAuthentication::stored_password(Arc::clone(store), reference)
        }
        SftpFileManagerAuthentication::StoredPrivateKey { store, reference } => {
            SshAuthentication::stored_private_key(Arc::clone(store), reference)
        }
    };
    match connect_gui_sftp_session(
        profile,
        authentication,
        None,
        known_host_fingerprint.map(str::to_owned),
    )
    .await
    .map_err(|error| match error {
        GuiSftpSessionConnectError::InteractiveAuthenticationUnsupported => {
            "GUI SFTP currently needs an explicit password, private key, or stored credential."
                .to_owned()
        }
        GuiSftpSessionConnectError::HostKeyRejected => {
            "The SSH host key was rejected or the trust prompt expired.".to_owned()
        }
        GuiSftpSessionConnectError::Cancelled => "The SFTP connection was cancelled.".to_owned(),
        GuiSftpSessionConnectError::TransportUnavailable(detail)
        | GuiSftpSessionConnectError::ConnectionFailed(detail) => {
            format!("The SSH/SFTP connection could not be established: {detail}")
        }
    })? {
        GuiSftpSessionConnectOutcome::Connected(session) => Ok((session, None)),
        GuiSftpSessionConnectOutcome::NeedsHostKeyDecision {
            prompt,
            resolver,
            completion,
        } => {
            let fingerprint = prompt.sha256_fingerprint().to_owned();
            let _ = event_sender
                .send(WorkerEvent::HostKeyVerificationRequired { prompt, resolver })
                .await;
            repaint.request_repaint();
            completion.wait().await.map(|session| (session, Some(fingerprint))).map_err(
                |error| match error {
                    GuiSftpSessionConnectError::InteractiveAuthenticationUnsupported => "GUI SFTP currently needs an explicit password, private key, or stored credential.".to_owned(),
                    GuiSftpSessionConnectError::HostKeyRejected => {
                        "The SSH host key was rejected or the trust prompt expired.".to_owned()
                    }
                    GuiSftpSessionConnectError::Cancelled => "The SFTP connection was cancelled.".to_owned(),
                    GuiSftpSessionConnectError::TransportUnavailable(detail)
                    | GuiSftpSessionConnectError::ConnectionFailed(detail) => {
                        format!("The SSH/SFTP connection could not be established: {detail}")
                    }
                },
            )
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SftpGlyph {
    Back,
    Up,
    Home,
    Refresh,
    Search,
    LocalPane,
    RemotePane,
    Folder,
    File,
    Code,
    Image,
    Archive,
    Executable,
    Symlink,
    TransferToRemote,
    TransferToLocal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CellAlign {
    Left,
    Right,
}

fn pane_state_text(connection_state: &SftpConnectionState) -> (&'static str, Color32) {
    match connection_state {
        SftpConnectionState::Connecting => ("Connecting…", theme::TEXT_SECONDARY),
        SftpConnectionState::AwaitingHostKey => ("Trust required", theme::STATUS_STARTING),
        SftpConnectionState::Ready => ("Connected", theme::STATUS_RUNNING),
        SftpConnectionState::Failed { .. } => ("Connection failed", theme::STATUS_ERROR),
        SftpConnectionState::Disconnected { .. } => ("Disconnected", theme::STATUS_ERROR),
    }
}

fn transfer_state_color(state: &SftpTransferState) -> Color32 {
    match state {
        SftpTransferState::Completed => theme::STATUS_RUNNING,
        SftpTransferState::Failed { .. } | SftpTransferState::PublicationUncertain { .. } => {
            theme::STATUS_ERROR
        }
        SftpTransferState::AwaitingCollision(_) => theme::STATUS_STARTING,
        SftpTransferState::Skipped | SftpTransferState::Cancelled => theme::TEXT_MUTED,
        _ => theme::ACCENT_PRIMARY,
    }
}

pub(crate) fn toolbar_icon_button(ui: &mut Ui, glyph: SftpGlyph, label: &str) -> egui::Response {
    let button = egui::Button::new("")
        .min_size(egui::vec2(SFTP_TOOL_BUTTON_SIZE, SFTP_TOOL_BUTTON_SIZE))
        .fill(Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE)
        .corner_radius(5.0);
    let response = ui.add(button);
    let fill = if response.hovered() || response.has_focus() {
        theme::SURFACE_TAB_ACTIVE
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        response.rect,
        5.0,
        fill,
        egui::Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    paint_sftp_glyph(
        ui.painter(),
        glyph,
        response.rect.shrink(6.0),
        if response.hovered() || response.has_focus() {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        },
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    response.on_hover_text(label)
}

fn transfer_button(
    ui: &mut Ui,
    glyph: SftpGlyph,
    label: &str,
    accessible_label: &str,
    enabled: bool,
) -> egui::Response {
    let ready_fill = theme::SURFACE_TAB_INACTIVE;
    // Build the button as an explicit icon-above-text vertical stack instead
    // of an `egui::Button` with a manually painted icon overlaid on top:
    // `egui::Button` centers its (two-line) label across the *entire*
    // button height, so a fixed-position icon painted near the top ended up
    // drawn directly over the vertically-centered label text.
    let size = egui::vec2(SFTP_TRANSFER_BUTTON_WIDTH, SFTP_TRANSFER_BUTTON_HEIGHT);
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let is_hovered = response.hovered() && enabled;
        let fill = if enabled {
            if is_hovered {
                theme::SURFACE_TAB_ACTIVE.gamma_multiply(1.08)
            } else {
                theme::SURFACE_TAB_ACTIVE
            }
        } else {
            ready_fill
        };
        let stroke_color = if enabled {
            theme::ACCENT_PRIMARY
        } else {
            theme::BORDER_SUBTLE
        };
        let text_color = if enabled {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };
        ui.painter().rect(
            rect,
            7.0,
            fill,
            egui::Stroke::new(1.0, stroke_color),
            egui::StrokeKind::Inside,
        );
        let icon_size = egui::vec2(16.0, 16.0);
        let icon_rect =
            egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 16.0), icon_size);
        paint_sftp_glyph(ui.painter(), glyph, icon_rect, text_color);
        let text_pos = egui::pos2(rect.center().x, icon_rect.bottom() + 4.0);
        ui.painter().text(
            text_pos,
            egui::Align2::CENTER_TOP,
            label,
            font_for_text_role(SftpTextRole::TransferButton),
            text_color,
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, accessible_label));
        response
    })
    .inner
}

/// Draws a full-width hairline rule of exactly [`SFTP_HAIRLINE`] height.
///
/// `ui.separator()` is deliberately avoided inside SFTP panes: it claims
/// `Spacing::item_spacing` plus its own 6px extent, so the pane's fixed height
/// budget could not be computed up front and the file table overflowed into
/// the application status bar.
fn pane_divider(ui: &mut Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, SFTP_HAIRLINE), egui::Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        egui::Stroke::new(SFTP_HAIRLINE, theme::BORDER_SUBTLE),
    );
}

/// Lays out one of a pane's fixed-height chrome rows (header, toolbar, filter)
/// with its contents vertically centred inside the row box.
///
/// `ui.horizontal` inside a frame with `set_min_height` does *not* do this:
/// the horizontal row only ever knows its own natural height, so it centres
/// children against each other and then the frame grows underneath them. That
/// left every chrome row's text flush with its top edge and dumped all of the
/// slack below it -- the "not vertically centered / more padding below than
/// above" defect. Allocating the row's exact rect up front and running the
/// contents in a child `Ui` whose `max_rect` *is* that rect gives
/// `Align::Center` the full row height to centre against.
fn pane_chrome_row<R>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    add_contents(&mut row)
}

fn show_filter_field(
    ui: &mut Ui,
    filter_text: &mut String,
    focus: PaneFocus,
    outer_width: f32,
) -> egui::Response {
    let frame = egui::Frame::new()
        .fill(theme::SURFACE_TERMINAL)
        .stroke(egui::Stroke::new(SFTP_HAIRLINE, theme::BORDER_SUBTLE))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(8, 0));
    let inner = frame.show(ui, |ui| {
        // The field is sized explicitly rather than via
        // `desired_width(INFINITY)`: letting the inner `TextEdit` expand made
        // it swallow the filter row's right-hand inset, so its right edge sat
        // ~5px past the breadcrumb field directly above it.
        let content_width = (outer_width - 16.0 - SFTP_HAIRLINE * 2.0).max(0.0);
        ui.set_min_width(content_width);
        ui.set_max_width(content_width);
        ui.set_min_height(SFTP_FILTER_FIELD_HEIGHT);
        ui.set_max_height(SFTP_FILTER_FIELD_HEIGHT);
        // `ui.horizontal` centres its children against *each other*, not
        // against the field: the row is only as tall as the tallest widget in
        // it, and `set_min_height` then grows the frame underneath the row.
        // That pinned the glyph and the text to the top of the 26px field and
        // dumped the slack below them. `pane_chrome_row` allocates the field's
        // full height up front and centres inside it, which is what the
        // enclosing border is drawn around.
        pane_chrome_row(ui, content_width, SFTP_FILTER_FIELD_HEIGHT, |ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
            paint_sftp_glyph(
                ui.painter(),
                SftpGlyph::Search,
                icon_rect,
                theme::TEXT_MUTED,
            );
            ui.add_space(6.0);
            ui.scope(|ui| {
                ui.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
                ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                // The enclosing `Frame` already draws this field's border;
                // egui's default focus ring on the embedded `TextEdit`
                // otherwise draws a second, slightly different outline
                // around the field whenever it has focus.
                ui.style_mut().visuals.selection.stroke = egui::Stroke::NONE;
                ui.style_mut().spacing.item_spacing.x = 0.0;
                ui.add(
                    TextEdit::singleline(filter_text)
                        .frame(egui::Frame::NONE)
                        .id(filter_field_id(focus))
                        .desired_width(f32::INFINITY)
                        .font(font_for_text_role(SftpTextRole::Filter))
                        .hint_text("Filter this folder"),
                )
            })
            .inner
        })
    });
    inner.inner
}

pub(crate) fn sftp_table_columns(available_width: f32) -> [f32; 4] {
    let width = available_width.max(0.0);
    let mut columns = [width * 0.53, width * 0.15, width * 0.22, width * 0.10];
    // The mockup's percentages assume a wide pane. In a split view on a
    // smaller window they shrink the metadata columns until "4.0 KiB" and
    // "Folder" ellipsise into "4.0 K..." and "Fo...", which is exactly the
    // data those columns exist to show. Hold them at a legible minimum and
    // let Name -- the one column whose entries are expected to be truncated
    // -- absorb the difference instead.
    let minimums = [
        SFTP_NAME_COLUMN_MIN_WIDTH,
        SFTP_SIZE_COLUMN_MIN_WIDTH,
        SFTP_MODIFIED_COLUMN_MIN_WIDTH,
        SFTP_TYPE_COLUMN_MIN_WIDTH,
    ];
    if width >= minimums.iter().sum::<f32>() {
        for index in 1..columns.len() {
            columns[index] = columns[index].max(minimums[index]);
        }
    }
    let allocated = columns[1..].iter().sum::<f32>();
    columns[0] = (width - allocated).max(0.0);
    columns
}

fn footer_summary(pane: &SftpPaneState) -> String {
    match pane.selected_count() {
        0 => "0 selected".to_owned(),
        1 => pane
            .selected_total_size()
            .map(|size| format!("1 selected · {}", format_size(Some(size))))
            .unwrap_or_else(|| "1 selected".to_owned()),
        count => pane
            .selected_total_size()
            .map(|size| format!("{count} selected · {}", format_size(Some(size))))
            .unwrap_or_else(|| format!("{count} selected")),
    }
}

pub(crate) fn show_table_header_cell(
    ui: &mut Ui,
    width: f32,
    align: CellAlign,
    title: &str,
    active: bool,
    descending: bool,
) -> egui::Response {
    let text = RichText::new(title)
        .font(font_for_text_role(SftpTextRole::TableHeader))
        .color(theme::TEXT_MUTED);
    // `egui::Button` always centers its own label text regardless of the
    // parent `Ui`'s layout alignment, so a Button-based header cell ends up
    // centered even though the data-row cells below it (built with
    // `show_table_text_cell`, which manually lays out a `Label` inside a
    // left/right-aligned layout) are left- or right-aligned. Use the same
    // manual layout here, wrapped in a clickable `Frame`, so header text
    // lines up with the column values beneath it.
    ui.allocate_ui_with_layout(
        egui::vec2(width, SFTP_TABLE_HEADER_HEIGHT),
        match align {
            CellAlign::Left => Layout::left_to_right(Align::Center),
            CellAlign::Right => Layout::right_to_left(Align::Center),
        },
        |ui| {
            let response = egui::Frame::new()
                .fill(theme::SURFACE_TERMINAL)
                .stroke(egui::Stroke::NONE)
                .corner_radius(0.0)
                .show(ui, |ui| {
                    ui.set_min_width(width);
                    ui.set_max_width(width);
                    ui.set_min_height(SFTP_TABLE_HEADER_HEIGHT);
                    ui.set_max_height(SFTP_TABLE_HEADER_HEIGHT);
                    // Add the label and the (optional) sort-direction
                    // indicator directly to this frame's content `Ui`
                    // rather than wrapping them in a nested
                    // `ui.horizontal`, which always lays out left-to-right
                    // and would silently break right alignment for the
                    // "Size" column (whose content `Ui` inherits a
                    // right-to-left layout from the `allocate_ui_with_layout`
                    // call above). In a right-to-left layout the *first*
                    // widget added ends up at the rightmost position, so
                    // the add-order is flipped for `CellAlign::Right` to
                    // keep the arrow trailing the text on screen either way.
                    let indicator_size = egui::vec2(8.0, 12.0);
                    let inner_width = (width - SFTP_TABLE_CELL_PADDING * 2.0).max(0.0);
                    ui.add_space(SFTP_TABLE_CELL_PADDING);
                    ui.allocate_ui_with_layout(
                        egui::vec2(inner_width, SFTP_TABLE_HEADER_HEIGHT),
                        match align {
                            CellAlign::Left => Layout::left_to_right(Align::Center),
                            CellAlign::Right => Layout::right_to_left(Align::Center),
                        },
                        |ui| {
                            ui.set_min_width(inner_width);
                            ui.set_max_width(inner_width);
                            match align {
                                CellAlign::Left => {
                                    ui.add(egui::Label::new(text).truncate());
                                    if active {
                                        ui.add_space(SFTP_SORT_INDICATOR_GAP);
                                        let (rect, _) =
                                            ui.allocate_exact_size(indicator_size, Sense::hover());
                                        paint_sort_indicator(
                                            ui.painter(),
                                            rect,
                                            descending,
                                            theme::TEXT_MUTED,
                                        );
                                    }
                                }
                                CellAlign::Right => {
                                    if active {
                                        let (rect, _) =
                                            ui.allocate_exact_size(indicator_size, Sense::hover());
                                        paint_sort_indicator(
                                            ui.painter(),
                                            rect,
                                            descending,
                                            theme::TEXT_MUTED,
                                        );
                                        ui.add_space(SFTP_SORT_INDICATOR_GAP);
                                    }
                                    ui.add(egui::Label::new(text).truncate());
                                }
                            }
                        },
                    );
                })
                .response;
            response.interact(Sense::click())
        },
    )
    .inner
}

pub(crate) fn show_table_text_cell(ui: &mut Ui, width: f32, align: CellAlign, text: RichText) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, SFTP_TABLE_ROW_HEIGHT),
        match align {
            CellAlign::Left => Layout::left_to_right(Align::Center),
            CellAlign::Right => Layout::right_to_left(Align::Center),
        },
        |ui| {
            // Force the cell to claim its full column width even though the
            // label content is narrower; otherwise egui shrinks the
            // allocated rect to fit the label, and the parent `horizontal`
            // layout packs the next column right up against this one
            // instead of at its intended fixed offset. `set_max_width` plus
            // `Label::truncate()` is the other half of that contract: a
            // *wider* label (e.g. a long file name) must never grow past
            // its column either, or it visually overflows into (and
            // overlaps) the next column instead of eliding with "…".
            ui.set_min_width(width);
            ui.set_max_width(width);
            // Mockup `.fsftp-table td { padding: 0 7px }` -- symmetric on both
            // edges. The inner region is sized explicitly so the trailing
            // inset survives in a right-to-left (Size) column too, where a
            // bare `add_space` would land on the wrong side.
            ui.add_space(SFTP_TABLE_CELL_PADDING);
            let text_width = (width - SFTP_TABLE_CELL_PADDING * 2.0).max(0.0);
            ui.allocate_ui_with_layout(
                egui::vec2(text_width, SFTP_TABLE_ROW_HEIGHT),
                match align {
                    CellAlign::Left => Layout::left_to_right(Align::Center),
                    CellAlign::Right => Layout::right_to_left(Align::Center),
                },
                |ui| {
                    ui.set_min_width(text_width);
                    ui.set_max_width(text_width);
                    ui.add(egui::Label::new(text).truncate());
                },
            );
        },
    );
}

pub(crate) fn item_type_label(item: &SftpDirectoryItem) -> &'static str {
    match item.file_type {
        SftpEntryType::Directory => "Folder",
        SftpEntryType::Symlink => "Symlink",
        SftpEntryType::Other => "Other",
        SftpEntryType::File => {
            let extension = Path::new(item.name.as_str())
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            match extension.as_str() {
                "rs" | "c" | "cc" | "cpp" | "h" | "hpp" | "py" | "sh" | "bash" | "zsh" | "js"
                | "ts" | "tsx" | "jsx" | "json" | "toml" | "yaml" | "yml" | "xml" | "md"
                | "txt" | "log" => "Text/Code",
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" => "Image",
                "zip" | "gz" | "tgz" | "tar" | "bz2" | "xz" | "7z" | "rar" => "Archive",
                "exe" | "bat" | "cmd" | "com" | "app" | "bin" => "Executable",
                _ => "File",
            }
        }
    }
}

/// Whether the picker will open this item. Every file is: fesTerm cannot
/// tell a `Makefile`, a `.service` or a `.hpp` from a `.txt` by its name, and
/// hiding a file because of its extension makes it unopenable rather than
/// merely unrecognised. A file that turns out not to be text is refused when
/// it is read, in words, by `festerm_document`'s bounds check.
pub(crate) fn is_openable_text_file(item: &SftpDirectoryItem) -> bool {
    item.file_type == SftpEntryType::File
}

fn is_markdown_file(item: &SftpDirectoryItem) -> bool {
    if item.file_type != SftpEntryType::File {
        return false;
    }
    let extension = Path::new(item.name.as_str())
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(extension.as_str(), "md" | "markdown")
}

/// Builds the `RemoteMarkdownSource` identity for a fetched remote Markdown
/// snapshot, pinning it to `target`'s host/port/owner and the given
/// already-verified `fingerprint` (issue #133). Split out from
/// `SftpFileManagerTab::remote_markdown_identity` as a free function purely
/// so it's unit-testable without spinning up a tab's worker thread.
fn build_remote_markdown_source(
    target: &SftpFileManagerLaunchTarget,
    fingerprint: &str,
    remote_path: &str,
) -> Option<RemoteMarkdownSource> {
    let owner = match &target.profile_id {
        Some(profile_id) => {
            RemoteSourceOwner::username_and_profile(target.username.clone(), profile_id.clone())
        }
        None => RemoteSourceOwner::username(target.username.clone()),
    }
    .ok()?;
    // `lifecycle_generation` is currently inert: this implementation
    // deliberately does not support reloading a remote-opened Markdown tab
    // (see `MarkdownViewerLoadFailure::RemoteReloadUnsupported`), so there
    // is nothing yet that needs to distinguish one transport episode from
    // another. A future reload feature should replace this with a real
    // counter (see ADR-0030).
    const INERT_LIFECYCLE_GENERATION: u64 = 1;
    RemoteMarkdownSource::new(
        target.host.clone(),
        target.port,
        owner,
        fingerprint.to_owned(),
        remote_path.to_owned(),
        INERT_LIFECYCLE_GENERATION,
    )
    .ok()
}

/// The directory the Home navigation, a freshly opened picker, and a default
/// local shell start from.
///
/// Windows sets `USERPROFILE` rather than `HOME`, so consulting only `HOME`
/// sent every Home navigation there to the filesystem root instead of the
/// user's own folder. Each candidate is checked on its own rather than only
/// the first one that happens to be set: a Windows MSYS2, Git Bash, or Cygwin
/// environment exports a POSIX-style `HOME` (`/home/user`) that no Windows
/// API can resolve, and that must fall through to `USERPROFILE` instead of
/// all the way to whatever directory the process was launched from.
pub(crate) fn local_home_directory() -> PathBuf {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|path| path.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from(std::path::MAIN_SEPARATOR_STR))
}

pub(crate) fn item_glyph(item: &SftpDirectoryItem) -> SftpGlyph {
    match item_type_label(item) {
        "Folder" => SftpGlyph::Folder,
        "Symlink" => SftpGlyph::Symlink,
        "Text/Code" => SftpGlyph::Code,
        "Image" => SftpGlyph::Image,
        "Archive" => SftpGlyph::Archive,
        "Executable" => SftpGlyph::Executable,
        _ => SftpGlyph::File,
    }
}

/// Paints a small filled triangle sort-direction indicator (point up for
/// ascending, down for descending) inside `rect`. Used in table column
/// headers instead of a literal "↑"/"↓" character, since the proportional
/// font used for table headers doesn't include those glyphs and rendered
/// them as a missing-glyph box.
fn paint_sort_indicator(
    painter: &egui::Painter,
    rect: egui::Rect,
    descending: bool,
    color: Color32,
) {
    // The mockup writes the sort direction as a text arrow ("Name ↑"), so this
    // draws a thin stemmed arrow rather than the solid triangle it used to.
    // At 8x12 a filled triangle read as a featureless block -- the "sort order
    // icon is just a box, not an arrow" defect.
    let stroke = egui::Stroke::new(1.0, color);
    let center_x = rect.center().x;
    let top = rect.center().y - 4.0;
    let bottom = rect.center().y + 4.0;
    let (tip, tail, head_y) = if descending {
        (bottom, top, bottom - 3.2)
    } else {
        (top, bottom, top + 3.2)
    };
    painter.line_segment(
        [egui::pos2(center_x, tail), egui::pos2(center_x, tip)],
        stroke,
    );
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(center_x - 2.4, head_y),
            egui::pos2(center_x, tip),
            egui::pos2(center_x + 2.4, head_y),
        ],
        stroke,
    ));
}

pub(crate) fn paint_sftp_glyph(
    painter: &egui::Painter,
    glyph: SftpGlyph,
    rect: egui::Rect,
    color: Color32,
) {
    match glyph {
        SftpGlyph::Back => icon::paint(painter, Icon::Back, rect, color),
        SftpGlyph::Search => icon::paint(painter, Icon::Search, rect, color),
        SftpGlyph::LocalPane => icon::paint(painter, Icon::LocalTerminal, rect, color),
        SftpGlyph::RemotePane => icon::paint(painter, Icon::SshRemote, rect, color),
        SftpGlyph::Refresh => icon::paint(painter, Icon::Refresh, rect, color),
        SftpGlyph::Up => icon::paint(painter, Icon::ParentDirectory, rect, color),
        SftpGlyph::Home => icon::paint(painter, Icon::HomeDirectory, rect, color),
        SftpGlyph::Folder => {
            // Mirrors the mockup's folder glyph path (`M3 7h7l2 2h9v10H3z` in a
            // 24x24 viewBox): a small tab notch above a boxy, mostly-square
            // body. Using straight corners (rather than a heavily rounded
            // rect) keeps the body from collapsing into a pill/capsule shape
            // at this icon's small (15x15) render size.
            let stroke = egui::Stroke::new(1.5, color);
            let scale = rect.width() / 24.0;
            let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * scale, rect.top() + y * scale);
            let points = vec![
                pt(3.0, 7.0),
                pt(10.0, 7.0),
                pt(12.0, 9.0),
                pt(21.0, 9.0),
                pt(21.0, 19.0),
                pt(3.0, 19.0),
            ];
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        SftpGlyph::File
        | SftpGlyph::Code
        | SftpGlyph::Image
        | SftpGlyph::Archive
        | SftpGlyph::Executable => {
            let stroke = egui::Stroke::new(1.5, color);
            let page = egui::Rect::from_min_max(
                egui::pos2(rect.left() + 4.0, rect.top() + 2.5),
                egui::pos2(rect.right() - 4.0, rect.bottom() - 2.5),
            );
            painter.rect_stroke(page, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    egui::pos2(page.right() - 4.0, page.top()),
                    egui::pos2(page.right(), page.top() + 4.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(page.right() - 4.0, page.top()),
                    egui::pos2(page.right() - 4.0, page.top() + 4.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(page.right() - 4.0, page.top() + 4.0),
                    egui::pos2(page.right(), page.top() + 4.0),
                ],
                stroke,
            );
            match glyph {
                SftpGlyph::Code => {
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 3.0, rect.center().y),
                            egui::pos2(page.left() + 6.0, rect.center().y - 3.0),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 3.0, rect.center().y),
                            egui::pos2(page.left() + 6.0, rect.center().y + 3.0),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.right() - 3.0, rect.center().y),
                            egui::pos2(page.right() - 6.0, rect.center().y - 3.0),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.right() - 3.0, rect.center().y),
                            egui::pos2(page.right() - 6.0, rect.center().y + 3.0),
                        ],
                        stroke,
                    );
                }
                SftpGlyph::Image => {
                    painter.circle_stroke(
                        egui::pos2(page.left() + 4.0, page.top() + 4.0),
                        1.2,
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 2.5, page.bottom() - 4.0),
                            egui::pos2(page.left() + 6.0, page.center().y),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 6.0, page.center().y),
                            egui::pos2(page.right() - 2.5, page.bottom() - 4.0),
                        ],
                        stroke,
                    );
                }
                SftpGlyph::Archive => {
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 3.0, page.center().y),
                            egui::pos2(page.right() - 3.0, page.center().y),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 5.0, page.top() + 5.0),
                            egui::pos2(page.right() - 5.0, page.top() + 5.0),
                        ],
                        stroke,
                    );
                }
                SftpGlyph::Executable => {
                    painter.line_segment(
                        [
                            egui::pos2(page.left() + 3.0, page.bottom() - 4.0),
                            egui::pos2(page.right() - 3.0, page.top() + 4.0),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.right() - 5.0, page.top() + 4.0),
                            egui::pos2(page.right() - 3.0, page.top() + 4.0),
                        ],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(page.right() - 3.0, page.top() + 4.0),
                            egui::pos2(page.right() - 3.0, page.top() + 6.0),
                        ],
                        stroke,
                    );
                }
                _ => {}
            }
        }
        SftpGlyph::Symlink => {
            let stroke = egui::Stroke::new(1.5, color);
            painter.circle_stroke(egui::pos2(rect.left() + 7.0, rect.center().y), 3.0, stroke);
            painter.circle_stroke(egui::pos2(rect.right() - 7.0, rect.center().y), 3.0, stroke);
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 10.0, rect.center().y),
                    egui::pos2(rect.right() - 10.0, rect.center().y),
                ],
                stroke,
            );
        }
        SftpGlyph::TransferToRemote | SftpGlyph::TransferToLocal => {
            let stroke = egui::Stroke::new(1.6, color);
            let (from_x, to_x) = match glyph {
                SftpGlyph::TransferToRemote => (rect.left() + 2.0, rect.right() - 2.0),
                SftpGlyph::TransferToLocal => (rect.right() - 2.0, rect.left() + 2.0),
                _ => unreachable!(),
            };
            painter.line_segment(
                [
                    egui::pos2(from_x, rect.center().y),
                    egui::pos2(to_x, rect.center().y),
                ],
                stroke,
            );
            let tip = egui::pos2(to_x, rect.center().y);
            let head_x = if glyph == SftpGlyph::TransferToRemote {
                to_x - 4.0
            } else {
                to_x + 4.0
            };
            painter.line_segment([tip, egui::pos2(head_x, rect.center().y - 4.0)], stroke);
            painter.line_segment([tip, egui::pos2(head_x, rect.center().y + 4.0)], stroke);
        }
    }
}

fn pane_ref(tab: &SftpFileManagerTab, focus: PaneFocus) -> &SftpPaneState {
    match focus {
        PaneFocus::Local => &tab.local_pane,
        PaneFocus::Remote => &tab.remote_pane,
    }
}

fn pane_mut(tab: &mut SftpFileManagerTab, focus: PaneFocus) -> &mut SftpPaneState {
    match focus {
        PaneFocus::Local => &mut tab.local_pane,
        PaneFocus::Remote => &mut tab.remote_pane,
    }
}

fn load_path(
    tab: &mut SftpFileManagerTab,
    focus: PaneFocus,
    path: SftpPath,
    push_history: bool,
) -> bool {
    #[cfg(feature = "experimental-dev-tunnels")]
    if focus == PaneFocus::Remote {
        tab.retire_files_if_cancelled();
        if tab.host_files_retired {
            return false;
        }
    }
    if let (PaneFocus::Remote, SftpPath::Remote(remote)) = (focus, &path) {
        let Some(request_id) = tab.remote_pane.pending_request_id.checked_add(1) else {
            return false;
        };
        if tab
            .submit_worker_command(WorkerCommand::LoadRemote {
                path: remote.clone(),
                #[cfg(feature = "experimental-dev-tunnels")]
                request_id,
            })
            .is_err()
        {
            return false;
        }
        tab.remote_pane.pending_request_id = request_id;
        #[cfg(feature = "experimental-dev-tunnels")]
        tab.close_namespaced_remote_path_editor();
    }
    {
        let pane = pane_mut(tab, focus);
        pane.loading = true;
        pane.error = None;
        pane.details = None;
        pane.path_text = path.display();
        pane.current_path = path.clone();
        if push_history {
            pane.push_history(path.clone());
        }
    }
    match focus {
        PaneFocus::Local => {
            tab.next_local_request_id += 1;
            let request_id = tab.next_local_request_id;
            pane_mut(tab, focus).pending_request_id = request_id;
            let event_sender = tab.event_sender.clone();
            let repaint = tab.repaint.clone();
            tab.local_loader.schedule(LocalDirectoryLoadRequest {
                path,
                complete: Box::new(move |result| {
                    let event = match result {
                        Ok((snapshot, metadata)) => WorkerEvent::LocalDirectoryLoaded {
                            focus,
                            request_id,
                            snapshot,
                            metadata,
                        },
                        Err(error) => WorkerEvent::LocalDirectoryFailed {
                            focus,
                            request_id,
                            summary: "Could not load the local folder.".to_owned(),
                            details: error,
                        },
                    };
                    let _ = event_sender.blocking_send(event);
                    repaint.request_repaint();
                }),
            });
        }
        PaneFocus::Remote => {}
    }
    true
}

fn local_snapshot_and_metadata(
    path: &SftpPath,
) -> Result<(SftpDirectorySnapshot, Option<SftpPathMetadata>), String> {
    let SftpPath::Local(path) = path else {
        return Err("local snapshot requested for non-local path".to_owned());
    };
    let snapshot = read_local_snapshot(path)?;
    Ok((
        snapshot,
        Some(SftpPathMetadata {
            path: SftpPath::local(path.clone()),
            file_type: SftpEntryType::Directory,
            size: None,
            modified_at: None,
            permissions: None,
        }),
    ))
}

fn read_local_snapshot(path: &Path) -> Result<SftpDirectorySnapshot, String> {
    festerm_ssh::read_local_directory_snapshot_sync(path).map_err(|error| error.to_string())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TransferActionState {
    pub(crate) enabled: bool,
    pub(crate) reason: Option<String>,
}

fn files_item_writable(item: &SftpDirectoryItem) -> bool {
    item.permissions.is_none_or(|bits| bits & 0o222 != 0)
}

pub(crate) fn transfer_action(
    source_focus: PaneFocus,
    source: &SftpPaneState,
    destination: &SftpPaneState,
    connection_state: &SftpConnectionState,
) -> TransferActionState {
    if source.selected_paths.is_empty() {
        return TransferActionState {
            enabled: false,
            reason: Some(format!(
                "Select one or more {} items first.",
                source_focus.label().to_lowercase()
            )),
        };
    }
    if source_focus == PaneFocus::Local && !matches!(connection_state, SftpConnectionState::Ready) {
        return TransferActionState {
            enabled: false,
            reason: Some("The remote SFTP connection is unavailable.".to_owned()),
        };
    }
    if !destination.is_writable() {
        return TransferActionState {
            enabled: false,
            reason: Some(format!(
                "The {} destination is read-only.",
                if destination.current_path.location() == SftpLocation::Local {
                    "local"
                } else {
                    "remote"
                }
            )),
        };
    }
    TransferActionState {
        enabled: true,
        reason: None,
    }
}

#[allow(dead_code)]
pub(crate) fn compare_items(
    left: &SftpDirectoryItem,
    right: &SftpDirectoryItem,
    sort: SftpSortState,
) -> Ordering {
    compare_items_with_keys(
        left,
        &left.name.to_ascii_lowercase(),
        right,
        &right.name.to_ascii_lowercase(),
        sort,
    )
}

fn compare_items_with_keys(
    left: &SftpDirectoryItem,
    left_name_key: &str,
    right: &SftpDirectoryItem,
    right_name_key: &str,
    sort: SftpSortState,
) -> Ordering {
    let folders_first = folder_rank(left.file_type).cmp(&folder_rank(right.file_type));
    if folders_first != Ordering::Equal {
        return folders_first;
    }
    let ordering = match sort.column {
        SftpSortColumn::Name => left_name_key.cmp(right_name_key),
        SftpSortColumn::Size => left
            .size
            .cmp(&right.size)
            .then_with(|| left_name_key.cmp(right_name_key)),
        SftpSortColumn::Modified => left
            .modified_at
            .cmp(&right.modified_at)
            .then_with(|| left_name_key.cmp(right_name_key)),
        SftpSortColumn::Type => item_type_label(left)
            .cmp(item_type_label(right))
            .then_with(|| left_name_key.cmp(right_name_key)),
    };
    if sort.descending {
        ordering.reverse()
    } else {
        ordering
    }
}

fn folder_rank(file_type: SftpEntryType) -> u8 {
    if file_type == SftpEntryType::Directory {
        0
    } else {
        1
    }
}

type CollisionChoice = (SftpCollisionDecision, SftpCollisionScope);

fn show_collision_modal(
    ctx: &egui::Context,
    label: &str,
    source: &SftpPathMetadata,
    destination: &SftpPathMetadata,
    allowed_decisions: &[SftpCollisionDecision],
    can_apply_to_all: bool,
) -> (Option<CollisionChoice>, bool) {
    let mut decision = None;
    let mut close = false;
    crate::software_background::show_modal(
        ctx,
        egui::Modal::new(egui::Id::new(("sftp_collision", label)))
            .backdrop_color(egui::Color32::from_black_alpha(128)),
        |ui| {
            ui.set_width(510.0);
            egui::Frame::new()
                .fill(theme::SURFACE_OVERLAY)
                .stroke(egui::Stroke::new(1.0, theme::BORDER_ACTIVE))
                .corner_radius(9.0)
                .inner_margin(egui::Margin::symmetric(17, 15))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        icon::paint(
                            ui.painter(),
                            Icon::Warning,
                            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(18.0, 18.0)),
                            theme::STATUS_STARTING,
                        );
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new("A file with this name already exists")
                                .font(font_for_text_role(SftpTextRole::DialogTitle))
                                .strong(),
                        );
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Choose what to do with {}. Nothing is overwritten until you choose Replace or Replace all.",
                            source.path.file_name().unwrap_or_else(|_| source.path.display())
                        ))
                        .font(font_for_text_role(SftpTextRole::DialogBody))
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(12.0);
                    ui.columns(2, |columns| {
                        for (column, (title, metadata)) in columns.iter_mut().zip([
                            ("Source", source),
                            ("Destination", destination),
                        ]) {
                            egui::Frame::new()
                                .fill(theme::SURFACE_TAB_INACTIVE)
                                .stroke(egui::Stroke::new(1.0, theme::BORDER_SUBTLE))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::same(10))
                                .show(column, |ui| {
                                    ui.label(
                                        RichText::new(format!("{title} · {}", match metadata.path.location() {
                                            SftpLocation::Local => "Local",
                                            SftpLocation::Remote => "Remote",
                                        }))
                                            .font(font_for_text_role(SftpTextRole::Footer))
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(
                                            metadata.path.file_name()
                                                .unwrap_or_else(|_| metadata.path.display()),
                                        )
                                        .font(font_for_text_role(SftpTextRole::DialogBody))
                                        .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(format_size(metadata.size))
                                            .font(font_for_text_role(SftpTextRole::DialogMeta))
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format_modified(metadata.modified_at))
                                            .font(font_for_text_role(SftpTextRole::DialogMeta))
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                });
                        }
                    });
                    if can_apply_to_all {
                        ui.add_space(12.0);
                        ui.label("Remaining conflicts in this batch");
                        ui.horizontal_wrapped(|ui| {
                            for (label, candidate) in [
                                ("Skip all", SftpCollisionDecision::Skip),
                                ("Replace all", SftpCollisionDecision::Replace),
                            ] {
                                let role = if candidate == SftpCollisionDecision::Replace {
                                    ActionButtonRole::DangerOutline
                                } else {
                                    ActionButtonRole::Secondary
                                };
                                if allowed_decisions.contains(&candidate) && action_button(ui, role, label).clicked() {
                                    decision = Some((candidate, SftpCollisionScope::RemainingConflictsInBatch));
                                }
                            }
                        });
                    }
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() {
                            close = true;
                        }
                        for candidate in collision_decision_order().into_iter().rev() {
                            if !allowed_decisions.contains(&candidate) {
                                continue;
                            }
                            let label = match candidate {
                                SftpCollisionDecision::Skip => "Skip",
                                SftpCollisionDecision::Replace => "Replace",
                                SftpCollisionDecision::KeepBoth => "Keep Both",
                                SftpCollisionDecision::MergeFolders => "Merge folders",
                            };
                            let role = if candidate == SftpCollisionDecision::Replace {
                                ActionButtonRole::DangerOutline
                            } else {
                                ActionButtonRole::Secondary
                            };
                            let button = action_button(ui, role, label);
                            if candidate == SftpCollisionDecision::Skip {
                                button.request_focus();
                            }
                            if button.clicked() {
                                decision = Some((candidate, SftpCollisionScope::ThisItem));
                            }
                        }
                    });
                });
        },
    );
    (
        decision,
        close || ctx.input(|input| input.key_pressed(Key::Escape)),
    )
}

fn collision_decision_order() -> [SftpCollisionDecision; 4] {
    [
        SftpCollisionDecision::Replace,
        SftpCollisionDecision::Skip,
        SftpCollisionDecision::KeepBoth,
        SftpCollisionDecision::MergeFolders,
    ]
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn keyboard_shortcut_matches(
    command: SftpShortcut,
    modifiers: egui::Modifiers,
    key: Key,
) -> bool {
    match command {
        SftpShortcut::CopySelection => modifiers.command && key == Key::Enter,
        SftpShortcut::FocusPath => modifiers.command && key == Key::L,
        SftpShortcut::FocusFilter => modifiers.command && key == Key::F,
        SftpShortcut::Refresh => modifiers.command && key == Key::R,
        SftpShortcut::Back => modifiers.alt && key == Key::ArrowLeft,
        SftpShortcut::Up => modifiers.alt && key == Key::ArrowUp,
        SftpShortcut::Home => modifiers.alt && key == Key::Home,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) enum SftpShortcut {
    CopySelection,
    FocusPath,
    FocusFilter,
    Refresh,
    Back,
    Up,
    Home,
}

/// A per-platform "reveal this path in the OS file manager" invocation
/// (issue #137's follow-up comment), split from `reveal_in_file_manager` so
/// the argument construction is unit-testable without actually spawning a
/// GUI process.
struct RevealCommand {
    program: &'static str,
    args: Vec<std::ffi::OsString>,
}

fn build_reveal_command(path: &std::path::Path) -> RevealCommand {
    #[cfg(target_os = "macos")]
    {
        RevealCommand {
            program: "open",
            args: vec!["-R".into(), path.as_os_str().to_owned()],
        }
    }
    #[cfg(target_os = "windows")]
    {
        let mut select_arg = std::ffi::OsString::from("/select,");
        select_arg.push(path.as_os_str());
        RevealCommand {
            program: "explorer.exe",
            args: vec![select_arg],
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // `xdg-open` has no cross-desktop "select this file in its parent
        // folder" equivalent to `open -R`/`explorer.exe /select,`, so this
        // opens the containing folder itself for a file, or the item
        // directly if it's already a directory.
        let target = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| path.to_path_buf())
        };
        RevealCommand {
            program: "xdg-open",
            args: vec![target.into_os_string()],
        }
    }
}

/// The context-menu label naming the platform-specific reveal action, so
/// the same code path reads "Reveal in Finder" on macOS, "Show in File
/// Explorer" on Windows, and "Open Containing Folder" elsewhere.
pub(crate) fn reveal_in_file_manager_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else if cfg!(target_os = "windows") {
        "Show in File Explorer"
    } else {
        "Open Containing Folder"
    }
}

pub(crate) fn reveal_in_file_manager(path: &std::path::Path) -> Result<(), String> {
    let command = build_reveal_command(path);
    std::process::Command::new(command.program)
        .args(&command.args)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(crate) fn format_size(size: Option<u64>) -> String {
    let Some(size) = size else {
        return "—".to_owned();
    };
    match size {
        0..=1023 => format!("{size} B"),
        1024..=1_048_575 => format!("{:.1} KiB", size as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MiB", size as f64 / 1_048_576.0),
        _ => format!("{:.1} GiB", size as f64 / 1_073_741_824.0),
    }
}

/// Formats a modification timestamp the way the mockup's Modified column does:
/// `Today HH:MM` for the current UTC day, `Yesterday` for the previous one,
/// and `Mon D` (with a trailing year when it differs from the current one)
/// otherwise. All comparisons use UTC so the result is deterministic and
/// doesn't require pulling in a timezone-aware date/time dependency.
pub(crate) fn format_modified(timestamp: Option<SystemTime>) -> String {
    let Some(timestamp) = timestamp else {
        return "—".to_owned();
    };
    let Ok(duration) = timestamp.duration_since(SystemTime::UNIX_EPOCH) else {
        return "—".to_owned();
    };
    let Ok(now) = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) else {
        return "—".to_owned();
    };
    format_modified_from_epoch_seconds(duration.as_secs(), now.as_secs())
}

const SECONDS_PER_DAY: i64 = 86_400;
const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn format_modified_from_epoch_seconds(modified_secs: u64, now_secs: u64) -> String {
    let modified_secs = modified_secs as i64;
    let now_secs = now_secs as i64;
    let modified_day = modified_secs.div_euclid(SECONDS_PER_DAY);
    let now_day = now_secs.div_euclid(SECONDS_PER_DAY);
    let time_of_day = modified_secs.rem_euclid(SECONDS_PER_DAY);
    let hour = time_of_day / 3600;
    let minute = (time_of_day % 3600) / 60;

    match now_day - modified_day {
        0 => format!("Today {hour:02}:{minute:02}"),
        1 => "Yesterday".to_owned(),
        _ => {
            let (year, month, day) = civil_from_days(modified_day);
            let (now_year, _, _) = civil_from_days(now_day);
            let month_name = MONTH_NAMES[(month - 1) as usize];
            if year == now_year {
                format!("{month_name} {day}")
            } else {
                format!("{month_name} {day}, {year}")
            }
        }
    }
}

/// Converts a day count since the Unix epoch (1970-01-01) into a proleptic
/// Gregorian civil (year, month, day) triple. This is Howard Hinnant's
/// widely-used `civil_from_days` algorithm
/// (<https://howardhinnant.github.io/date_algorithms.html#civil_from_days>),
/// reproduced here to avoid adding a timezone/date dependency for a single
/// display-formatting need.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

fn transfer_state_label(state: &SftpTransferState) -> &'static str {
    match state {
        SftpTransferState::Queued => "Queued",
        SftpTransferState::Planning => "Planning",
        SftpTransferState::AwaitingCollision(_) => "Waiting on conflict",
        SftpTransferState::Running => "Running",
        SftpTransferState::Completed => "Completed",
        SftpTransferState::Failed { .. } => "Failed",
        SftpTransferState::PublicationUncertain { .. } => "Outcome uncertain",
        SftpTransferState::Cancelled => "Cancelled",
        SftpTransferState::Skipped => "Skipped",
    }
}

pub(crate) fn path_key(path: &SftpPath) -> String {
    match path {
        SftpPath::Local(path) => format!("local:{}", path.display()),
        SftpPath::Remote(path) => format!("remote:{path}"),
    }
}

fn filter_field_id(focus: PaneFocus) -> egui::Id {
    egui::Id::new(("sftp-pane-filter", focus))
}

fn path_field_id(focus: PaneFocus) -> egui::Id {
    egui::Id::new(("sftp-pane-path", focus))
}

pub(crate) struct BreadcrumbSegment {
    pub(crate) label: String,
    pub(crate) path: SftpPath,
    pub(crate) current: bool,
}

fn remote_virtual_path(path: &SftpPath) -> Option<&str> {
    match path {
        SftpPath::Remote(path) => Some(path),
        SftpPath::Local(_) => None,
    }
}

fn display_location_breadcrumb_segments(
    path: &SftpPath,
    label: Option<&str>,
    base: Option<&str>,
    chooser: bool,
) -> Vec<BreadcrumbSegment> {
    if chooser {
        return vec![BreadcrumbSegment {
            label: "Choose an allowed location".into(),
            path: path.clone(),
            current: true,
        }];
    }
    let Some(base) = base else {
        return display_breadcrumb_segments(path, label);
    };
    let Some(relative) = remote_virtual_path(path).and_then(|path| path.strip_prefix(base)) else {
        return vec![];
    };
    let mut segments = breadcrumb_segments(&SftpPath::remote(if relative.is_empty() {
        "/"
    } else {
        relative
    }));
    for segment in &mut segments {
        if let Some(relative) = remote_virtual_path(&segment.path) {
            segment.path = SftpPath::remote(format!(
                "{base}{}",
                if relative == "/" { "" } else { relative }
            ));
        }
    }
    if let Some(first) = segments.first_mut() {
        first.label = label.unwrap_or("Shared folder").into();
    }
    segments
}

/// Changes only the visible root label. Every navigation target remains virtual.
fn display_breadcrumb_segments(path: &SftpPath, root: Option<&str>) -> Vec<BreadcrumbSegment> {
    let mut segments = breadcrumb_segments(path);
    if matches!(path, SftpPath::Remote(_)) {
        if let (Some(root), Some(first)) = (root, segments.first_mut()) {
            first.label = root.to_owned();
        }
    }
    segments
}

pub(crate) fn breadcrumb_segments(path: &SftpPath) -> Vec<BreadcrumbSegment> {
    match path {
        SftpPath::Remote(path) => {
            let trimmed = path.trim_end_matches('/');
            let mut segments = vec![BreadcrumbSegment {
                label: "/".to_owned(),
                path: SftpPath::remote("/"),
                current: trimmed.is_empty() || trimmed == "/",
            }];
            if trimmed.is_empty() || trimmed == "/" {
                return segments;
            }
            let mut current = String::new();
            for segment in trimmed.trim_start_matches('/').split('/') {
                current.push('/');
                current.push_str(segment);
                segments.push(BreadcrumbSegment {
                    label: segment.to_owned(),
                    path: SftpPath::remote(current.clone()),
                    current: current == trimmed,
                });
            }
            segments
        }
        SftpPath::Local(path) => {
            let mut segments = Vec::new();
            let mut current = PathBuf::new();
            let mut last_was_prefix = false;
            for component in path.components() {
                use std::path::Component;
                match component {
                    Component::Prefix(prefix) => {
                        current.push(prefix.as_os_str());
                        segments.push(BreadcrumbSegment {
                            label: prefix.as_os_str().to_string_lossy().into_owned(),
                            path: SftpPath::local(current.clone()),
                            current: false,
                        });
                        last_was_prefix = true;
                    }
                    Component::RootDir => {
                        current.push(Path::new("/"));
                        // On Windows a drive prefix ("C:") is immediately
                        // followed by a RootDir component; the prefix
                        // segment already implies the root, so emitting a
                        // separate "/" segment here would render as a
                        // spurious extra slash in the breadcrumb (e.g.
                        // "C: / / / Users"). Only Unix-style paths, which
                        // have no preceding prefix, need their own "/"
                        // segment.
                        if !last_was_prefix {
                            segments.push(BreadcrumbSegment {
                                label: "/".to_owned(),
                                path: SftpPath::local(current.clone()),
                                current: path.parent().is_none(),
                            });
                        } else if let Some(last) = segments.last_mut() {
                            last.path = SftpPath::local(current.clone());
                            last.current = path.parent().is_none();
                        }
                        last_was_prefix = false;
                    }
                    Component::Normal(part) => {
                        current.push(part);
                        segments.push(BreadcrumbSegment {
                            label: part.to_string_lossy().into_owned(),
                            path: SftpPath::local(current.clone()),
                            current: current == *path,
                        });
                        last_was_prefix = false;
                    }
                    Component::CurDir | Component::ParentDir => {}
                }
            }
            if segments.is_empty() {
                segments.push(BreadcrumbSegment {
                    label: path.display().to_string(),
                    path: SftpPath::local(path.clone()),
                    current: true,
                });
            } else if let Some(last) = segments.last_mut() {
                last.current = true;
            }
            segments
        }
    }
}

/// What the user did in a [`MarkdownFilePicker`] this frame.
pub(crate) enum MarkdownPickerOutcome {
    /// Nothing decided yet; the picker stays open.
    Pending,
    /// A regular file was picked; the caller routes Markdown to Preview and
    /// other bounded text to Edit, then closes the picker.
    Open(PathBuf),
    /// The user dismissed the picker (Cancel or Escape) without picking a
    /// file.
    Cancelled,
}

enum MarkdownPickerEvent {
    Loaded {
        request_id: u64,
        snapshot: SftpDirectorySnapshot,
        metadata: Option<SftpPathMetadata>,
    },
    Failed {
        request_id: u64,
        summary: String,
        details: String,
    },
    PathResolved {
        request_id: u64,
        result: Result<(PathBuf, bool), String>,
    },
}

fn resolve_picker_path(text: &str, directory: &Path, home: &Path) -> Result<PathBuf, String> {
    if text.is_empty() {
        return Err("Enter a file or folder path.".to_owned());
    }
    if text.len() > 32 * 1024 || text.chars().any(char::is_control) {
        return Err("The path is too long or contains control characters.".to_owned());
    }
    // Strip only a complete pair of pasted quotes; whitespace can be part of a filename.
    let text = text
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            text.strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        })
        .unwrap_or(text);
    if text.is_empty() {
        return Err("Enter a file or folder path.".to_owned());
    }
    if text == "~" {
        return Ok(home.to_owned());
    }
    if let Some(relative) = text.strip_prefix("~/").or_else(|| {
        if cfg!(windows) {
            text.strip_prefix("~\\")
        } else {
            None
        }
    }) {
        return Ok(home.join(relative));
    }
    if text.starts_with('~') {
        return Err("Only ~ for your own home directory is supported.".to_owned());
    }
    let path = PathBuf::from(text);
    if path.is_absolute() {
        return Ok(path);
    }
    #[cfg(windows)]
    if path.has_root()
        || matches!(
            path.components().next(),
            Some(std::path::Component::Prefix(_))
        )
    {
        return Err(
            "Use a fully qualified drive or UNC path, or a relative path without a drive."
                .to_owned(),
        );
    }
    Ok(directory.join(path))
}

/// Local-filesystem-only file picker for "Open File…" (#132),
/// reusing the SFTP file manager's local-pane browsing model (breadcrumbs,
/// up/home/refresh navigation, sortable columns, item icons, single
/// selection) instead of the OS-native `rfd::FileDialog` previously used.
/// Deliberately has no remote pane or transfer machinery: this widget only
/// ever browses the local filesystem, so it owns its own directory-listing
/// thread and event channel rather than reaching into a full
/// `SftpFileManagerTab`/`WorkerEvent` pipeline built for a live SSH
/// connection.
pub(crate) struct MarkdownFilePicker {
    pane: SftpPaneState,
    event_sender: Sender<MarkdownPickerEvent>,
    event_receiver: Receiver<MarkdownPickerEvent>,
    repaint: egui::Context,
    local_loader: LocalDirectoryLoader,
    next_request_id: u64,
    entered_path: String,
    resolving_path: bool,
    pending_file: Option<PathBuf>,
}

impl MarkdownFilePicker {
    /// Opens the picker rooted at `start_dir`.
    pub(crate) fn new(start_dir: PathBuf, repaint: egui::Context) -> Self {
        let local_loader =
            LocalDirectoryLoader::new("festerm-gui-markdown-picker-local".to_owned());
        Self::with_local_loader(start_dir, repaint, local_loader)
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(start_dir: PathBuf, repaint: egui::Context) -> Self {
        Self::with_local_loader(start_dir, repaint, LocalDirectoryLoader::paused_for_test())
    }

    #[cfg(test)]
    pub(crate) fn complete_pending_for_test(&mut self) {
        // Test-controlled pickers have no worker; drive this after every load.
        self.local_loader.run_pending_for_test();
        self.poll();
    }

    #[cfg(test)]
    pub(crate) fn set_display_directory_for_gallery(&mut self, display_root: PathBuf) {
        let display = display_root;
        self.pane
            .set_local_display_root_for_gallery(display.clone());
        if self.pane.details.is_some() {
            self.pane.details = Some(format!(
                "The synthetic folder is unavailable: {}",
                display.display()
            ));
        }
    }

    fn with_local_loader(
        start_dir: PathBuf,
        repaint: egui::Context,
        local_loader: LocalDirectoryLoader,
    ) -> Self {
        let (event_sender, event_receiver) = mpsc::channel();
        let mut picker = Self {
            pane: SftpPaneState::new(SftpPath::local(start_dir)),
            event_sender,
            event_receiver,
            repaint,
            local_loader,
            next_request_id: 0,
            entered_path: String::new(),
            resolving_path: false,
            pending_file: None,
        };
        let start = picker.pane.current_path.clone();
        picker.load(start, false);
        picker
    }

    fn load(&mut self, path: SftpPath, push_history: bool) {
        self.entered_path.clear();
        self.resolving_path = false;
        self.pending_file = None;
        self.pane.loading = true;
        self.pane.error = None;
        self.pane.details = None;
        self.pane.path_text = path.display();
        self.pane.current_path = path.clone();
        if push_history {
            self.pane.push_history(path.clone());
        }
        self.next_request_id += 1;
        let request_id = self.next_request_id;
        self.pane.pending_request_id = request_id;
        let event_sender = self.event_sender.clone();
        let repaint = self.repaint.clone();
        self.local_loader.schedule(LocalDirectoryLoadRequest {
            path,
            complete: Box::new(move |result| {
                let event = match result {
                    Ok((snapshot, metadata)) => MarkdownPickerEvent::Loaded {
                        request_id,
                        snapshot,
                        metadata,
                    },
                    Err(error) => MarkdownPickerEvent::Failed {
                        request_id,
                        summary: "Could not load the folder.".to_owned(),
                        details: error,
                    },
                };
                let _ = event_sender.send(event);
                repaint.request_repaint();
            }),
        });
    }

    /// Applies any directory-listing results that arrived since the last
    /// frame. Must be called once per frame before `ui`.
    pub(crate) fn poll(&mut self) {
        while let Ok(event) = self.event_receiver.try_recv() {
            match event {
                MarkdownPickerEvent::Loaded {
                    request_id,
                    snapshot,
                    metadata,
                } => {
                    if request_id == self.pane.pending_request_id {
                        self.pane.set_snapshot(snapshot, metadata);
                    }
                }
                MarkdownPickerEvent::Failed {
                    request_id,
                    summary,
                    details,
                } => {
                    if request_id == self.pane.pending_request_id {
                        self.pane.set_error(summary, details);
                    }
                }
                MarkdownPickerEvent::PathResolved { request_id, result } => {
                    if request_id != self.pane.pending_request_id || !self.resolving_path {
                        continue;
                    }
                    self.resolving_path = false;
                    self.pane.loading = false;
                    match result {
                        Ok((path, true)) => self.navigate_to_breadcrumb(SftpPath::local(path)),
                        Ok((path, false)) => self.pending_file = Some(path),
                        Err(details) => {
                            self.pane
                                .set_error("Could not open the path.".to_owned(), details);
                        }
                    }
                }
            }
        }
    }

    fn submit_path(&mut self) {
        self.cancel_path_request();
        let Some(directory) = self.current_directory() else {
            self.pane.set_error(
                "Could not open the path.".to_owned(),
                "No local folder is selected.".to_owned(),
            );
            return;
        };
        let path =
            match resolve_picker_path(&self.entered_path, &directory, &local_home_directory()) {
                Ok(path) => path,
                Err(error) => {
                    self.pane
                        .set_error("Could not open the path.".to_owned(), error);
                    return;
                }
            };
        self.next_request_id += 1;
        let request_id = self.next_request_id;
        self.pane.pending_request_id = request_id;
        self.pane.loading = true;
        self.pane.error = None;
        self.pane.details = None;
        self.pending_file = None;
        self.resolving_path = true;
        let event_sender = self.event_sender.clone();
        let repaint = self.repaint.clone();
        self.local_loader.schedule_task(LocalDirectoryLoadTask {
            path: SftpPath::local(path.clone()),
            run: Box::new(move |_| {
                let result = fs::metadata(&path)
                    .map_err(|error| error.to_string())
                    .and_then(|metadata| {
                        if metadata.is_dir() {
                            // Resolve dot segments through the filesystem, not lexically:
                            // `symlink/..` may name a different parent than its spelling.
                            fs::canonicalize(path)
                                .map(|path| (path, true))
                                .map_err(|error| error.to_string())
                        } else if metadata.is_file() {
                            Ok((path, false))
                        } else {
                            Err(
                                "Choose a regular file or directory, not a device or special file."
                                    .to_owned(),
                            )
                        }
                    });
                let _ = event_sender.send(MarkdownPickerEvent::PathResolved { request_id, result });
                repaint.request_repaint();
            }),
        });
    }

    fn cancel_path_request(&mut self) {
        self.pending_file = None;
        if self.resolving_path {
            self.next_request_id += 1;
            self.pane.pending_request_id = self.next_request_id;
            self.resolving_path = false;
            self.pane.loading = false;
        }
    }

    fn navigate_back(&mut self) {
        if let Some(target) = self.pane.pop_history() {
            self.load(target, false);
        }
    }

    fn navigate_up(&mut self) {
        let path = self.pane.current_path.parent_directory();
        self.load(path, true);
    }

    fn navigate_home(&mut self) {
        // Matches `SftpFileManagerTab::navigate_home`'s Local branch.
        self.load(SftpPath::local(local_home_directory()), true);
    }

    fn navigate_to_breadcrumb(&mut self, path: SftpPath) {
        let restore_target = self.pane.restore_history_path(&path);
        if let Some(target) = restore_target {
            self.load(target, false);
        } else {
            self.load(path, true);
        }
    }

    /// The directory currently being browsed, so the next picker can resume
    /// where this one left off rather than starting over at the home folder.
    pub(crate) fn current_directory(&self) -> Option<PathBuf> {
        match &self.pane.current_path {
            SftpPath::Local(path) => Some(path.clone()),
            SftpPath::Remote(_) => None,
        }
    }

    fn refresh(&mut self) {
        let path = self.pane.current_path.clone();
        self.load(path, false);
    }

    /// Opens `item`: navigates into it if it's a directory, or reports it as
    /// picked if it's a file the editor can open. Which surface it opens in is
    /// the caller's decision, not the picker's.
    fn open_item(&mut self, item: &SftpDirectoryItem) -> MarkdownPickerOutcome {
        if item.file_type == SftpEntryType::Directory {
            self.navigate_to_breadcrumb(item.path.clone());
            return MarkdownPickerOutcome::Pending;
        }
        if !is_openable_text_file(item) {
            return MarkdownPickerOutcome::Pending;
        }
        match &item.path {
            SftpPath::Local(path) => MarkdownPickerOutcome::Open(path.clone()),
            SftpPath::Remote(_) => MarkdownPickerOutcome::Pending,
        }
    }

    /// Renders the picker's content (toolbar, breadcrumbs, filter, table,
    /// footer) into `ui`, which the caller wraps in an `egui::Modal`/`Frame`
    /// of its own (see `FesTermApp::show_markdown_file_picker`).
    pub(crate) fn ui(&mut self, ui: &mut Ui) -> MarkdownPickerOutcome {
        let mut outcome = MarkdownPickerOutcome::Pending;
        let width = ui.available_width();
        let inherited_clip = ui.clip_rect();
        let compact = ui.available_height() < 200.0;
        let gap = if compact { 0.0 } else { 6.0 };
        // These rows are a list to be clicked, not prose to be selected. Left
        // selectable, every label under the pointer turns the cursor into an
        // I-beam and the sheet reads as a document rather than as a chooser.
        ui.style_mut().interaction.selectable_labels = false;

        egui::Panel::bottom(egui::Id::new("markdown_file_picker_footer"))
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(inherited_clip));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} items", self.pane.visible_entries().len()))
                            .font(font_for_text_role(SftpTextRole::Footer))
                            .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() {
                            self.cancel_path_request();
                            outcome = MarkdownPickerOutcome::Cancelled;
                        }
                        if compact {
                            let sort = action_button(ui, ActionButtonRole::Secondary, "Sort");
                            egui::Popup::menu(&sort).show(|ui| {
                                for (label, column) in [
                                    ("Name", SftpSortColumn::Name),
                                    ("Size", SftpSortColumn::Size),
                                    ("Modified", SftpSortColumn::Modified),
                                    ("Type", SftpSortColumn::Type),
                                ] {
                                    let current = self.pane.sort.column == column;
                                    let direction = if current {
                                        if self.pane.sort.descending {
                                            " ↓"
                                        } else {
                                            " ↑"
                                        }
                                    } else {
                                        ""
                                    };
                                    if ui
                                        .selectable_label(current, format!("{label}{direction}"))
                                        .clicked()
                                    {
                                        self.pane.set_sort(column);
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(inherited_clip));
        ui.horizontal(|ui| {
            if toolbar_icon_button(ui, SftpGlyph::Back, "Back").clicked() {
                self.navigate_back();
            }
            if toolbar_icon_button(ui, SftpGlyph::Up, "Up one level").clicked() {
                self.navigate_up();
            }
            if toolbar_icon_button(ui, SftpGlyph::Home, "Home").clicked() {
                self.navigate_home();
            }
            if toolbar_icon_button(ui, SftpGlyph::Refresh, "Refresh folder").clicked() {
                self.refresh();
            }
            ui.add_space(SFTP_TOOLBAR_NAV_GAP);
            let mut breadcrumb_target = None;
            let breadcrumb_width = ui.available_width();
            egui::ScrollArea::horizontal()
                .id_salt((
                    "markdown_picker_breadcrumbs",
                    path_key(&self.pane.current_path),
                ))
                .max_width(breadcrumb_width)
                .max_height(32.0)
                .auto_shrink([false, true])
                .stick_to_right(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (index, segment) in breadcrumb_segments(&self.pane.current_path)
                            .into_iter()
                            .enumerate()
                        {
                            if index > 0 && segment.label != "/" {
                                ui.label(
                                    RichText::new("/")
                                        .font(font_for_text_role(SftpTextRole::Breadcrumb))
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                            let text = RichText::new(segment.label.clone())
                                .font(font_for_text_role(SftpTextRole::Breadcrumb))
                                .color(if segment.current {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_SECONDARY
                                });
                            if segment.current {
                                ui.label(text).on_hover_text(segment.path.display());
                            } else if ui
                                .add(
                                    egui::Button::new(text)
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(egui::Stroke::NONE)
                                        .min_size(egui::vec2(0.0, 24.0)),
                                )
                                .on_hover_text(segment.path.display())
                                .clicked()
                            {
                                breadcrumb_target = Some(segment.path);
                            }
                        }
                    });
                });
            if let Some(path) = breadcrumb_target {
                self.navigate_to_breadcrumb(path);
            }
        });
        ui.add_space(gap);

        let path_id = ui.make_persistent_id("markdown_picker_path");
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::L)) {
            ui.memory_mut(|memory| memory.request_focus(path_id));
        }
        let mut path_owns_keys = ui.memory(|memory| memory.has_focus(path_id));
        ui.horizontal(|ui| {
            let label = ui.label("File or folder path");
            let response = text_field(
                ui,
                TextEdit::singleline(&mut self.entered_path)
                    .id(path_id)
                    .char_limit(32 * 1024)
                    .hint_text("Absolute path, ~/path, or relative to this folder")
                    .desired_width((width - 210.0).max(80.0)),
            ).labelled_by(label.id)
                .on_hover_text("Paste a file or folder path. Relative paths start in the current folder. Ctrl+L (Command+L on macOS) focuses this field.");
            path_owns_keys |= response.has_focus() || response.lost_focus();
            if response.changed() {
                self.cancel_path_request();
            }
            let submit = path_owns_keys
                && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter));
            if action_button_enabled(
                ui,
                !self.entered_path.is_empty(),
                ActionButtonRole::Secondary,
                "Open path",
            ).clicked() || submit {
                self.submit_path();
            }
        });
        ui.add_space(gap);

        let mut filter_text = self.pane.filter.clone();
        let filter_response = show_filter_field(ui, &mut filter_text, PaneFocus::Local, width);
        if filter_response.changed() {
            self.pane.set_filter(filter_text);
        }
        ui.add_space(gap);

        ScrollArea::vertical()
            .id_salt("markdown_picker_listing")
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
        if let Some(summary) = self.pane.error.clone() {
            ui.colored_label(theme::STATUS_ERROR, summary);
            if let Some(details) = &self.pane.details {
                ui.label(details);
            }
            ui.add_space(6.0);
        }

        let columns = sftp_table_columns(width);
        // On short roots, column headers would consume the only usable
        // file row. The footer menu keeps the same sort choices.
        if !compact {
            let mut sort_clicked = None;
            ui.horizontal(|ui| {
                // The column widths returned by `sftp_table_columns` sum to
                // exactly `width`, so any inter-cell spacing pushes the table
                // wider than the filter field and breadcrumb above it. The SFTP
                // pane zeroes spacing for the same reason; the picker has to as
                // well or its header row overhangs the rest of the dialog.
                ui.spacing_mut().item_spacing.x = 0.0;
                if show_table_header_cell(
                    ui,
                    columns[0],
                    CellAlign::Left,
                    "Name",
                    self.pane.sort.column == SftpSortColumn::Name,
                    self.pane.sort.descending,
                )
                .clicked()
                {
                    sort_clicked = Some(SftpSortColumn::Name);
                }
                if show_table_header_cell(
                    ui,
                    columns[1],
                    CellAlign::Right,
                    "Size",
                    self.pane.sort.column == SftpSortColumn::Size,
                    self.pane.sort.descending,
                )
                .clicked()
                {
                    sort_clicked = Some(SftpSortColumn::Size);
                }
                if show_table_header_cell(
                    ui,
                    columns[2],
                    CellAlign::Left,
                    "Modified",
                    self.pane.sort.column == SftpSortColumn::Modified,
                    self.pane.sort.descending,
                )
                .clicked()
                {
                    sort_clicked = Some(SftpSortColumn::Modified);
                }
                if show_table_header_cell(
                    ui,
                    columns[3],
                    CellAlign::Left,
                    "Type",
                    self.pane.sort.column == SftpSortColumn::Type,
                    self.pane.sort.descending,
                )
                .clicked()
                {
                    sort_clicked = Some(SftpSortColumn::Type);
                }
            });
            if let Some(column) = sort_clicked {
                self.pane.set_sort(column);
            }
        }

        let mut picked_item: Option<SftpDirectoryItem> = None;
        let entries = self.pane.visible_entries();
        let mut rows_height = (viewport.height() - ui.min_rect().height())
            .max(SFTP_TABLE_ROW_HEIGHT);
        if compact {
            let spacing = ui.spacing().item_spacing.y;
            let pitch = SFTP_TABLE_ROW_HEIGHT + spacing;
            rows_height = ((rows_height + spacing) / pitch).floor() * pitch - spacing;
        }
        let scroll_output = ScrollArea::vertical()
            .id_salt("markdown_file_picker_rows")
            .max_height(280.0_f32.min(rows_height))
            .vertical_scroll_offset(self.pane.scroll_offset)
            .show_rows(ui, SFTP_TABLE_ROW_HEIGHT, entries.len(), |ui, range| {
                for item in &entries[range] {
                    let key = path_key(&item.path);
                    let selected = self.pane.selected_paths.contains(&key);
                    let openable =
                        item.file_type == SftpEntryType::Directory || is_openable_text_file(item);
                    let row = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.set_min_height(SFTP_TABLE_ROW_HEIGHT);
                            ui.set_max_height(SFTP_TABLE_ROW_HEIGHT);
                            let name_color = if !openable {
                                theme::TEXT_MUTED
                            } else if selected {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            // The icon has to be allocated inside a cell that
                            // already carries the row's full height. Allocating
                            // it straight into the row (which is only as tall as
                            // the icon until the taller text cells are added)
                            // centered it against its own 16px band, leaving
                            // every glyph floating above the name beside it.
                            // This mirrors `SftpFileManagerTab`'s name cell.
                            ui.allocate_ui_with_layout(
                                egui::vec2(columns[0], SFTP_TABLE_ROW_HEIGHT),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_min_width(columns[0]);
                                    ui.set_max_width(
                                        (columns[0] - SFTP_TABLE_CELL_PADDING).max(0.0),
                                    );
                                    ui.add_space(SFTP_TABLE_CELL_PADDING);
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(15.0, 15.0),
                                        Sense::hover(),
                                    );
                                    paint_sftp_glyph(
                                        ui.painter(),
                                        item_glyph(item),
                                        icon_rect,
                                        if openable {
                                            theme::TEXT_SECONDARY
                                        } else {
                                            theme::TEXT_MUTED
                                        },
                                    );
                                    ui.add_space(5.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(item.name.clone()).color(name_color),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            show_table_text_cell(
                                ui,
                                columns[1],
                                CellAlign::Right,
                                RichText::new(format_size(item.size)).color(theme::TEXT_MUTED),
                            );
                            show_table_text_cell(
                                ui,
                                columns[2],
                                CellAlign::Left,
                                RichText::new(format_modified(item.modified_at))
                                    .color(theme::TEXT_MUTED),
                            );
                            show_table_text_cell(
                                ui,
                                columns[3],
                                CellAlign::Left,
                                RichText::new(item_type_label(item)).color(theme::TEXT_MUTED),
                            );
                        })
                        .response;
                    let row_rect = row.rect;
                    let row_response = ui.interact(
                        row_rect,
                        ui.make_persistent_id(("markdown_file_picker_row", &key)),
                        Sense::click(),
                    );
                    if selected {
                        ui.painter().rect_filled(
                            row_rect,
                            0.0,
                            theme::SURFACE_TAB_ACTIVE.gamma_multiply(0.6),
                        );
                    }
                    let row_response = row_response.on_hover_cursor(egui::CursorIcon::Default);
                    if row_response.clicked() {
                        self.pane.select_single(&item.path);
                    }
                    if row_response.double_clicked() {
                        picked_item = Some(item.clone());
                    }
                }
            });
        self.pane.update_scroll_offset(scroll_output.state.offset.y);

        if !path_owns_keys && !self.pane.loading && ui.input(|input| input.key_pressed(Key::Enter))
        {
            if let Some(item) = self.pane.activate_cursor() {
                picked_item = Some(item);
            }
        }
        if !path_owns_keys && ui.input(|input| input.key_pressed(Key::ArrowDown)) {
            self.pane.move_cursor(1, false);
        }
        if !path_owns_keys && ui.input(|input| input.key_pressed(Key::ArrowUp)) {
            self.pane.move_cursor(-1, false);
        }

        if let Some(item) = picked_item {
            self.cancel_path_request();
            outcome = self.open_item(&item);
        }
            });
        });

        if matches!(outcome, MarkdownPickerOutcome::Pending) {
            if let Some(path) = self.pending_file.take() {
                outcome = MarkdownPickerOutcome::Open(path);
            }
        }
        outcome
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};
    use std::ffi::OsString;

    #[test]
    fn key_file_import_gui_sftp_preserves_passphrase_and_refuses_new_connection_target() {
        let mut target = test_launch_target(Some("profile-a"));
        let mut harness = Harness::new_ui_state(
            |ui, state: &mut (AuthenticationFormState, SftpFileManagerLaunchTarget)| {
                assert!(show_authentication_required(
                    ui,
                    crate::tabs::TabId::from_chip_id(99),
                    &state.1,
                    true,
                    &mut state.0
                )
                .is_none());
            },
            (
                AuthenticationFormState {
                    mode: AuthMode::PrivateKey,
                    private_key: SecretText::new("old"),
                    passphrase: SecretText::new("keep"),
                    ..Default::default()
                },
                target.clone(),
            ),
        );
        harness.run();
        let finish =
            crate::key_file_import::stage_for_test(&harness.ctx, &harness.state().0.key_import);
        finish("chosen key");
        harness.run();
        assert_eq!(harness.state().0.private_key.as_str(), "chosen key");
        assert_eq!(harness.state().0.passphrase.as_str(), "keep");
        let finish =
            crate::key_file_import::stage_for_test(&harness.ctx, &harness.state().0.key_import);
        target.profile_id = Some("profile-b".into());
        harness.state_mut().1 = target;
        harness.run();
        finish("old connection key");
        harness.run();
        assert!(harness.state().0.private_key.is_empty());
        assert!(harness.state().0.passphrase.is_empty());
    }

    struct AuthenticationHarnessState {
        command: Option<crate::tabs::AppCommand>,
        form: AuthenticationFormState,
        tab_id: crate::tabs::TabId,
    }

    impl Default for AuthenticationHarnessState {
        fn default() -> Self {
            Self {
                command: None,
                form: AuthenticationFormState::default(),
                tab_id: crate::tabs::TabId::next_for_test(),
            }
        }
    }

    /// Builds a `SftpFileManagerTab` for unit tests without going through
    /// `SftpFileManagerTab::new`, which spawns a real background worker
    /// thread that attempts a live SSH connection -- impractical (and
    /// network-dependent/flaky) in a unit test. Tests that need to feed
    /// synthetic `WorkerEvent`s directly into `apply_event` construct the
    /// struct literal here instead, with disconnected channels that no
    /// worker thread will ever touch.
    pub(super) fn test_tab() -> SftpFileManagerTab {
        let target = test_launch_target(None);
        let (command_sender, _command_receiver) =
            tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        let (event_sender, event_receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
        let context = egui::Context::default();
        SftpFileManagerTab {
            label: target.label.clone(),
            profile_identifier: target.profile_id.clone(),
            launch_target: FileManagerLaunchTarget::Sftp(target),
            local_pane: SftpPaneState::new(SftpPath::local(PathBuf::from("/tmp"))),
            remote_pane: SftpPaneState::new(SftpPath::remote("/")),
            pane_order: SftpPaneOrderPreference::default(),
            status_bar_visible: true,
            focused_pane: PaneFocus::Local,
            narrow_focus: PaneFocus::Local,
            connection_state: SftpConnectionState::Connecting,
            has_connected_once: false,
            transfer_drawer: TransferDrawerState::default(),
            collision_dialog: None,
            file_operations: file_operations::State::default(),
            command_sender,
            shutdown_sender: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_cancel: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_source: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_locations_scope: false,
            #[cfg(feature = "experimental-dev-tunnels")]
            files_recovery_pin: None,
            #[cfg(feature = "experimental-dev-tunnels")]
            host_files_retired: false,
            cleanup_reporter: SftpCleanupReporter::default(),
            event_receiver,
            event_sender,
            local_loader: LocalDirectoryLoader::paused_for_test(),
            repaint: context,
            next_local_request_id: 1,
            pending_host_key: None,
            verified_host_key_fingerprint: None,
            next_markdown_request_id: 1,
            pending_markdown_request: None,
            pending_markdown_open: None,
            operation_error: None,
            pending_application_command: None,
            last_local_pane_rect: None,
            last_remote_pane_rect: None,
            #[cfg(test)]
            gallery_local_display_path: None,
        }
    }

    fn history_request() -> SftpTransferRequest {
        SftpTransferRequest::new(
            SftpPath::local("/owned-fixture/source"),
            SftpPath::remote("/owned-fixture/destination"),
        )
        .expect("fixture crosses locations")
    }

    #[test]
    fn gui_sftp_admitted_prestart_outcomes_enter_finished_history() {
        let mut history = TransferDrawerState::<u64>::default();
        history.record_admitted((0..96).map(|id| (id, history_request())));
        assert_eq!(
            history.items.len(),
            96,
            "admitted rows must exist before ItemStarted"
        );
        for id in 0..96 {
            let item = history.item_mut(id).unwrap();
            assert_eq!(item.state, SftpTransferState::Queued);
            item.state = if id % 2 == 0 {
                SftpTransferState::Skipped
            } else {
                SftpTransferState::Failed {
                    reason: "pre-copy fixture failure".to_owned(),
                    kind: None,
                }
            };
            history.record_finished(id);
        }
        assert_eq!(history.finished_order.len(), 96);
        assert_eq!(history.items.len(), 96);
        assert!(history.active_transfer_ids().is_empty());
    }

    #[test]
    fn gui_sftp_finished_history_retires_old_failures_at_the_approved_limit() {
        let mut history = TransferDrawerState::<u64>::default();
        for id in 0..512 {
            history.upsert(id, history_request()).state = SftpTransferState::Failed {
                reason: "controlled failure".to_owned(),
                kind: None,
            };
            history.record_finished(id);
        }
        assert_eq!(history.items.len(), MAX_FINISHED_TRANSFER_HISTORY);
        assert_eq!(history.indices.len(), MAX_FINISHED_TRANSFER_HISTORY);
        assert_eq!(history.finished_order.len(), MAX_FINISHED_TRANSFER_HISTORY);
        assert_eq!(history.retired_finished, 384);
        assert!(history.item_mut(0).is_none());
        assert!(history.item_mut(511).is_some());
    }

    #[test]
    fn gui_sftp_transfer_paths_do_not_overlap_state() {
        fn text_shapes<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::epaint::TextShape>) {
            match shape {
                egui::Shape::Text(text) => out.push(text),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        text_shapes(shape, out);
                    }
                }
                _ => {}
            }
        }
        for (width, long_paths) in [180.0, 320.0, 780.0, 1076.0]
            .into_iter()
            .flat_map(|width| [false, true].map(|long_paths| (width, long_paths)))
        {
            let mut tab = test_tab();
            for event in festerm_ssh::gallery_transfer_events(false) {
                tab.apply_transfer_event(event);
            }
            let id = tab.transfer_drawer.items[0].transfer_id;
            tab.transfer_drawer = TransferDrawerState::default();
            let mut request = history_request();
            let repeats = if long_paths { 8 } else { 0 };
            request.source = SftpPath::remote(format!(
                "/source/{}/one.txt",
                "long-source/".repeat(repeats)
            ));
            request.destination = SftpPath::local(format!(
                "/target/{}/one.txt",
                "long-target/".repeat(repeats)
            ));
            tab.transfer_drawer.upsert(id, request).state = SftpTransferState::Completed;
            let context = egui::Context::default();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::Frame::new()
                        .inner_margin(16)
                        .show(ui, |ui| tab.show_transfer_drawer(ui));
                },
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                text_shapes(&clipped.shape, &mut texts);
            }
            let state = texts
                .iter()
                .find(|text| text.galley.job.text == "Completed")
                .expect("state is painted");
            let state_rect = state.visual_bounding_rect();
            assert!(
                state_rect.left() >= 28.0 - 1.0 && state_rect.right() <= width - 28.0 + 1.0,
                "state stays within padded drawer at {width}: {state_rect:?}"
            );
            if width >= 320.0 {
                assert!(
                    (state_rect.right() - (width - 28.0)).abs() < 3.0,
                    "state retains trailing alignment for short and wrapped paths at {width}: {state_rect:?}"
                );
            }
            let paths: Vec<_> = texts
                .iter()
                .filter(|text| {
                    text.galley.job.text.contains("/source/")
                        || text.galley.job.text.contains("/target/")
                })
                .collect();
            for token in ["/source/", "/target/"] {
                assert!(
                    paths
                        .iter()
                        .any(|path| path.galley.job.text.contains(token)),
                    "both paths remain painted: {token} at {width}"
                );
            }
            for path in paths {
                let rect = path.visual_bounding_rect();
                assert!(
                    !rect.intersects(state_rect),
                    "path overlaps state at {width}: {rect:?} / {state_rect:?}"
                );
                assert!(
                    rect.left() >= 28.0 - 1.0 && rect.right() <= width - 28.0 + 1.0,
                    "path stays within padded drawer at {width}: {rect:?}"
                );
            }
        }
    }

    #[test]
    fn gui_sftp_transfer_drawer_fits_and_paints_proportional_progress() {
        fn rectangles(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Rect(rect) => out.push(rect.clone()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        rectangles(shape, out);
                    }
                }
                _ => {}
            }
        }
        for width in [320.0, 640.0, 1180.0] {
            for progress in [0, 25, 50, 100] {
                let mut tab = test_tab();
                for event in festerm_ssh::gallery_transfer_events(false) {
                    tab.apply_transfer_event(event);
                }
                let id = tab.transfer_drawer.items[0].transfer_id;
                tab.transfer_drawer = TransferDrawerState::default();
                let mut request = history_request();
                request.source = SftpPath::local(PathBuf::from(format!(
                    "/controlled/{}/input.dat",
                    "long-file-name".repeat(12)
                )));
                let item = tab.transfer_drawer.upsert(id, request);
                item.state = if progress == 100 {
                    SftpTransferState::Completed
                } else {
                    SftpTransferState::Running
                };
                let fill_color = transfer_state_color(&item.state);
                item.total_bytes = Some(100);
                item.bytes_transferred = progress;
                let context = egui::Context::default();
                context.set_visuals(theme::default_visuals());
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 500.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        egui::Frame::new().inner_margin(16).show(ui, |ui| {
                            let available = ui.available_rect_before_wrap();
                            tab.show_transfer_drawer(ui);
                            assert!(ui.min_rect().is_finite(), "drawer geometry must be finite");
                            assert!(
                                ui.min_rect().right() <= available.right() + 1.0,
                                "drawer exceeds {width}px window: {:?} vs {available:?}",
                                ui.min_rect()
                            );
                        });
                    },
                );
                output.textures_delta.clear();
                let mut rects = Vec::new();
                for clipped in &output.shapes {
                    rectangles(&clipped.shape, &mut rects);
                }
                let tracks: Vec<_> = rects
                    .iter()
                    .filter(|r| {
                        r.fill == theme::SURFACE_TAB_INACTIVE && r.rect.width() > width / 2.0
                    })
                    .collect();
                let fills: Vec<_> = rects.iter().filter(|r| r.fill == fill_color).collect();
                assert_eq!(
                    tracks.len(),
                    2,
                    "aggregate and byte bars have visible remaining tracks"
                );
                assert_eq!(
                    fills.len(),
                    2,
                    "aggregate and byte bars have separate progress fill"
                );
                for (track, fill) in tracks.iter().zip(fills) {
                    assert!(
                        track.rect.left() >= 28.0 && track.rect.right() <= width - 28.0 + 1.0,
                        "progress preserves panel padding at {width}px: {:?}",
                        track.rect
                    );
                    assert!(
                        (fill.rect.width() - track.rect.width() * progress as f32 / 100.0).abs()
                            < 0.1,
                        "painted fill must match {progress}% of the actual track"
                    );
                }
            }
        }
    }

    #[test]
    fn gui_sftp_history_keeps_active_rows_and_retires_by_finish_order() {
        let mut history = TransferDrawerState::<u64>::default();
        for id in 0..2 {
            history.upsert(id, history_request()).state = SftpTransferState::Running;
        }
        for id in 2..1002 {
            history.upsert(id, history_request()).state = SftpTransferState::Completed;
            history.record_finished(id);
        }
        assert_eq!(history.items.len(), MAX_FINISHED_TRANSFER_HISTORY + 2);
        assert!(history.item_mut(0).is_some());
        assert!(history.item_mut(1).is_some());
        history.item_mut(0).unwrap().state = SftpTransferState::Completed;
        history.record_finished(0);
        assert_eq!(history.items.len(), MAX_FINISHED_TRANSFER_HISTORY + 1);
        assert!(
            history.item_mut(0).is_some(),
            "late finish is the newest, not the oldest"
        );
        assert!(
            history.item_mut(1).is_some(),
            "ongoing work cannot be retired"
        );
        assert!(history.item_mut(874).is_none());
        assert_eq!(history.finished_order.back(), Some(&0));
    }

    #[test]
    fn gui_sftp_history_duplicate_finishes_and_clear_preserve_index_integrity() {
        let mut history = TransferDrawerState::<u64>::default();
        history.upsert(0, history_request()).state = SftpTransferState::Running;
        for id in 1..257 {
            history.upsert(id, history_request()).state = SftpTransferState::Completed;
            history.record_finished(id);
            history.record_finished(id);
        }
        assert_eq!(history.retired_finished, 128);
        assert_eq!(history.finished_ids.len(), MAX_FINISHED_TRANSFER_HISTORY);
        for item in &history.items {
            assert_eq!(
                history.items[history.indices[&item.transfer_id]].transfer_id,
                item.transfer_id
            );
        }
        history.clear_finished();
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.indices.len(), 1);
        assert!(history.item_mut(0).is_some());
        assert!(history.finished_order.is_empty());
        assert!(history.finished_ids.is_empty());
        assert!(history.item_mut(256).is_none());
    }

    #[test]
    fn gui_sftp_history_reclaims_a_large_active_peak_and_reports_retirement() {
        let mut history = TransferDrawerState::<u64>::default();
        for id in 0..4096 {
            history.upsert(id, history_request()).state = SftpTransferState::Running;
        }
        assert!(history.items.capacity() > MAX_FINISHED_TRANSFER_HISTORY * 4);
        for id in 0..4096 {
            history.item_mut(id).unwrap().state = SftpTransferState::Cancelled;
            history.record_finished(id);
        }
        assert_eq!(history.items.len(), MAX_FINISHED_TRANSFER_HISTORY);
        assert!(history.items.capacity() <= MAX_FINISHED_TRANSFER_HISTORY * 4);
        assert!(history.indices.capacity() <= MAX_FINISHED_TRANSFER_HISTORY * 4);
        let notice = history.retirement_notice().unwrap();
        assert!(notice.contains("3968 older finished transfers retired"));
        assert!(notice.contains("latest 128"));
    }

    #[test]
    fn gui_sftp_history_retirement_preserves_the_active_rows_widget_identity() {
        fn row_ids(
            context: &egui::Context,
            history: &TransferDrawerState<u64>,
        ) -> HashMap<u64, egui::Id> {
            let mut ids = HashMap::new();
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                show_transfer_history_rows(ui, &history.items, |ui, item| {
                    ids.insert(item.transfer_id, ui.button("Controlled row action").id);
                });
            });
            output.textures_delta.clear();
            ids
        }

        let mut history = TransferDrawerState::<u64>::default();
        for id in 0..128 {
            history.upsert(id, history_request()).state = SftpTransferState::Completed;
            history.record_finished(id);
        }
        let active_id = 10_000;
        history.upsert(active_id, history_request()).state = SftpTransferState::Running;
        let context = egui::Context::default();
        let before = row_ids(&context, &history);
        assert_eq!(history.indices[&active_id], 128);
        for id in 128..256 {
            history.upsert(id, history_request()).state = SftpTransferState::Completed;
            history.record_finished(id);
        }
        assert_eq!(history.indices[&active_id], 0);
        let after = row_ids(&context, &history);
        assert_eq!(before[&active_id], after[&active_id]);
        assert!(!after.values().any(|id| *id == before[&0]));
    }

    fn tab_with_command_receiver() -> (
        SftpFileManagerTab,
        tokio::sync::mpsc::Receiver<WorkerCommand>,
    ) {
        let mut tab = test_tab();
        let (sender, receiver) = tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        tab.command_sender = sender;
        tab.connection_state = SftpConnectionState::Ready;
        (tab, receiver)
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    pub(super) fn assert_framed_unavailable_entry_actions(snapshot: SftpDirectorySnapshot) {
        use egui_kittest::kittest::{By, Queryable};
        let unavailable = snapshot
            .entries
            .iter()
            .find(|entry| entry.name == "escape")
            .unwrap()
            .clone();
        let regular = snapshot
            .entries
            .iter()
            .find(|entry| entry.name == "notes.md")
            .unwrap()
            .clone();
        assert_eq!(unavailable.file_type, SftpEntryType::Other);
        for rooted in [true, false] {
            let (mut tab, mut commands) = tab_with_command_receiver();
            tab.local_pane.current_path = SftpPath::local(std::env::temp_dir());
            if rooted {
                tab.launch_target = FileManagerLaunchTarget::HostFiles(HostFilesLaunchTarget {
                    label: "Owned Files".into(),
                    profile_id: None,
                    account: None,
                    locator: "owned.use".into(),
                });
            }
            tab.remote_pane.current_path = snapshot.path.clone();
            tab.remote_pane.set_snapshot(snapshot.clone(), None);
            tab.remote_pane.select_single(&unavailable.path);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1000.0, 900.0))
                .build_ui_state(
                    |ui, tab: &mut SftpFileManagerTab| {
                        ui.allocate_ui(egui::vec2(950.0, 650.0), |ui| {
                            tab.show_pane(ui, PaneFocus::Remote)
                        });
                        tab.show_transfer_rail(ui, 100.0, TransferRailLayout::Horizontal);
                    },
                    tab,
                );
            harness.run();
            harness.get_by_label(if rooted { "Unavailable" } else { "Other" });
            harness.get(
                By::new()
                    .label("Download to Local")
                    .predicate(move |node| node.is_disabled() == rooted),
            );
            let tab = harness.state_mut();
            let path = tab.remote_pane.current_path.clone();
            tab.open_item(PaneFocus::Remote, &unavailable);
            assert_eq!(tab.remote_pane.current_path, path);
            assert!(
                commands.try_recv().is_err(),
                "unsupported row must not open or preview"
            );
            tab.queue_transfer(PaneFocus::Remote);
            if rooted {
                assert!(
                    commands.try_recv().is_err(),
                    "no button/drag transfer for unavailable entry"
                );
                tab.remote_pane
                    .selected_paths
                    .insert(path_key(&regular.path));
                tab.queue_transfer(PaneFocus::Remote);
                assert!(
                    commands.try_recv().is_err(),
                    "mixed selection must be rejected whole"
                );
                let requests = [&regular, &unavailable]
                    .map(|entry| {
                        SftpTransferRequest::new(
                            entry.path.clone(),
                            tab.local_pane.current_path.clone(),
                        )
                        .unwrap()
                    })
                    .to_vec();
                assert!(tab
                    .submit_worker_command(WorkerCommand::Enqueue(requests))
                    .is_err());
                assert!(
                    commands.try_recv().is_err(),
                    "central command must not partially enqueue"
                );
            } else {
                assert!(
                    matches!(commands.try_recv().unwrap(), WorkerCommand::Enqueue(_)),
                    "generic SFTP Other behavior must remain unchanged"
                );
            }
            tab.remote_pane.select_single(&regular.path);
            assert!(tab.pane_transfer_action(PaneFocus::Remote).enabled);
            tab.queue_transfer(PaneFocus::Remote);
            let WorkerCommand::Enqueue(requests) = commands.try_recv().unwrap() else {
                panic!("expected regular file transfer")
            };
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].source, regular.path);
        }
    }

    fn fill_command_bridge(tab: &mut SftpFileManagerTab) {
        for _ in 0..GUI_SFTP_COMMAND_CAPACITY {
            tab.submit_worker_command(WorkerCommand::Reconnect).unwrap();
        }
    }

    #[test]
    fn gui_sftp_terminal_rows_are_ineligible_for_a_collision_modal() {
        let mut history = TransferDrawerState::<u64>::default();
        history.record_admitted((0..2).map(|id| (id, history_request())));
        assert!(history.has_active_transfer(0));
        assert!(!history.has_active_transfer(2));
        for terminal in [
            SftpTransferState::Completed,
            SftpTransferState::Skipped,
            SftpTransferState::Cancelled,
            SftpTransferState::Failed {
                reason: "owned fixture failure".to_owned(),
                kind: None,
            },
        ] {
            history.item_mut(0).unwrap().state = terminal;
            history.record_finished(0);
            assert!(!history.has_active_transfer(0));
            assert!(
                history.has_active_transfer(1),
                "unrelated ongoing decisions remain eligible"
            );
        }
        history.clear_finished();
        assert!(!history.has_active_transfer(0));
        assert!(history.has_active_transfer(1));
    }

    #[test]
    fn gui_sftp_refused_backend_admission_creates_no_phantom_history() {
        let mut tab = test_tab();
        tab.apply_event(WorkerEvent::TransferCommandFailed {
            action: "queue the transfer",
            details: "owned backend admission refusal".to_owned(),
        });
        assert!(tab.transfer_drawer.items.is_empty());
        assert!(tab.transfer_drawer.finished_order.is_empty());
        assert_eq!(
            tab.operation_error.as_ref().unwrap().1,
            "owned backend admission refusal"
        );
    }

    #[test]
    fn gui_sftp_bulk_cancel_header_refuses_whole_action_then_uses_one_slot() {
        use egui_kittest::{kittest::Queryable, Harness};

        let (tab, mut receiver) = tab_with_command_receiver();
        let mut history = TransferDrawerState::<u64>::default();
        history.record_admitted((0..96).map(|id| (id, history_request())));
        let mut harness = Harness::builder().build_ui_state(
            |ui, (tab, history): &mut (SftpFileManagerTab, TransferDrawerState<u64>)| {
                let summary = history.summary().unwrap();
                if let Some(command) = show_transfer_drawer_heading(ui, history, &summary) {
                    let _ = tab.submit_worker_command(command);
                }
            },
            (tab, history),
        );
        fill_command_bridge(&mut harness.state_mut().0);
        harness.get_by_label("Cancel").click();
        harness.run_steps(3);
        assert_eq!(receiver.len(), GUI_SFTP_COMMAND_CAPACITY);
        assert!(harness
            .state()
            .0
            .operation_error
            .as_ref()
            .unwrap()
            .1
            .contains("64 queued commands"));
        assert_eq!(harness.state().1.active_transfer_ids().len(), 96);
        receiver.try_recv().unwrap();
        harness.get_by_label("Cancel").click();
        harness.run_steps(3);
        let mut bulk_commands = 0;
        while let Ok(command) = receiver.try_recv() {
            match command {
                WorkerCommand::CancelAllTransfers => bulk_commands += 1,
                WorkerCommand::Reconnect => {}
                other => panic!("unexpected header command: {other:?}"),
            }
        }
        assert_eq!(
            bulk_commands, 1,
            "one available slot must admit the entire cancel action"
        );
        assert_eq!(
            harness.state().1.active_transfer_ids().len(),
            96,
            "rows await engine outcomes"
        );
    }

    #[test]
    fn gui_sftp_command_bridge_refuses_full_and_closed_queues_without_false_success() {
        let (mut tab, mut receiver) = tab_with_command_receiver();
        fill_command_bridge(&mut tab);
        let error = tab
            .submit_worker_command(WorkerCommand::Reconnect)
            .unwrap_err();
        assert!(error.contains("64 queued commands"));
        assert_eq!(receiver.len(), GUI_SFTP_COMMAND_CAPACITY);
        assert!(matches!(tab.connection_state, SftpConnectionState::Ready));
        assert_eq!(tab.operation_error.as_ref().unwrap().1, error);
        receiver.try_recv().unwrap();
        tab.submit_worker_command(WorkerCommand::Reconnect).unwrap();
        drop(receiver);
        let error = tab
            .submit_worker_command(WorkerCommand::Reconnect)
            .unwrap_err();
        assert!(error.contains("Reopen this tab"));
        assert_eq!(tab.operation_error.as_ref().unwrap().1, error);
    }

    #[test]
    fn gui_sftp_refused_reconnect_preserves_connection_and_spinner_until_admitted() {
        let (mut tab, mut receiver) = tab_with_command_receiver();
        fill_command_bridge(&mut tab);
        tab.remote_pane.loading = false;
        tab.request_reconnect();
        assert!(matches!(tab.connection_state, SftpConnectionState::Ready));
        assert!(!tab.remote_pane.loading);
        assert!(tab.operation_error.is_some());
        receiver.try_recv().unwrap();
        tab.request_reconnect();
        assert!(matches!(
            tab.connection_state,
            SftpConnectionState::Connecting
        ));
        assert!(tab.remote_pane.loading);
        drop(receiver);
        tab.connection_state = SftpConnectionState::Failed {
            summary: "owned failure".to_owned(),
            details: "owned detail".to_owned(),
        };
        tab.remote_pane.loading = false;
        tab.request_reconnect();
        assert!(matches!(
            tab.connection_state,
            SftpConnectionState::Failed { .. }
        ));
        assert!(!tab.remote_pane.loading);
        assert!(tab
            .operation_error
            .as_ref()
            .unwrap()
            .1
            .contains("Reopen this tab"));
    }

    #[test]
    fn gui_sftp_external_drop_and_oversized_batches_refuse_before_bridge_admission() {
        let (mut tab, receiver) = tab_with_command_receiver();
        let maximum = SftpTransferManager::max_batch_items();
        let requests = vec![history_request(); maximum + 1];
        let error = tab
            .submit_worker_command(WorkerCommand::Enqueue(requests))
            .unwrap_err();
        assert!(error.contains(&format!("batch limit is {maximum}")));
        assert_eq!(receiver.len(), 0);
        tab.submit_worker_command(WorkerCommand::Enqueue(vec![history_request(); maximum]))
            .unwrap();
        for _ in 1..GUI_SFTP_COMMAND_CAPACITY {
            tab.submit_worker_command(WorkerCommand::Reconnect).unwrap();
        }
        let result = tab.enqueue_external_drop_upload(vec![PathBuf::from("/owned-fixture/file")]);
        assert!(
            result.is_err(),
            "a rejected drop must not return a successful item count"
        );
        assert_eq!(receiver.len(), GUI_SFTP_COMMAND_CAPACITY);
    }

    #[test]
    fn gui_sftp_refused_navigation_preserves_back_stack_breadcrumbs_and_loading_state() {
        let (mut tab, receiver) = tab_with_command_receiver();
        fill_command_bridge(&mut tab);
        tab.remote_pane.push_history(SftpPath::remote("/one"));
        tab.remote_pane.update_scroll_offset(25.0);
        tab.remote_pane.push_history(SftpPath::remote("/one/two"));
        tab.remote_pane.update_scroll_offset(75.0);
        tab.remote_pane.current_path = SftpPath::remote("/one/two");
        tab.remote_pane.loading = false;
        let history = tab.remote_pane.history.clone();
        let offsets = tab.remote_pane.history_scroll_offsets.clone();
        let path = tab.remote_pane.current_path.clone();
        tab.navigate_back(PaneFocus::Remote);
        assert_eq!(tab.remote_pane.history, history);
        assert_eq!(tab.remote_pane.current_path, path);
        tab.navigate_to_path(PaneFocus::Remote, SftpPath::remote("/"));
        assert_eq!(tab.remote_pane.history, history);
        assert_eq!(tab.remote_pane.current_path, path);
        assert!(!load_path(
            &mut tab,
            PaneFocus::Remote,
            SftpPath::remote("/new"),
            true
        ));
        assert_eq!(tab.remote_pane.history, history);
        assert_eq!(tab.remote_pane.current_path, path);
        assert_eq!(tab.remote_pane.history_scroll_offsets, offsets);
        assert_eq!(tab.remote_pane.scroll_offset, 75.0);
        assert!(!tab.remote_pane.loading);
        assert_eq!(receiver.len(), GUI_SFTP_COMMAND_CAPACITY);
    }

    #[test]
    fn gui_sftp_admitted_back_and_ancestor_navigation_restore_scroll_after_queue_recovery() {
        let (mut tab, mut receiver) = tab_with_command_receiver();
        fill_command_bridge(&mut tab);
        tab.remote_pane.update_scroll_offset(10.0);
        tab.remote_pane.push_history(SftpPath::remote("/one"));
        tab.remote_pane.update_scroll_offset(25.0);
        tab.remote_pane.push_history(SftpPath::remote("/one/two"));
        tab.remote_pane.update_scroll_offset(75.0);
        receiver.try_recv().unwrap();
        tab.navigate_back(PaneFocus::Remote);
        assert_eq!(tab.remote_pane.current_path, SftpPath::remote("/one"));
        assert_eq!(tab.remote_pane.scroll_offset, 25.0);
        assert_eq!(tab.remote_pane.previous_valid_scroll_offset, 75.0);
        assert!(tab.remote_pane.loading);
        receiver.try_recv().unwrap();
        tab.navigate_to_path(PaneFocus::Remote, SftpPath::remote("/"));
        assert_eq!(tab.remote_pane.current_path, SftpPath::remote("/"));
        assert_eq!(tab.remote_pane.scroll_offset, 10.0);
        assert_eq!(tab.remote_pane.history, vec![SftpPath::remote("/")]);
        let mut admitted_paths = Vec::new();
        while let Ok(command) = receiver.try_recv() {
            if let WorkerCommand::LoadRemote { path, .. } = command {
                admitted_paths.push(path);
            }
        }
        assert_eq!(admitted_paths, vec!["/one", "/"]);
    }

    #[test]
    fn gui_sftp_refused_markdown_read_keeps_the_previous_request_generation() {
        let (mut tab, _receiver) = tab_with_command_receiver();
        fill_command_bridge(&mut tab);
        tab.next_markdown_request_id = 12;
        tab.pending_markdown_request = Some(PendingMarkdownRequest {
            request_id: 11,
            path: "/previous.md".to_owned(),
        });
        tab.request_remote_markdown_snapshot("/rejected.md".to_owned());
        let pending = tab.pending_markdown_request.as_ref().unwrap();
        assert_eq!(pending.request_id, 11);
        assert_eq!(pending.path, "/previous.md");
        assert_eq!(tab.next_markdown_request_id, 12);
        assert!(tab.operation_error.is_some());
    }

    fn bridge_event(sequence: usize) -> WorkerEvent {
        WorkerEvent::TransferCommandFailed {
            action: "controlled fixture",
            details: sequence.to_string(),
        }
    }

    #[test]
    fn gui_sftp_event_bridge_and_poll_budget_are_exact_and_preserve_order() {
        let mut tab = test_tab();
        let repaint_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = Arc::clone(&repaint_count);
        tab.repaint.set_request_repaint_callback(move |_| {
            observed.fetch_add(1, AtomicOrdering::Relaxed);
        });
        for index in 0..GUI_SFTP_EVENT_CAPACITY {
            tab.event_sender.try_send(bridge_event(index)).unwrap();
        }
        assert!(matches!(
            tab.event_sender
                .try_send(bridge_event(GUI_SFTP_EVENT_CAPACITY)),
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)),
        ));
        tab.poll();
        assert_eq!(
            tab.event_receiver.len(),
            GUI_SFTP_EVENT_CAPACITY - GUI_SFTP_POLL_BUDGET
        );
        assert_eq!(tab.operation_error.as_ref().unwrap().1, "63");
        assert!(
            repaint_count.load(AtomicOrdering::Relaxed) > 0,
            "remaining work must wake another frame"
        );
        tab.poll();
        assert_eq!(tab.operation_error.as_ref().unwrap().1, "127");
        assert!(tab.event_receiver.is_empty());
    }

    #[test]
    fn gui_sftp_owner_close_preempts_a_full_async_event_bridge() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let (sender, mut receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
                for index in 0..GUI_SFTP_EVENT_CAPACITY {
                    sender.try_send(bridge_event(index)).unwrap();
                }
                let (shutdown, mut owner) = tokio::sync::oneshot::channel();
                let work = wait_for_sftp_tab_owner(sender.send(bridge_event(999)), &mut owner);
                tokio::pin!(work);
                assert!(tokio::time::timeout(Duration::from_millis(10), &mut work)
                    .await
                    .is_err());
                shutdown.send(()).unwrap();
                let result = tokio::time::timeout(Duration::from_secs(1), work)
                    .await
                    .unwrap();
                assert!(matches!(result, SftpTabWork::OwnerClosed));
                assert_eq!(receiver.len(), GUI_SFTP_EVENT_CAPACITY);
                receiver.try_recv().unwrap();
                sender.send(bridge_event(999)).await.unwrap();
                assert_eq!(receiver.len(), GUI_SFTP_EVENT_CAPACITY);
            });
    }

    #[test]
    fn gui_sftp_local_event_producer_unblocks_when_the_frontend_closes() {
        let (sender, receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
        for index in 0..GUI_SFTP_EVENT_CAPACITY {
            sender.try_send(bridge_event(index)).unwrap();
        }
        let (result_sender, result_receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            result_sender
                .send(sender.blocking_send(bridge_event(999)).is_err())
                .unwrap();
        });
        drop(receiver);
        assert!(result_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap());
        worker.join().unwrap();
    }

    #[test]
    fn gui_sftp_observed_cleanup_notice_survives_a_blocked_bridge_and_owner_close() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let (sender, _receiver) = tokio::sync::mpsc::channel(GUI_SFTP_EVENT_CAPACITY);
                for index in 0..GUI_SFTP_EVENT_CAPACITY {
                    sender.try_send(bridge_event(index)).unwrap();
                }
                let reporter = SftpCleanupReporter::default();
                let (notice_sender, notice_receiver) = mpsc::sync_channel(1);
                reporter.set_sender(notice_sender);
                let repaint = egui::Context::default();
                let mut events = Vec::new();
                buffer_transfer_event(
                    &mut events,
                    SftpTransferEvent::CleanupIncomplete {
                        error: festerm_ssh::SftpSessionError::PartialFileOwnershipUnconfirmed {
                            path: "/owned-fixture/recovery.festerm-part".to_owned(),
                        },
                    },
                    &reporter,
                    "owned transfer",
                    &repaint,
                );
                assert_eq!(events.len(), 1);
                assert!(
                    events[0].is_none(),
                    "reported cleanup must remain a progress barrier"
                );
                let (shutdown, mut owner) = tokio::sync::oneshot::channel();
                let work = wait_for_sftp_tab_owner(sender.send(bridge_event(999)), &mut owner);
                tokio::pin!(work);
                assert!(tokio::time::timeout(Duration::from_millis(10), &mut work)
                    .await
                    .is_err());
                shutdown.send(()).unwrap();
                assert!(matches!(
                    tokio::time::timeout(Duration::from_secs(1), work)
                        .await
                        .unwrap(),
                    SftpTabWork::OwnerClosed,
                ));
                drop(events);
                let notice = notice_receiver.try_recv().unwrap();
                assert_eq!(notice.name, "owned transfer");
                assert!(notice
                    .detail
                    .contains("/owned-fixture/recovery.festerm-part"));
                assert!(
                    notice_receiver.try_recv().is_err(),
                    "notice must not be delivered twice"
                );
            });
    }

    #[test]
    fn gui_sftp_progress_coalescing_keeps_the_latest_value_and_critical_barriers() {
        #[derive(Debug, PartialEq)]
        enum Event {
            Progress(u64, u64, usize),
            Critical(&'static str),
        }
        let key = |event: &Event| match event {
            Event::Progress(batch, id, _) => Some((*batch, *id)),
            Event::Critical(_) => None,
        };
        let mut events = Vec::new();
        for sequence in 0..64 {
            push_coalescing_progress(&mut events, Event::Progress(1, 1, sequence), key);
        }
        assert_eq!(events, vec![Event::Progress(1, 1, 63)]);
        push_coalescing_progress(&mut events, Event::Critical("collision"), key);
        push_coalescing_progress(&mut events, Event::Progress(1, 1, 64), key);
        push_coalescing_progress(&mut events, Event::Progress(1, 2, 65), key);
        push_coalescing_progress(&mut events, Event::Progress(2, 2, 66), key);
        push_coalescing_progress(&mut events, Event::Critical("failed"), key);
        assert_eq!(
            events,
            vec![
                Event::Progress(1, 1, 63),
                Event::Critical("collision"),
                Event::Progress(1, 1, 64),
                Event::Progress(1, 2, 65),
                Event::Progress(2, 2, 66),
                Event::Critical("failed"),
            ]
        );
    }

    #[test]
    fn gui_sftp_cleanup_report_outlives_the_tab_and_follows_its_current_window() {
        use crate::tabs::{AppState, TabContent};
        let context = egui::Context::default();
        let mut source = AppState::with_launcher(festerm_config::Configuration::empty());
        let mut destination = AppState::with_launcher(festerm_config::Configuration::empty());
        let tab = test_tab();
        let reporter = tab.cleanup_reporter.clone();
        let id = source.active_tab().id;
        let mut owned_tab = source.detach_tab(id).unwrap();
        owned_tab.content = TabContent::SftpFileManager(Box::new(tab));
        source.adopt_tab(owned_tab, None);
        destination.adopt_tab(source.detach_tab(id).unwrap(), None);
        drop(destination.detach_tab(id).unwrap());
        reporter.report(
            "owned SFTP fixture".to_owned(),
            festerm_ssh::SftpSessionError::TransferCommitInterrupted {
                temporary: "/fixture/report.festerm-part".to_owned(),
                destination: "/fixture/report".to_owned(),
            },
            &context,
        );
        assert!(source.take_sftp_cleanup_notice().is_none());
        let notice = destination.take_sftp_cleanup_notice().unwrap();
        assert_eq!(notice.name, "owned SFTP fixture");
        assert!(notice.detail.contains("/fixture/report.festerm-part"));
        assert!(destination.take_sftp_cleanup_notice().is_none());
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_detached_cleanup_hides_location_selectors_and_keeps_uncertainty() {
        use crate::tabs::{AppState, TabContent};
        const SELECTOR: &str = "0123456789abcdef0123456789abcdef";
        let mut state = AppState::with_launcher(festerm_config::Configuration::empty());
        let tab = test_tab();
        let reporter = tab.cleanup_reporter.clone();
        let id = state.active_tab().id;
        let mut owned_tab = state.detach_tab(id).unwrap();
        owned_tab.content = TabContent::SftpFileManager(Box::new(tab));
        state.adopt_tab(owned_tab, None);
        drop(state.detach_tab(id).unwrap());

        let error = festerm_ssh::SftpSessionError::PublicationUncertain {
            path: format!("/{SELECTOR}/uploaded.txt"),
            reason: format!("Could not inspect recovery at /{SELECTOR}/.owned-part"),
        };
        let context = egui::Context::default();
        reporter.report_files(
            "Owned Files".into(),
            error,
            FilesCleanup::Transfer { namespaced: true },
            &context,
        );
        let notice = state.take_sftp_cleanup_notice().unwrap();
        assert_eq!(notice.headline, "Files publication outcome is unknown");
        assert!(notice.detail.contains("may have published"));
        assert!(!notice.detail.contains(SELECTOR));
        assert!(notice.path.is_empty());
        assert!(!format!("{notice:?}").contains(SELECTOR));
        let diagnostic = notice._cleanup_diagnostic.as_ref().unwrap().error();
        assert!(matches!(
            diagnostic,
            festerm_ssh::SftpSessionError::PublicationUncertain { path, reason }
                if path == &format!("/{SELECTOR}/uploaded.txt")
                    && reason == &format!("Could not inspect recovery at /{SELECTOR}/.owned-part")
        ));
        let legacy = festerm_ssh::SftpSessionError::PublicationUncertain {
            path: "/owned.txt".into(),
            reason: "Could not inspect recovery at /.owned-part".into(),
        };
        let legacy_message = legacy.to_string();
        reporter.report_files(
            "Owned legacy Files".into(),
            legacy,
            FilesCleanup::Transfer { namespaced: false },
            &context,
        );
        assert_eq!(
            state.take_sftp_cleanup_notice().unwrap().detail,
            legacy_message
        );
    }

    #[test]
    fn gui_sftp_upload_recovery_update_notice_keeps_remote_result_separate() {
        let reporter = SftpCleanupReporter::default();
        let (sender, receiver) = mpsc::sync_channel(1);
        reporter.set_sender(sender);
        reporter.report_recovery_update(
            "Owned fixture",
            "/owned/file.festerm-part",
            Some("/owned/file"),
            &egui::Context::default(),
        );
        let notice = receiver.try_recv().unwrap();
        assert_eq!(notice.headline, "The remote transfer result is unchanged.");
        assert!(notice.detail.contains("/owned/file.festerm-part"));
        assert!(notice.detail.contains("Review interrupted uploads"));
        assert!(
            notice.acknowledgement_path.is_none(),
            "dismissing a notice cannot acknowledge the durable report"
        );
    }

    #[test]
    fn gui_sftp_cleanup_notices_are_bounded_without_waiting_for_a_closed_window() {
        let reporter = SftpCleanupReporter::default();
        let (sender, receiver) = mpsc::sync_channel(1);
        reporter.set_sender(sender);
        let context = egui::Context::default();
        for _ in 0..2 {
            reporter.report(
                "owned fixture".to_owned(),
                festerm_ssh::SftpSessionError::CancellationCleanupTimedOut,
                &context,
            );
        }
        assert!(receiver.try_recv().is_ok());
        assert!(matches!(
            receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        drop(receiver);
        reporter.report(
            "closed fixture".to_owned(),
            festerm_ssh::SftpSessionError::CancellationCleanupTimedOut,
            &context,
        );
    }

    #[test]
    fn gui_sftp_preserved_output_notice_reports_a_recovery_path() {
        let mut tab = test_tab();
        tab.apply_transfer_event(SftpTransferEvent::CleanupIncomplete {
            error: festerm_ssh::SftpSessionError::PartialFileOwnershipUnconfirmed {
                path: "/fixture/report.festerm-part".to_owned(),
            },
        });
        assert!(tab.transfer_drawer.items.is_empty());
        let (summary, detail) = tab.operation_error.as_ref().unwrap();
        assert_eq!(summary, "SFTP cleanup is incomplete");
        assert!(detail.contains("/fixture/report.festerm-part"));
        assert!(detail.contains("file was not removed"));
    }

    #[test]
    fn dropping_gui_sftp_tab_signals_owner_shutdown() {
        let mut tab = test_tab();
        let (shutdown, mut closed) = tokio::sync::oneshot::channel();
        tab.shutdown_sender = Some(shutdown);
        drop(tab);
        assert_eq!(closed.try_recv(), Ok(()));
    }

    #[test]
    fn gui_sftp_owner_close_preempts_already_ready_work() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (shutdown, mut closed) = tokio::sync::oneshot::channel();
            shutdown.send(()).unwrap();
            let mut started = false;
            let result = wait_for_sftp_tab_owner(
                async {
                    started = true;
                },
                &mut closed,
            )
            .await;
            assert!(matches!(result, SftpTabWork::OwnerClosed));
            assert!(!started);
        });
    }

    #[test]
    fn gui_sftp_owner_signal_survives_a_completed_connect_phase() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (shutdown, mut closed) = tokio::sync::oneshot::channel();
            assert!(matches!(
                wait_for_sftp_tab_owner(async { 42 }, &mut closed).await,
                SftpTabWork::Completed(42)
            ));
            shutdown.send(()).unwrap();
            assert!(matches!(
                wait_for_sftp_tab_owner(std::future::pending::<()>(), &mut closed).await,
                SftpTabWork::OwnerClosed
            ));
        });
    }

    pub(crate) fn paint_fixture(context: &egui::Context, rows: usize) -> SftpFileManagerTab {
        assert!(rows <= 5000);
        let mut tab = test_tab();
        tab.repaint = context.clone();
        tab.connection_state = SftpConnectionState::Ready;
        tab.has_connected_once = true;
        for (pane, location, path) in [
            (
                &mut tab.local_pane,
                SftpLocation::Local,
                SftpPath::local("paint-fixture"),
            ),
            (
                &mut tab.remote_pane,
                SftpLocation::Remote,
                SftpPath::remote("/paint-fixture"),
            ),
        ] {
            pane.set_snapshot(
                SftpDirectorySnapshot {
                    location,
                    path: path.clone(),
                    loaded_at: SystemTime::UNIX_EPOCH,
                    entries: (0..rows)
                        .map(|index| {
                            let name = format!("entry-{index:06}.txt");
                            SftpDirectoryItem {
                                path: path.join_child(&name),
                                name,
                                file_type: SftpEntryType::File,
                                size: Some(index as u64 * 128),
                                modified_at: None,
                                permissions: Some(0o644),
                            }
                        })
                        .collect(),
                },
                None,
            );
            if rows > 0 {
                pane.select_single(&path.join_child("entry-000000.txt"));
            }
        }
        tab
    }

    #[test]
    fn long_breadcrumbs_stay_inside_the_toolbar_above_filter_and_actions() {
        for focus in [PaneFocus::Local, PaneFocus::Remote] {
            for width in [280.0, 330.0, 460.0] {
                for scale in [1.0, 2.0] {
                    let context = egui::Context::default();
                    let mut tab = paint_fixture(&context, 0);
                    let path = "/home/evidence/.local/share/festerm-native-campaign/GUI-F352-R45157491569/public-source";
                    let pane = match focus {
                        PaneFocus::Local => &mut tab.local_pane,
                        PaneFocus::Remote => &mut tab.remote_pane,
                    };
                    pane.current_path = match focus {
                        PaneFocus::Local => SftpPath::local(path),
                        PaneFocus::Remote => SftpPath::remote(path),
                    };
                    pane.path_text = pane.current_path.display();
                    let path_label = format!("{} path {}", focus.label(), pane.path_text);
                    let mut harness = Harness::builder()
                        .with_size(egui::vec2(width, 500.0))
                        .with_pixels_per_point(scale)
                        .with_step_dt(1.0 / 60.0)
                        .with_max_steps(100)
                        .build_ui_state(
                            |ui, tab: &mut SftpFileManagerTab| {
                                tab.show_pane(ui, focus);
                            },
                            tab,
                        );
                    harness.run();
                    let bar = harness.get_by_label(&path_label).rect();
                    let leaf = harness.get_by_label("public-source").rect();
                    let filter = harness.get_by_role(egui::accesskit::Role::TextInput).rect();
                    let action = harness
                        .get_by_label(&format!("New directory in {} folder", focus.label()))
                        .rect();
                    assert!(leaf.bottom() <= bar.bottom(), "breadcrumb escapes toolbar at {focus:?}, width={width}, scale={scale}: {leaf:?}, {bar:?}");
                    assert!(
                        leaf.bottom() < filter.top() && leaf.bottom() < action.top(),
                        "breadcrumb overlaps controls at {focus:?}, width={width}, scale={scale}"
                    );
                    // Double-clicking the empty frame margin still edits the
                    // full path; breadcrumb labels retain text selection.
                    let empty_margin = egui::pos2(bar.right() - 3.0, bar.center().y);
                    for _ in 0..2 {
                        harness.event(egui::Event::PointerMoved(empty_margin));
                        for pressed in [true, false] {
                            harness.event(egui::Event::PointerButton {
                                pos: empty_margin,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::default(),
                            });
                        }
                        harness.run();
                    }
                    let pane = match focus {
                        PaneFocus::Local => &harness.state().local_pane,
                        PaneFocus::Remote => &harness.state().remote_pane,
                    };
                    assert!(
                        pane.editing_path,
                        "double-click path at {focus:?}, width={width}, scale={scale}"
                    );
                    assert_eq!(pane.path_text, path);
                }
            }
        }
    }

    #[test]
    fn long_remote_identity_keeps_connection_status_and_reconnect_in_the_pane() {
        for width in [280.0, 460.0, 900.0] {
            for disconnected in [false, true] {
                let mut tab = paint_fixture(&egui::Context::default(), 0);
                let FileManagerLaunchTarget::Sftp(target) = &mut tab.launch_target else {
                    unreachable!();
                };
                target.host = "festerm-90d265f22b4e46f0a046be499b4a6650.usw2.example.test".into();
                let identity = format!("· {}", tab.launch_target.identity_label());
                if disconnected {
                    tab.connection_state = SftpConnectionState::Disconnected {
                        summary: "Disconnected fixture".into(),
                        details: String::new(),
                    };
                }
                let mut harness = Harness::builder()
                    .with_size(egui::vec2(width, 500.0))
                    .build_ui_state(
                        |ui, tab: &mut SftpFileManagerTab| {
                            tab.show_pane(ui, PaneFocus::Remote);
                        },
                        tab,
                    );
                harness.run();
                let identity_rect = harness.get_by_label(&identity).rect();
                let status_rect = harness
                    .get_by_label(if disconnected {
                        "Disconnected"
                    } else {
                        "Connected"
                    })
                    .rect();
                assert!(
                    identity_rect.right() < status_rect.left(),
                    "identity overlaps status at width {width}: {identity_rect:?}, {status_rect:?}"
                );
                assert!(
                    status_rect.right() <= width,
                    "status escapes pane at width {width}"
                );
                if disconnected {
                    assert!(harness.get_by_label("Reconnect").rect().right() <= width);
                }
            }
        }
    }

    #[test]
    fn textureless_sftp_panes_preserve_pixels_geometry_and_selection() {
        use crate::software_background::PanelTestProbe;
        use egui_kittest::wgpu::{create_render_state, default_wgpu_setup, WgpuTestRenderer};

        for scale in [1.0, 1.25, 2.0] {
            for width in [980.3, 460.3] {
                for clipped in [false, true] {
                    let render = |native| {
                        let state = create_render_state(default_wgpu_setup(), Default::default());
                        let probe = std::cell::OnceCell::new();
                        let focused_widget = std::cell::Cell::new(None);
                        let context = egui::Context::default();
                        let tab_id = crate::tabs::AppState::for_test().active();
                        let mut harness = Harness::builder()
                            .with_size(egui::vec2(width, 680.7))
                            .with_pixels_per_point(scale)
                            .renderer(WgpuTestRenderer::from_render_state(state.clone()))
                            .build_ui_state(
                                |ui, tab: &mut SftpFileManagerTab| {
                                    ui.ctx().set_theme(egui::ThemePreference::Dark);
                                    ui.ctx().set_visuals(theme::default_visuals());
                                    ui.style_mut().animation_time = 0.0;
                                    if native {
                                        probe.get_or_init(|| {
                                            PanelTestProbe::install(ui.ctx(), &state)
                                        });
                                    }
                                    if clipped {
                                        ui.set_clip_rect(egui::Rect::from_min_max(
                                            egui::pos2(11.25, 13.5),
                                            egui::pos2(width - 16.75, 661.25),
                                        ));
                                    }
                                    assert!(tab.show(ui, tab_id).is_none());
                                    focused_widget.set(ui.ctx().memory(|memory| memory.focused()));
                                },
                                paint_fixture(&context, 100),
                            );
                        harness.run();
                        let geometry = (
                            harness.state().last_local_pane_rect,
                            harness.state().last_remote_pane_rect,
                            harness.get_by_label("Local entry-000000.txt").rect(),
                        );
                        let image = harness.render().expect("full SFTP widget framebuffer");
                        assert!(
                            image
                                .pixels()
                                .filter(|pixel| pixel.0 == theme::TEXT_PRIMARY.to_array())
                                .count()
                                > 20
                        );
                        if native {
                            assert_eq!(
                                probe.get().unwrap().paints(),
                                if width < SFTP_SPLIT_VIEW_MIN_WIDTH {
                                    2
                                } else {
                                    4
                                },
                                "only pane and table frames are routed"
                            );
                        }
                        harness.get_by_label("Local entry-000001.txt").click();
                        harness.run();
                        let tab = harness.state();
                        assert_eq!(
                            tab.local_pane.selected_paths,
                            BTreeSet::from([path_key(
                                &SftpPath::local("paint-fixture").join_child("entry-000001.txt")
                            )])
                        );
                        assert_eq!(tab.remote_pane.selected_count(), 1);
                        assert_eq!(tab.local_pane.item_count(), 100);
                        assert_eq!(tab.remote_pane.item_count(), 100);
                        assert_eq!(tab.focused_pane, PaneFocus::Local);
                        harness.state_mut().local_pane.filter_focus_requested = true;
                        harness.run();
                        assert_eq!(
                            focused_widget.get(),
                            Some(filter_field_id(PaneFocus::Local))
                        );
                        (image, geometry)
                    };
                    assert_eq!(
                        render(false),
                        render(true),
                        "scale={scale}, width={width}, clipped={clipped}"
                    );
                }
            }
        }
    }

    fn item(name: &str, file_type: SftpEntryType, size: Option<u64>) -> SftpDirectoryItem {
        SftpDirectoryItem {
            name: name.to_owned(),
            path: SftpPath::local(PathBuf::from(name)),
            file_type,
            size,
            modified_at: None,
            permissions: None,
        }
    }

    fn selection_footer_pane(sizes: &[Option<u64>]) -> SftpPaneState {
        let mut pane = SftpPaneState::new(SftpPath::remote("/owned"));
        let entries: Vec<_> = sizes
            .iter()
            .enumerate()
            .map(|(index, size)| {
                let name = format!("file-{index}");
                SftpDirectoryItem {
                    path: pane.current_path.join_child(&name),
                    name,
                    file_type: SftpEntryType::File,
                    size: *size,
                    modified_at: None,
                    permissions: None,
                }
            })
            .collect();
        let selection = entries.iter().map(|entry| path_key(&entry.path)).collect();
        pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Remote,
                path: pane.current_path.clone(),
                loaded_at: SystemTime::UNIX_EPOCH,
                entries,
            },
            None,
        );
        pane.selected_paths = selection;
        pane
    }

    #[test]
    fn selection_footer_preserves_known_zero_and_complete_sum() {
        let empty = selection_footer_pane(&[]);
        assert_eq!(footer_summary(&empty), "0 selected");
        let zero = selection_footer_pane(&[Some(0)]);
        assert_eq!(zero.selected_total_size(), Some(0));
        assert_eq!(footer_summary(&zero), "1 selected · 0 B");
        let sum = selection_footer_pane(&[Some(1024), Some(2048)]);
        assert_eq!(sum.selected_total_size(), Some(3072));
        assert_eq!(footer_summary(&sum), "2 selected · 3.0 KiB");
    }

    #[test]
    fn selection_footer_omits_unknown_and_stale_sizes() {
        for case in [
            "unknown",
            "mixed",
            "stale",
            "missing_entry",
            "wrong_directory",
            "missing_snapshot",
        ] {
            let mut pane = selection_footer_pane(&[Some(1024), Some(2048)]);
            match case {
                "unknown" => {
                    for entry in &mut pane.snapshot.as_mut().unwrap().entries {
                        entry.size = None;
                    }
                }
                "mixed" => pane.snapshot.as_mut().unwrap().entries[1].size = None,
                "stale" => pane.stale = true,
                "missing_entry" => {
                    pane.snapshot.as_mut().unwrap().entries.pop();
                }
                "wrong_directory" => pane.current_path = SftpPath::remote("/other"),
                "missing_snapshot" => pane.snapshot = None,
                _ => unreachable!(),
            }
            assert_eq!(pane.selected_total_size(), None, "{case}");
            assert_eq!(footer_summary(&pane), "2 selected", "{case}");
        }
        let unknown = selection_footer_pane(&[None]);
        assert_eq!(footer_summary(&unknown), "1 selected");
    }

    #[test]
    fn selection_footer_omits_overflow_without_losing_selection_count() {
        let maximum = selection_footer_pane(&[Some(u64::MAX)]);
        assert_eq!(maximum.selected_total_size(), Some(u64::MAX));
        let overflow = selection_footer_pane(&[Some(u64::MAX), Some(1)]);
        assert_eq!(overflow.selected_total_size(), None);
        assert_eq!(footer_summary(&overflow), "2 selected");
    }

    #[test]
    fn format_modified_matches_mockup_relative_and_absolute_conventions() {
        // 2026-09-04 09:27:00 UTC, used as a fixed "now" so the test doesn't
        // depend on the wall clock.
        let now = 1_788_513_620u64;
        // Same UTC calendar day, earlier in the morning.
        let today_early = now - 3 * 3600 - 47 * 60; // 05:40:20 UTC same day
        assert_eq!(
            format_modified_from_epoch_seconds(today_early, now),
            "Today 05:33"
        );
        // Previous UTC calendar day.
        let yesterday = now - SECONDS_PER_DAY as u64;
        assert_eq!(
            format_modified_from_epoch_seconds(yesterday, now),
            "Yesterday"
        );
        // Several days earlier, same year -> "Mon D" without a year suffix.
        let last_week = now - 5 * SECONDS_PER_DAY as u64;
        assert_eq!(format_modified_from_epoch_seconds(last_week, now), "Aug 30");
        // A prior year -> "Mon D, YYYY".
        let last_year = now - 400 * SECONDS_PER_DAY as u64;
        assert_eq!(
            format_modified_from_epoch_seconds(last_year, now),
            "Jul 31, 2025"
        );
    }

    #[test]
    fn format_modified_handles_missing_timestamps() {
        assert_eq!(format_modified(None), "—");
    }

    #[test]
    fn secret_text_preserves_unicode_across_insert_delete_growth_and_take() {
        let mut secret = SecretText::new("é漢🙂");
        assert_eq!(
            egui::TextBuffer::insert_text(&mut secret, "ß", egui::text::CharIndex(1)),
            1
        );
        assert_eq!(secret.as_str(), "éß漢🙂");

        egui::TextBuffer::delete_char_range(
            &mut secret,
            egui::text::CharIndex(1)..egui::text::CharIndex(3),
        );
        assert_eq!(secret.as_str(), "é🙂");

        let growth = "密".repeat(80);
        assert_eq!(
            egui::TextBuffer::insert_text(&mut secret, &growth, egui::text::CharIndex(1)),
            80
        );
        assert_eq!(secret.as_str(), format!("é{growth}🙂"));
        assert_eq!(secret.take(), format!("é{growth}🙂"));
        assert!(secret.is_empty());
    }

    #[test]
    fn sensitive_private_key_rejects_copy_and_scrubs_cut_payload() {
        let target = test_launch_target(Some("production"));
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command =
                    show_authentication_required(ui, state.tab_id, &target, true, &mut state.form);
            },
            AuthenticationHarnessState::default(),
        );
        harness.run();
        harness.get_by_label("Private key").click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::MultilineTextInput)
            .focus();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::MultilineTextInput)
            .type_text("private-key-sentinel");
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();

        harness.event(egui::Event::Copy);
        harness.run();
        assert!(harness
            .output()
            .platform_output
            .commands
            .iter()
            .all(|command| !matches!(command, egui::OutputCommand::CopyText(_))));
        assert_eq!(
            harness.state().form.private_key.as_str(),
            "private-key-sentinel"
        );

        harness.event(egui::Event::Cut);
        harness.run();
        assert!(harness
            .output()
            .platform_output
            .commands
            .iter()
            .all(|command| !matches!(command, egui::OutputCommand::CopyText(_))));
        assert!(harness.state().form.private_key.is_empty());
    }

    #[test]
    fn sensitive_private_key_ime_commit_replaces_unicode_preedit() {
        let target = test_launch_target(Some("production"));
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command =
                    show_authentication_required(ui, state.tab_id, &target, true, &mut state.form);
            },
            AuthenticationHarnessState::default(),
        );
        harness.run();
        harness.get_by_label("Private key").click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::MultilineTextInput)
            .focus();
        harness.run();
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "é漢".to_owned(),
            active_range_chars: Some(0..2),
        }));
        harness.run();
        harness.event(egui::Event::Ime(egui::ImeEvent::Commit("é漢🙂".to_owned())));
        harness.run();

        assert_eq!(harness.state().form.private_key.as_str(), "é漢🙂");
    }

    #[test]
    fn profiles_authentication_back_and_escape_clear_all_credential_drafts() {
        for escape in [false, true] {
            let target = test_launch_target(Some("production"));
            let mut harness = Harness::builder().build_ui_state(
                move |ui, state: &mut AuthenticationHarnessState| {
                    if let Some(command) = show_authentication_required(
                        ui,
                        state.tab_id,
                        &target,
                        true,
                        &mut state.form,
                    ) {
                        state.command = Some(command);
                    }
                },
                AuthenticationHarnessState::default(),
            );
            harness.run();
            harness.get_by_label("Open SFTP file manager").click();
            harness.run();
            assert!(
                harness.state().command.is_none(),
                "invalid authentication stays on the form"
            );
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .focus();
            harness.run();
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .type_text("unsubmitted-password");
            harness.run();
            harness.get_by_label("Private key").click();
            harness.run();
            harness
                .get_by_role(egui::accesskit::Role::MultilineTextInput)
                .type_text("unsubmitted-private-key");
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .focus();
            harness.run();
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .type_text("unsubmitted-passphrase");
            harness.run();
            assert_eq!(harness.state().form.mode, AuthMode::PrivateKey);
            assert!(!harness.state().form.password.is_empty());
            assert!(!harness.state().form.private_key.is_empty());
            assert!(!harness.state().form.passphrase.is_empty());

            if escape {
                harness.key_press(egui::Key::Escape);
            } else {
                harness.get_by_label("Back to Profiles").click();
            }
            harness.run();

            assert!(matches!(
                harness.state().command,
                Some(crate::tabs::AppCommand::OpenProfiles)
            ));
            assert_eq!(harness.state().form.mode, AuthMode::Password);
            assert!(harness.state().form.password.is_empty());
            assert!(harness.state().form.private_key.is_empty());
            assert!(harness.state().form.passphrase.is_empty());
        }
    }

    #[test]
    fn invalid_destination_keeps_credentials_in_the_secure_draft() {
        for mode in [AuthMode::Password, AuthMode::PrivateKey] {
            let target = test_launch_target(None);
            let bound_target = target.clone();
            let mut harness = Harness::builder().build_ui_state(
                move |ui, state: &mut AuthenticationHarnessState| {
                    state.command = show_authentication_required(
                        ui,
                        state.tab_id,
                        &target,
                        false,
                        &mut state.form,
                    );
                },
                AuthenticationHarnessState {
                    form: AuthenticationFormState {
                        bound_target: Some(bound_target),
                        password: SecretText::new("retained-password"),
                        private_key: SecretText::new("retained-private-key"),
                        passphrase: SecretText::new("retained-passphrase"),
                        mode,
                        destination_initialized: true,
                        username: "alice".to_owned(),
                        host: "invalid.example.test".to_owned(),
                        port: "not-a-port".to_owned(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            );

            harness.run();
            harness.get_by_label("Open SFTP file manager").click();
            harness.run();

            assert!(harness.state().command.is_none());
            assert_eq!(
                harness.state().form.sensitive_draft_for_test(),
                (
                    "retained-password",
                    "retained-private-key",
                    "retained-passphrase",
                    mode == AuthMode::PrivateKey,
                )
            );
            assert_eq!(
                harness.state().form.feedback.as_deref(),
                Some("Port must be a number between 1 and 65535.")
            );
        }
    }

    #[test]
    fn sensitive_password_enter_submits_the_authentication_form() {
        let target = test_launch_target(Some("production"));
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                if let Some(command) =
                    show_authentication_required(ui, state.tab_id, &target, true, &mut state.form)
                {
                    state.command = Some(command);
                }
            },
            AuthenticationHarnessState::default(),
        );

        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .focus();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .type_text("submitted-password");
        harness.key_press(egui::Key::Enter);
        harness.run();

        assert!(matches!(
            harness.state().command,
            Some(crate::tabs::AppCommand::StartSftpFileManager { .. })
        ));
    }

    #[test]
    fn authentication_state_fails_closed_if_reused_for_a_different_target() {
        let profile_a = test_launch_target(Some("profile-a"));
        let mut profile_b = test_launch_target(Some("profile-b"));
        profile_b.label = "profile-b".to_owned();
        profile_b.username = "bob".to_owned();
        profile_b.host = "b.example.test".to_owned();
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command = show_authentication_required(
                    ui,
                    state.tab_id,
                    &profile_b,
                    true,
                    &mut state.form,
                );
            },
            AuthenticationHarnessState {
                form: AuthenticationFormState {
                    bound_target: Some(profile_a),
                    password: SecretText::new("profile-a-password"),
                    private_key: SecretText::new("profile-a-private-key"),
                    passphrase: SecretText::new("profile-a-passphrase"),
                    mode: AuthMode::PrivateKey,
                    destination_initialized: true,
                    username: "alice".to_owned(),
                    host: "a.example.test".to_owned(),
                    port: "22".to_owned(),
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        harness.run();

        assert!(harness.state().form.is_pristine_for_test());
        assert_eq!(harness.state().form.username, "bob");
        assert_eq!(harness.state().form.host, "b.example.test");
        assert_eq!(harness.state().form.port, "22");
    }

    #[test]
    fn authentication_surface_offers_the_saved_credential_for_gui_sftp() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: Some("production".to_owned()),
            stored_credential_kind: Some(CredentialKind::Password),
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                if let Some(next) =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form)
                {
                    state.command = Some(next);
                }
            },
            AuthenticationHarnessState::default(),
        );
        harness.run();

        harness.get_by_label("Use stored password").click();
        harness.run();

        assert!(matches!(
            &harness.state().command,
            Some(crate::tabs::AppCommand::StartStoredSftpFileManagerProfile {
                target,
                ..
            }) if target.profile_id.as_deref() == Some("production")
        ));
    }

    #[test]
    fn gui_sftp_ask_chooser_resolves_stored_launch_and_resets_before_cancellation() {
        let target = SftpFileManagerLaunchTarget {
            label: "fixture".to_owned(),
            username: "fixture".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: Some("fixture".to_owned()),
            stored_credential_kind: Some(CredentialKind::Password),
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Ask,
        };
        let tab_id = crate::tabs::TabId::next_for_test();
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                if let Some(command) =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form)
                {
                    state.command = Some(command);
                }
            },
            AuthenticationHarnessState {
                tab_id,
                ..Default::default()
            },
        );
        harness.run();
        harness.get_by_label("Use stored password").click();
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("Automatic").click();
        harness.run();
        harness.get_by_label("Use stored password").click();
        harness.run();
        assert!(matches!(
            &harness.state().command,
            Some(crate::tabs::AppCommand::StartStoredSftpFileManagerProfile { target })
                if target.local_bind_policy == LocalBindPolicy::Automatic
        ));
        harness.state_mut().command = None;
        harness.state_mut().form = AuthenticationFormState::default();
        harness.run();
        harness.get_by_label("Use stored password").click();
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(crate::tabs::AppCommand::CancelConnectionSetup { tab_id: id }) if id == tab_id
        ));
    }

    #[test]
    fn gui_sftp_unresolved_source_keeps_password_until_an_explicit_choice() {
        let target = SftpFileManagerLaunchTarget {
            label: "fixture".to_owned(),
            username: "fixture".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Ask,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                if let Some(next) =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form)
                {
                    state.command = Some(next);
                }
            },
            AuthenticationHarnessState::default(),
        );
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .type_text("fixture");
        harness.run();
        harness.get_by_label("Open SFTP file manager").click();
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("Automatic").click();
        harness.run();
        harness.get_by_label("Open SFTP file manager").click();
        harness.run();
        assert!(matches!(
            &harness.state().command,
            Some(crate::tabs::AppCommand::StartSftpFileManager { target, authentication: SftpFileManagerAuthentication::Password(password) })
                if target.local_bind_policy == LocalBindPolicy::Automatic && password == "fixture"
        ));
    }

    #[test]
    fn gui_sftp_saved_target_applies_explicit_automatic_source_choice() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: Some("production".to_owned()),
            stored_credential_kind: Some(CredentialKind::Password),
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Ask,
        };
        let state = AuthenticationFormState {
            source: LocalBindDraft::from_policy(LocalBindPolicy::Automatic),
            ..AuthenticationFormState::default()
        };

        let resolved =
            resolve_edited_target(&target, &state).expect("explicit Automatic resolves Ask");

        assert_eq!(resolved.local_bind_policy, LocalBindPolicy::Automatic);
        assert_eq!(resolved.host, "sftp.example.test");
    }

    #[test]
    fn gui_sftp_manual_password_target_applies_fixed_source_choice() {
        let address = "127.0.0.1".parse().unwrap();
        let target = SftpFileManagerLaunchTarget {
            label: "ad-hoc".to_owned(),
            username: "old".to_owned(),
            host: "old.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Ask,
        };
        let state = AuthenticationFormState {
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: "2022".to_owned(),
            source: LocalBindDraft::from_policy(LocalBindPolicy::Address(address)),
            ..AuthenticationFormState::default()
        };

        let resolved =
            resolve_edited_target(&target, &state).expect("fixed source resolves target");

        assert_eq!(resolved.username, "deploy");
        assert_eq!(resolved.host, "sftp.example.test");
        assert_eq!(resolved.port, 2022);
        assert_eq!(resolved.local_bind_policy.fixed_address(), Some(address));
        assert!(
            !resolved.known_host_persisted,
            "editing the destination must clear stale host-key persistence"
        );
    }

    #[test]
    fn authentication_surface_uses_the_standard_inner_padding() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form);
            },
            AuthenticationHarnessState::default(),
        );

        harness.run();

        assert!(
            harness.get_by_label("Open GUI SFTP").rect().left() >= 16.0,
            "the GUI SFTP auth form should use the same inset as other full-tab forms"
        );
    }

    #[test]
    fn authentication_surface_allows_connecting_before_host_trust_is_persisted() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: false,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                if let Some(next) =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form)
                {
                    state.command = Some(next);
                }
            },
            AuthenticationHarnessState {
                form: AuthenticationFormState {
                    password: SecretText::new("secret"),
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        harness.run();
        harness.get_by_label("Open SFTP file manager").click();
        harness.run();

        assert!(matches!(
            harness.state().command,
            Some(crate::tabs::AppCommand::StartSftpFileManager { .. })
        ));
    }

    #[test]
    fn authentication_surface_focuses_the_password_field_on_arrival() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form);
            },
            AuthenticationHarnessState::default(),
        );

        harness.run();

        assert!(
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .is_focused(),
            "arriving from the connection form should put the caret in the password box"
        );

        // One-shot: focus must be releasable, otherwise Tab and clicking
        // another field would be permanently overridden.
        harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("the ad-hoc destination row renders editable fields")
            .focus();
        harness.run();
        assert!(
            !harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .is_focused(),
            "the password focus request must not be re-issued every frame"
        );
    }

    #[test]
    fn authentication_surface_refocuses_the_password_after_returning_from_a_failure() {
        struct ReentryState {
            visible: bool,
            form: AuthenticationFormState,
            tab_id: crate::tabs::TabId,
        }

        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut ReentryState| {
                if state.visible {
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form);
                } else {
                    // Stands in for the connecting/failed surface the tab
                    // swaps in while the form is away.
                    ui.label("Connection failed.");
                }
            },
            ReentryState {
                visible: true,
                form: AuthenticationFormState::default(),
                tab_id: crate::tabs::TabId::next_for_test(),
            },
        );

        harness.run();
        harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("the ad-hoc destination row renders editable fields")
            .focus();
        harness.run();
        assert!(!harness
            .get_by_role(egui::accesskit::Role::PasswordInput)
            .is_focused());

        // Leave for the failure surface, then come back via "Edit
        // connection…": the password should be ready to retype.
        harness.state_mut().visible = false;
        harness.run();
        harness.state_mut().visible = true;
        harness.run();

        assert!(
            harness
                .get_by_role(egui::accesskit::Role::PasswordInput)
                .is_focused(),
            "returning to the credential form should refocus the password box"
        );
    }

    #[test]
    fn authentication_surface_focuses_the_key_box_when_switching_to_private_key() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut AuthenticationHarnessState| {
                state.command =
                    show_authentication_required(ui, state.tab_id, &target, false, &mut state.form);
            },
            AuthenticationHarnessState::default(),
        );

        harness.run();
        harness.get_by_label("Private key").click();
        harness.run();

        assert!(
            harness
                .get_by_role(egui::accesskit::Role::MultilineTextInput)
                .is_focused(),
            "switching auth mode should move focus to that mode's first empty field"
        );
    }

    #[test]
    fn unknown_host_key_prompt_shows_inline_trust_actions() {
        let target = SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: None,
            stored_credential_kind: None,
            known_host_persisted: false,
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let prompt = HostKeyPrompt::new("sftp.example.test", 22, "SHA256:abcDef012+/");
        let tab_id = crate::tabs::AppState::for_test().active();
        let mut harness = Harness::builder().build_ui_state(
            move |ui, command: &mut Option<crate::tabs::AppCommand>| {
                *command = show_host_key_prompt(ui, tab_id, &target, &prompt);
            },
            None,
        );

        harness.run();
        assert!(harness.query_by_label("Accept Once").is_some());
        assert!(harness.query_by_label("Accept and Remember").is_some());
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_choose_location_recovery_is_an_explicit_host_command_only() {
        use crate::tabs::AppCommand;
        use festerm_tunnel_bridge::{
            file_client::NavigationPreference,
            ordinary_auth::{OrdinaryHostInfo, OrdinaryRoute, ORDINARY_VERSION},
            owner_auth::PinnedHost,
        };
        let host_info = OrdinaryHostInfo {
            version: ORDINARY_VERSION,
            route: OrdinaryRoute {
                tunnel_id: "owned-tunnel".into(),
                cluster: "use".into(),
                endpoint_id: "owned-endpoint".into(),
                port: 1,
                host: PinnedHost {
                    host: Default::default(),
                    host_key_fingerprint: format!("SHA256:{}", "A".repeat(43)),
                },
            },
            installation: Default::default(),
            principal: Default::default(),
            policy_epoch: festerm_host_protocol::Epoch::new(1).unwrap(),
        };
        let original_account = 42;
        for (host, authenticated) in [(true, true), (true, false), (false, false)] {
            let context = egui::Context::default();
            let mut tab = paint_fixture(&context, 0);
            tab.has_connected_once = false;
            let target = HostFilesLaunchTarget {
                label: "owned Files".into(),
                profile_id: Some("owned-profile".into()),
                account: Some("owned-account".into()),
                locator: "owned.use".into(),
            };
            if host {
                tab.launch_target = FileManagerLaunchTarget::HostFiles(target.clone());
            }
            if authenticated {
                tab.apply_event(host_files::files_authenticated(
                    &host_info,
                    original_account,
                    true,
                ));
            }
            tab.apply_event(WorkerEvent::ConnectionFailed {
                summary: "Could not open files".into(),
                details: "Starting folder unavailable".into(),
            });
            let tab_id = crate::tabs::AppState::for_test().active();
            let mut harness = Harness::builder().build_ui_state(
                move |ui, state: &mut (SftpFileManagerTab, Option<AppCommand>)| {
                    if let Some(command) = state
                        .0
                        .show_connection_status_banner(ui, tab_id)
                        .or_else(|| state.0.take_pending_markdown_command())
                    {
                        state.1 = Some(command);
                    }
                },
                (tab, None),
            );
            harness.run();
            assert!(harness.state().1.is_none());
            if authenticated {
                harness.get_by_label("Choose location…").click();
                harness.run();
                let Some(AppCommand::ReopenDevTunnelFiles {
                    target: actual,
                    pin,
                    navigation,
                }) = &harness.state().1
                else {
                    panic!("chooser must use the pinned reopening route");
                };
                assert_eq!(actual.locator, target.locator);
                assert_eq!(actual.profile_id, target.profile_id);
                assert_eq!(actual.account, target.account);
                assert_eq!(pin.account_id, original_account);
                assert_eq!(pin.expected_host.host, host_info.route.host);
                assert_eq!(pin.expected_host.installation, host_info.installation);
                assert_eq!(pin.expected_host.principal, host_info.principal);
                assert_eq!(*navigation, NavigationPreference::ChooseLocation);
                harness.get_by_label("Retry").click();
                harness.run();
                assert!(matches!(
                    &harness.state().1,
                    Some(AppCommand::ReopenDevTunnelFiles { pin, navigation: NavigationPreference::DefaultStart, .. })
                        if pin.account_id == original_account
                            && pin.expected_host.host == host_info.route.host
                            && pin.expected_host.installation == host_info.installation
                            && pin.expected_host.principal == host_info.principal
                ));
            } else {
                assert!(harness.query_by_label("Choose location…").is_none());
                if host {
                    harness.get_by_label("Choose host again…").click();
                    harness.run();
                    assert!(matches!(
                        &harness.state().1,
                        Some(AppCommand::CreateProfile {
                            kind: crate::tabs::NewProfileKind::DevTunnelFiles
                        })
                    ));
                }
            }
        }
    }

    #[test]
    fn failed_connection_banner_shows_diagnostic_details() {
        let state = SftpConnectionState::Failed {
            summary: "Connection failed".to_owned(),
            details: "The SSH host key was rejected or the trust prompt expired.".to_owned(),
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, command: &mut Option<crate::tabs::AppCommand>| {
                show_connection_status_banner_ui(ui, &state, "Retry", true);
                *command = None;
            },
            None,
        );

        harness.run();

        assert!(harness.query_by_label("Connection failed").is_some());
        assert!(harness
            .query_by_label("The SSH host key was rejected or the trust prompt expired.")
            .is_some());
        assert!(
            harness.query_by_label("Retry").is_some(),
            "a failed connection must offer a Retry action"
        );
        assert!(
            harness.query_by_label("Edit connection…").is_some(),
            "a failed (never-connected) attempt must offer a way to fix the destination"
        );
    }

    #[test]
    fn disconnected_connection_banner_shows_diagnostic_details() {
        let state = SftpConnectionState::Disconnected {
            summary: "Disconnected".to_owned(),
            details: "The SSH/SFTP connection could not be established.".to_owned(),
        };
        let mut harness = Harness::builder().build_ui_state(
            move |ui, command: &mut Option<crate::tabs::AppCommand>| {
                show_connection_status_banner_ui(ui, &state, "Retry", true);
                *command = None;
            },
            None,
        );

        harness.run();

        assert!(harness.query_by_label("Disconnected").is_some());
        assert!(
            harness.query_by_label("Retry").is_some(),
            "a dropped connection must offer a Retry action"
        );
        assert!(
            harness.query_by_label("Edit connection…").is_none(),
            "the destination is already known-good once connected once, so editing it isn't offered"
        );
        assert!(harness
            .query_by_label("The SSH/SFTP connection could not be established.")
            .is_some());
    }

    #[test]
    fn sort_and_filter_keep_folders_first() {
        let mut pane = SftpPaneState::new(SftpPath::local("/tmp"));
        pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local("/tmp"),
                loaded_at: SystemTime::now(),
                entries: vec![
                    item("zeta.txt", SftpEntryType::File, Some(4)),
                    item("alpha", SftpEntryType::Directory, None),
                    item("beta.txt", SftpEntryType::File, Some(2)),
                ],
            },
            None,
        );
        pane.set_filter("ta".to_owned());
        let entries = pane.visible_entries();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec!["beta.txt", "zeta.txt"]
        );
        pane.clear_filter();
        let entries = pane.visible_entries();
        assert_eq!(
            entries.first().map(|entry| entry.name.as_str()),
            Some("alpha")
        );
    }

    #[test]
    fn visible_entry_snapshots_are_shared_and_invalidated_without_mutating_readers() {
        let mut pane = SftpPaneState::new(SftpPath::local("/fixture"));
        let snapshot = SftpDirectorySnapshot {
            location: SftpLocation::Local,
            path: pane.current_path.clone(),
            loaded_at: SystemTime::UNIX_EPOCH,
            entries: ["zeta.txt", "alpha.txt", "beta.txt"]
                .into_iter()
                .map(|name| item(name, SftpEntryType::File, Some(1)))
                .collect(),
        };
        pane.set_snapshot(snapshot.clone(), None);
        let original = pane.visible_entries();
        assert!(Arc::ptr_eq(&original, &pane.visible_entries()));
        assert_eq!(original[0].name, "alpha.txt");

        pane.set_filter("beta".into());
        let filtered = pane.visible_entries();
        assert!(!Arc::ptr_eq(&original, &filtered));
        assert_eq!(filtered.len(), 1);
        pane.set_filter("beta".into());
        assert!(Arc::ptr_eq(&filtered, &pane.visible_entries()));

        pane.clear_filter();
        pane.set_sort(SftpSortColumn::Name);
        assert_eq!(pane.visible_entries()[0].name, "zeta.txt");
        assert_eq!(original[0].name, "alpha.txt");
        pane.set_snapshot(
            SftpDirectorySnapshot {
                entries: Vec::new(),
                ..snapshot
            },
            None,
        );
        assert!(pane.visible_entries().is_empty());
        assert_eq!(original.len(), 3);
        assert_eq!(filtered[0].name, "beta.txt");
    }

    #[test]
    fn virtualized_pane_keeps_scrolling_selection_and_filtering_on_the_full_listing() {
        let mut tab = test_tab();
        tab.local_pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local("/fixture"),
                loaded_at: SystemTime::UNIX_EPOCH,
                entries: (0..1000)
                    .map(|index| item(&format!("row-{index:05}.txt"), SftpEntryType::File, Some(1)))
                    .collect(),
            },
            None,
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(620.0, 700.0))
            .build_ui_state(
                |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Local),
                tab,
            );
        harness.run();
        harness.get_by_label("Local row-00000.txt");
        assert!(harness.query_by_label("Local row-00500.txt").is_none());
        harness.state_mut().local_pane.scroll_offset = 500.0 * SFTP_TABLE_ROW_HEIGHT;
        harness.run();
        assert!(harness.query_by_label("Local row-00000.txt").is_none());
        harness.get_by_label("Local row-00500.txt").click();
        harness.run();
        let selected = path_key(&SftpPath::local("row-00500.txt"));
        assert!(harness
            .state()
            .local_pane
            .selected_paths
            .contains(&selected));

        let pane = &mut harness.state_mut().local_pane;
        pane.move_cursor(499, true);
        assert_eq!(pane.selected_count(), 500);
        assert_eq!(pane.activate_cursor().unwrap().name, "row-00999.txt");
        assert_eq!(pane.selected_count(), 1);
        pane.scroll_offset = 0.0;
        pane.set_filter("row-00999".into());
        harness.run();
        harness.get_by_label("Local row-00999.txt");
        assert!(harness.query_by_label("Local row-00000.txt").is_none());
        harness.state_mut().local_pane.set_filter("missing".into());
        harness.run();
        harness.get_by_label("No items match \"missing\".");
        harness.get_by_label("Clear filter").click();
        harness.run();
        harness.get_by_label("Local row-00000.txt");
        harness.state_mut().local_pane.loading = true;
        harness.run();
        harness.get_by_label("Loading\u{2026}");
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_start_directory_initial_snapshot_keeps_virtual_root_navigation() {
        for child in ["/child", "/عربي", "/\u{202e}child"] {
            let ctx = egui::Context::default();
            let mut tab = paint_fixture(&ctx, 0);
            let mut snapshot = tab.remote_pane.snapshot.clone().unwrap();
            snapshot.path = SftpPath::remote(child);
            tab.apply_event(WorkerEvent::FilesConnected {
                connection_scope: tab.file_operations.connection.capture(),
                snapshot,
                metadata: SftpPathMetadata {
                    path: SftpPath::remote(child),
                    file_type: SftpEntryType::Directory,
                    size: None,
                    modified_at: None,
                    permissions: None,
                },
                source: host_files::FilesSource::reviewed_delete_fixture(false),
                skipped: 0,
            });
            assert_eq!(tab.remote_pane.current_path, SftpPath::remote(child));
            assert_eq!(tab.remote_pane.path_text, child);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(460.0, 500.0))
                .build_ui_state(
                    |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Remote),
                    tab,
                );
            use egui_kittest::kittest::Queryable;
            harness.run();
            harness.get_by_label(&festerm_sftp::path::display_name(&child[1..]));
            let tab = harness.state_mut();
            let (sender, mut commands) = tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
            tab.command_sender = sender;
            tab.navigate_up(PaneFocus::Remote);
            assert!(
                matches!(commands.try_recv().unwrap(), WorkerCommand::LoadRemote {path, ..} if path == "/")
            );
            assert_eq!(tab.remote_pane.current_path, SftpPath::remote("/"));
            assert_eq!(
                display_breadcrumb_segments(&tab.remote_pane.current_path, Some("/home/example"))
                    [0]
                .path,
                SftpPath::remote("/")
            );
        }
    }

    #[test]
    fn display_root_breadcrumbs_keep_virtual_paths_and_legacy_sftp_labels() {
        let path = SftpPath::remote("/notes/public");
        for label in ["/Users/example", "C:\\Users\\example", "Shared folder"] {
            let segments = display_breadcrumb_segments(&path, Some(label));
            assert_eq!(segments[0].label, label);
            assert_eq!(
                segments
                    .iter()
                    .map(|segment| segment.path.clone())
                    .collect::<Vec<_>>(),
                vec![
                    SftpPath::remote("/"),
                    SftpPath::remote("/notes"),
                    path.clone()
                ]
            );
            assert_eq!(segments[1].label, "notes");
        }
        assert_eq!(display_breadcrumb_segments(&path, None)[0].label, "/");
        let local = SftpPath::local("public-folder");
        let unchanged = breadcrumb_segments(&local);
        let display = display_breadcrumb_segments(&local, Some("ignored"));
        assert_eq!(
            display
                .iter()
                .map(|segment| (&segment.label, &segment.path))
                .collect::<Vec<_>>(),
            unchanged
                .iter()
                .map(|segment| (&segment.label, &segment.path))
                .collect::<Vec<_>>()
        );
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_allowed_locations_render_physical_roots_and_keep_virtual_callbacks() {
        use egui_kittest::kittest::By;
        let context = egui::Context::default();
        let mut tab = paint_fixture(&context, 0);
        tab.launch_target = FileManagerLaunchTarget::HostFiles(HostFilesLaunchTarget {
            label: "public Files".into(),
            profile_id: None,
            account: Some("public-account".into()),
            locator: "owned.use".into(),
        });
        let root = festerm_tunnel_bridge::file_protocol::FileLocation {
            selector: "1234567890abcdef1234567890abcdef".into(),
            label: "/Volumes/عربي".to_owned().try_into().unwrap(),
            available: true,
            mutations_available: false,
        };
        let opaque = root.virtual_root();
        let mut source = host_files::FilesSource::reviewed_delete_fixture(false);
        source.locations = Some(vec![root.clone()]);
        tab.files_source = Some(source);
        tab.files_locations_scope = true;
        tab.remote_pane.current_path = SftpPath::remote(&opaque);
        tab.remote_pane.path_text = opaque.clone();
        tab.host_files_cancel = Some(tokio_util::sync::CancellationToken::new());
        let (sender, mut commands) = tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        tab.command_sender = sender;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(460.0, 500.0))
            .build_ui_state(
                |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Remote),
                tab,
            );
        harness.run();
        harness.get_by_label("/Volumes/عربي");
        assert!(harness.query_by_label(&opaque).is_none());
        harness.get(
            By::new()
                .label("Up Remote folder")
                .predicate(|node| node.is_disabled()),
        );
        assert!(commands.try_recv().is_err());
        harness.state_mut().remote_pane.current_path = SftpPath::remote(format!("{opaque}/notes"));
        harness.run();
        harness.get_by_label("/Volumes/عربي").click();
        harness.run();
        assert!(
            matches!(commands.try_recv().unwrap(),WorkerCommand::LoadRemote {path, ..} if path==opaque)
        );
        let source = harness.state().files_source.as_ref().unwrap();
        assert_eq!(source.visible_path(&format!("{opaque}/notes")), "/notes");
        assert_eq!(
            source.path_from_text(&opaque, "/notes"),
            Some(format!("{opaque}/notes"))
        );
        assert!(source.path_from_text("/", "/notes").is_none());
        harness
            .state_mut()
            .host_files_cancel
            .as_ref()
            .unwrap()
            .cancel();
        harness.run();
        assert!(harness.query_by_label("/Volumes/عربي").is_none());
        assert!(harness.query_by_label(&opaque).is_none());
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_pending_navigation_blocks_new_uploads_and_closes_path_editor() {
        use festerm_tunnel_bridge::file_protocol::FileLocation;
        const ORIGINAL_SELECTOR: &str = "11111111111111111111111111111111";
        const TARGET_SELECTOR: &str = "22222222222222222222222222222222";
        let first = SftpPath::remote(format!("/{ORIGINAL_SELECTOR}"));
        let next = SftpPath::remote(format!("/{TARGET_SELECTOR}"));
        let (mut tab, mut commands) = tab_with_command_receiver();
        tab.launch_target = FileManagerLaunchTarget::HostFiles(HostFilesLaunchTarget {
            label: "Owned Files".into(),
            profile_id: None,
            account: None,
            locator: "owned.use".into(),
        });
        let original_snapshot = SftpDirectorySnapshot {
            location: SftpLocation::Remote,
            path: first.clone(),
            loaded_at: SystemTime::UNIX_EPOCH,
            entries: Vec::new(),
        };
        let original_metadata = SftpPathMetadata {
            path: first.clone(),
            file_type: SftpEntryType::Directory,
            size: None,
            modified_at: None,
            permissions: Some(0o700),
        };
        let mut source = host_files::FilesSource::reviewed_delete_fixture(false);
        source.locations = Some(
            [
                (ORIGINAL_SELECTOR, "/owned/first"),
                (TARGET_SELECTOR, "/owned/next"),
            ]
            .into_iter()
            .map(|(selector, label)| FileLocation {
                selector: selector.into(),
                label: label.to_owned().try_into().unwrap(),
                available: true,
                mutations_available: true,
            })
            .collect(),
        );
        let connection_scope = tab.file_operations.connection.capture();
        tab.apply_event(WorkerEvent::FilesConnected {
            connection_scope: connection_scope.clone(),
            snapshot: original_snapshot.clone(),
            metadata: original_metadata.clone(),
            source,
            skipped: 0,
        });
        let local = item("owned.txt", SftpEntryType::File, Some(4));
        tab.local_pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local("/owned"),
                loaded_at: SystemTime::UNIX_EPOCH,
                entries: vec![local.clone()],
            },
            None,
        );
        tab.local_pane.select_single(&local.path);
        tab.remote_pane
            .directory_metadata
            .as_mut()
            .unwrap()
            .permissions = Some(0o500);
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.queue_transfer(PaneFocus::Local);
        assert!(tab
            .enqueue_external_drop_upload(vec![PathBuf::from("/owned/alias-dropped.txt")])
            .is_err());
        tab.review_file_operation(PaneFocus::Remote, false);
        assert!(!tab.file_operation_open());
        assert!(commands.try_recv().is_err());
        tab.remote_pane.directory_metadata = Some(original_metadata.clone());
        assert!(tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.queue_transfer(PaneFocus::Local);
        let WorkerCommand::Enqueue(requests) = commands.try_recv().unwrap() else {
            panic!("the loaded folder must accept the upload");
        };
        assert_eq!(requests[0].destination, first);
        let transfer_id = festerm_ssh::gallery_transfer_events(false)
            .into_iter()
            .find_map(|event| match event {
                SftpTransferEvent::ItemStarted { transfer_id, .. } => Some(transfer_id),
                _ => None,
            })
            .unwrap();
        tab.apply_event(WorkerEvent::TransferBatchAdmitted {
            transfer_ids: vec![transfer_id],
            requests,
        });

        tab.remote_pane.directory_metadata.as_mut().unwrap().path = next.clone();
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        assert!(tab
            .enqueue_external_drop_upload(vec![PathBuf::from("/owned/mismatched.txt")])
            .is_err());
        tab.remote_pane.directory_metadata = Some(original_metadata.clone());
        tab.remote_pane.stale = true;
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.remote_pane.stale = false;

        tab.refresh_pane(PaneFocus::Remote);
        let WorkerCommand::LoadRemote {
            request_id: refresh_id,
            ..
        } = commands.try_recv().unwrap()
        else {
            panic!("refresh must use the current folder");
        };
        tab.remote_pane.path_text = "/draft".into();
        tab.remote_pane.editing_path = true;
        tab.remote_pane.path_focus_requested = true;
        tab.navigate_to_path(PaneFocus::Remote, next.clone());
        let WorkerCommand::LoadRemote { path, request_id } = commands.try_recv().unwrap() else {
            panic!("location selection must use the virtual folder");
        };
        assert_eq!(SftpPath::remote(path), next);
        assert!(!tab.remote_pane.editing_path);
        assert!(!tab.remote_pane.path_focus_requested);

        tab.apply_event(WorkerEvent::FilesDirectoryLoaded {
            request_id: refresh_id,
            connection_scope,
            snapshot: original_snapshot.clone(),
            metadata: original_metadata.clone(),
            skipped: 0,
        });
        assert!(tab.remote_pane.loading);
        assert_eq!(tab.remote_pane.current_path, next);
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.queue_transfer(PaneFocus::Local);
        assert!(tab
            .enqueue_external_drop_upload(vec![PathBuf::from("/owned/dropped.txt")])
            .is_err());
        assert!(commands.try_recv().is_err());

        fn has_selector(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(text) => {
                    text.galley.job.text.contains(ORIGINAL_SELECTOR)
                        || text.galley.job.text.contains(TARGET_SELECTOR)
                }
                egui::Shape::Vec(shapes) => shapes.iter().any(has_selector),
                _ => false,
            }
        }
        let mut harness = Harness::builder()
            .with_size(egui::vec2(460.0, 500.0))
            .build_ui_state(
                |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Remote),
                tab,
            );
        harness.run();
        assert!(!harness
            .output()
            .shapes
            .iter()
            .any(|clipped| has_selector(&clipped.shape)));

        let tab = harness.state_mut();
        // A stale completion cannot clear the current navigation's loading state.
        let pending_scope = tab.file_operations.connection.capture();
        tab.apply_event(WorkerEvent::FilesDirectoryMissing {
            request_id: request_id.wrapping_add(1),
            connection_scope: pending_scope.clone(),
            details: "missing folder".into(),
        });
        assert!(tab.remote_pane.loading);
        tab.apply_event(WorkerEvent::FilesDirectoryMissing {
            request_id,
            connection_scope: Arc::new(()),
            details: "missing folder from retired connection".into(),
        });
        assert!(tab.remote_pane.loading);
        tab.apply_event(WorkerEvent::FilesDirectoryMissing {
            request_id,
            connection_scope: pending_scope,
            details: format!("Missing /{TARGET_SELECTOR}/large"),
        });
        assert!(matches!(tab.connection_state, SftpConnectionState::Ready));
        assert!(tab.files_source.is_some());
        assert!(tab.remote_pane.stale);
        assert!(!tab.remote_pane.loading);
        assert_eq!(tab.remote_pane.current_path, first);
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        // Drawer Retry submits directly, bypassing selection-based buttons.
        let retry_request = SftpTransferRequest::new(local.path.clone(), first.clone()).unwrap();
        assert!(tab
            .submit_worker_command(WorkerCommand::Enqueue(vec![retry_request.clone()]))
            .is_err());
        tab.queue_transfer(PaneFocus::Local);
        assert!(tab
            .enqueue_external_drop_upload(vec![PathBuf::from("/owned/missing-drop.txt")])
            .is_err());
        assert!(
            commands.try_recv().is_err(),
            "missing folder never auto-retries"
        );
        // Explicit navigation can still request a fresh snapshot; no readiness
        // or mutation grant is restored from the failed result.
        tab.refresh_pane(PaneFocus::Remote);
        let WorkerCommand::LoadRemote {
            path,
            request_id: refresh_id,
        } = commands.try_recv().unwrap()
        else {
            panic!("explicit refresh must use the ordinary navigation queue");
        };
        assert_eq!(path, remote_virtual_path(&first).unwrap());
        assert!(tab.remote_pane.loading);
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.apply_event(WorkerEvent::FilesDirectoryLoaded {
            request_id: refresh_id,
            connection_scope: tab.file_operations.connection.capture(),
            snapshot: original_snapshot.clone(),
            metadata: original_metadata.clone(),
            skipped: 0,
        });
        assert!(!tab.remote_pane.stale);
        assert!(tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.submit_worker_command(WorkerCommand::Enqueue(vec![retry_request.clone()]))
            .unwrap();
        let WorkerCommand::Enqueue(retried) = commands.try_recv().unwrap() else {
            panic!("explicit Retry requires the successful fresh listing");
        };
        assert_eq!(retried, vec![retry_request]);
        tab.remote_pane.pending_request_id = request_id;
        tab.remote_pane.path_text = "/relative".into();
        tab.remote_pane.editing_path = true;
        tab.apply_event(WorkerEvent::FilesDirectoryFailed {
            request_id,
            details: format!("Could not load /{TARGET_SELECTOR}/large"),
        });
        assert!(tab.remote_pane.stale);
        assert!(matches!(
            tab.connection_state,
            SftpConnectionState::Disconnected { .. }
        ));
        assert_eq!(tab.remote_pane.current_path, first);
        assert!(!tab.remote_pane.editing_path);
        assert!(!tab.pane_transfer_action(PaneFocus::Local).enabled);
        tab.queue_transfer(PaneFocus::Local);
        assert!(tab
            .enqueue_external_drop_upload(vec![PathBuf::from("/owned/failed.txt")])
            .is_err());
        assert!(commands.try_recv().is_err());
        assert_eq!(tab.transfer_drawer.items[0].request.destination, first);
        harness.run();
        assert!(!harness
            .output()
            .shapes
            .iter()
            .any(|clipped| has_selector(&clipped.shape)));
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_physical_breadcrumb_uses_virtual_callback_and_disables_root_up() {
        use egui_kittest::kittest::By;
        for root in [
            Some("/Users/example"),
            Some("C:\\Users\\example"),
            Some("/Users/عربي"),
            Some("/Users/\u{202e}example\u{2066}"),
            None,
        ] {
            let context = egui::Context::default();
            let mut tab = paint_fixture(&context, 0);
            tab.launch_target = FileManagerLaunchTarget::HostFiles(HostFilesLaunchTarget {
                label: "public Files".into(),
                profile_id: None,
                account: Some("public-account".into()),
                locator: "owned.use".into(),
            });
            let mut source = host_files::FilesSource::reviewed_delete_fixture(false);
            let identity = source.markdown(None, "/notes.md");
            assert!(identity.is_some());
            source.display_root = root.map(|root| root.to_owned().try_into().unwrap());
            assert_eq!(
                source.markdown(None, "/notes.md"),
                identity,
                "display metadata cannot change source identity"
            );
            if let Some(root) = root {
                assert!(!format!("{source:?}").contains(root));
            }
            tab.files_source = Some(source);
            tab.remote_pane.current_path = SftpPath::remote("/");
            tab.remote_pane.path_text = "/".into();
            let (sender, mut commands) = tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
            tab.command_sender = sender;
            let mut harness = Harness::builder()
                .with_size(egui::vec2(460.0, 500.0))
                .build_ui_state(
                    |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Remote),
                    tab,
                );
            harness.run();
            let label = root
                .map(festerm_sftp::path::display_name)
                .unwrap_or_else(|| "Shared folder".into());
            harness.get_by_label(&label);
            if let Some(raw) = root {
                assert_eq!(
                    harness
                        .state()
                        .files_source
                        .as_ref()
                        .unwrap()
                        .display_root
                        .as_ref()
                        .unwrap()
                        .as_str(),
                    raw
                );
                if label != raw {
                    assert!(harness.query_by_label(raw).is_none());
                }
            }
            harness.get(
                By::new()
                    .label("Up Remote folder")
                    .predicate(|node| node.is_disabled()),
            );
            assert!(commands.try_recv().is_err());
            harness.state_mut().remote_pane.current_path = SftpPath::remote("/notes");
            harness.state_mut().remote_pane.path_text = "/notes".into();
            harness.run();
            harness.get_by_label(&label).click();
            harness.run();
            assert!(
                matches!(commands.try_recv().unwrap(), WorkerCommand::LoadRemote {path, ..} if path == "/")
            );
            assert_eq!(
                harness.state().remote_pane.current_path,
                SftpPath::remote("/")
            );
            assert_eq!(
                harness.state().remote_pane.path_text,
                "/",
                "inline editor stays virtual"
            );
        }
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn desktop_files_cached_root_is_masked_before_poll_when_authority_retires() {
        for cancel in [true, false] {
            let context = egui::Context::default();
            let mut tab = paint_fixture(&context, 0);
            tab.launch_target = FileManagerLaunchTarget::HostFiles(HostFilesLaunchTarget {
                label: "public Files".into(),
                profile_id: None,
                account: Some("public-account".into()),
                locator: "owned.use".into(),
            });
            let mut source = host_files::FilesSource::reviewed_delete_fixture(false);
            source.display_root =
                Some("/Users/public-private-label".to_owned().try_into().unwrap());
            tab.files_source = Some(source);
            tab.remote_pane.current_path = SftpPath::remote("/");
            let token = tokio_util::sync::CancellationToken::new();
            tab.host_files_cancel = Some(token.clone());
            if cancel {
                token.cancel();
            } else {
                tab.file_operations.connection.retire();
            }
            // Render directly, before poll can clear the cached source.
            let mut harness = Harness::builder()
                .with_size(egui::vec2(460.0, 500.0))
                .build_ui_state(
                    |ui, tab: &mut SftpFileManagerTab| tab.show_pane(ui, PaneFocus::Remote),
                    tab,
                );
            harness.run();
            harness.get_by_label("Shared folder");
            assert!(harness
                .query_by_label("/Users/public-private-label")
                .is_none());
            assert!(harness.state().files_source.is_some());
        }
    }

    #[test]
    fn breadcrumb_segments_expose_clickable_ancestors() {
        let remote = breadcrumb_segments(&SftpPath::remote("/srv/releases/2026.09"));
        assert_eq!(
            remote
                .iter()
                .map(|segment| segment.label.as_str())
                .collect::<Vec<_>>(),
            vec!["/", "srv", "releases", "2026.09"]
        );
        assert!(remote.last().is_some_and(|segment| segment.current));
    }

    #[cfg(windows)]
    #[test]
    fn breadcrumb_segments_do_not_duplicate_slash_after_drive_prefix() {
        let local = breadcrumb_segments(&SftpPath::local(r"C:\Users\fes\src\fesTerm"));
        assert_eq!(
            local
                .iter()
                .map(|segment| segment.label.as_str())
                .collect::<Vec<_>>(),
            vec!["C:", "Users", "fes", "src", "fesTerm"]
        );
        assert!(local.last().is_some_and(|segment| segment.current));
    }

    #[test]
    fn arrow_selection_extends_contiguous_range() {
        let mut pane = SftpPaneState::new(SftpPath::local("/tmp"));
        pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local("/tmp"),
                loaded_at: SystemTime::now(),
                entries: vec![
                    item("alpha", SftpEntryType::File, Some(1)),
                    item("beta", SftpEntryType::File, Some(1)),
                    item("gamma", SftpEntryType::File, Some(1)),
                ],
            },
            None,
        );
        pane.select_single(&SftpPath::local("alpha"));
        let _ = pane.move_cursor(1, true);
        assert_eq!(pane.selected_paths.len(), 2);
        assert!(pane
            .selected_paths
            .contains(&path_key(&SftpPath::local("alpha"))));
        assert!(pane
            .selected_paths
            .contains(&path_key(&SftpPath::local("beta"))));
    }

    #[test]
    fn pane_order_preference_swaps_visual_sides_only() {
        let order = SftpPaneOrderPreference::RemoteLeft;
        assert_eq!(order, SftpPaneOrderPreference::RemoteLeft);
        assert_eq!(PaneFocus::Local.label(), "Local");
        assert_eq!(PaneFocus::Remote.label(), "Remote");
    }

    #[test]
    fn transfer_action_requires_selection_connection_and_writable_destination() {
        let mut source = SftpPaneState::new(SftpPath::local("/source"));
        let destination = SftpPaneState::new(SftpPath::remote("/dest"));
        let disabled = transfer_action(
            PaneFocus::Local,
            &source,
            &destination,
            &SftpConnectionState::Ready,
        );
        assert!(!disabled.enabled);
        source
            .selected_paths
            .insert("local:/source/file".to_owned());
        let disconnected = transfer_action(
            PaneFocus::Local,
            &source,
            &destination,
            &SftpConnectionState::Disconnected {
                summary: "down".to_owned(),
                details: "down".to_owned(),
            },
        );
        assert!(!disconnected.enabled);
    }

    #[test]
    fn collision_modal_actions_keep_explicit_item_and_batch_scopes() {
        for download in [false, true] {
            for (label, expected) in [
                (
                    "Replace",
                    Some((SftpCollisionDecision::Replace, SftpCollisionScope::ThisItem)),
                ),
                (
                    "Skip",
                    Some((SftpCollisionDecision::Skip, SftpCollisionScope::ThisItem)),
                ),
                (
                    "Keep Both",
                    Some((
                        SftpCollisionDecision::KeepBoth,
                        SftpCollisionScope::ThisItem,
                    )),
                ),
                (
                    "Skip all",
                    Some((
                        SftpCollisionDecision::Skip,
                        SftpCollisionScope::RemainingConflictsInBatch,
                    )),
                ),
                (
                    "Replace all",
                    Some((
                        SftpCollisionDecision::Replace,
                        SftpCollisionScope::RemainingConflictsInBatch,
                    )),
                ),
                ("Cancel", None),
            ] {
                let metadata = |local| SftpPathMetadata {
                    path: if local {
                        SftpPath::local("owned.txt")
                    } else {
                        SftpPath::remote("/owned.txt")
                    },
                    file_type: SftpEntryType::File,
                    size: Some(12),
                    modified_at: None,
                    permissions: None,
                };
                let source = metadata(!download);
                let destination = metadata(download);
                let mut harness = Harness::builder()
                    .with_size(egui::vec2(700.0, 700.0))
                    .build_ui_state(
                        |ui, outcome: &mut (Option<CollisionChoice>, bool)| {
                            if outcome.0.is_some() || outcome.1 {
                                return;
                            }
                            let (decision, close) = show_collision_modal(
                                ui.ctx(),
                                "owned-collision",
                                &source,
                                &destination,
                                &[
                                    SftpCollisionDecision::Replace,
                                    SftpCollisionDecision::Skip,
                                    SftpCollisionDecision::KeepBoth,
                                ],
                                true,
                            );
                            outcome.0 = decision;
                            outcome.1 = close;
                        },
                        (None, false),
                    );
                harness.run();
                harness.get_by_label(if download {
                    "Source · Remote"
                } else {
                    "Source · Local"
                });
                harness.get_by_label(if download {
                    "Destination · Local"
                } else {
                    "Destination · Remote"
                });
                assert!(harness.get_by_label("Skip").is_focused());
                assert!(harness
                    .query_by_label("Apply this choice to all conflicts in this batch")
                    .is_none());
                harness.get_by_label(label).click();
                harness.run();
                assert_eq!(harness.state().0, expected, "{label}, download={download}");
                assert_eq!(harness.state().1, label == "Cancel");
            }
        }
    }

    #[test]
    fn collision_modal_batch_actions_require_batch_and_allowed_decisions() {
        for (batch, replace) in [(false, true), (true, false)] {
            let source = SftpPathMetadata {
                path: SftpPath::local("owned"),
                file_type: SftpEntryType::Directory,
                size: None,
                modified_at: None,
                permissions: None,
            };
            let destination = SftpPathMetadata {
                path: SftpPath::remote("/owned"),
                ..source.clone()
            };
            let mut allowed = vec![
                SftpCollisionDecision::Skip,
                SftpCollisionDecision::KeepBoth,
                SftpCollisionDecision::MergeFolders,
            ];
            if replace {
                allowed.push(SftpCollisionDecision::Replace);
            }
            let mut harness = Harness::builder()
                .with_size(egui::vec2(700.0, 700.0))
                .build_ui_state(
                    |ui, outcome: &mut (Option<CollisionChoice>, bool)| {
                        if outcome.0.is_some() || outcome.1 {
                            return;
                        }
                        let (decision, close) = show_collision_modal(
                            ui.ctx(),
                            "owned-collision",
                            &source,
                            &destination,
                            &allowed,
                            batch,
                        );
                        outcome.0 = decision;
                        outcome.1 = close;
                    },
                    (None, false),
                );
            harness.run();
            assert_eq!(harness.query_by_label("Skip all").is_some(), batch);
            assert!(harness.query_by_label("Replace all").is_none());
            harness.get_by_label("Merge folders").click();
            harness.run();
            assert_eq!(
                harness.state().0,
                Some((
                    SftpCollisionDecision::MergeFolders,
                    SftpCollisionScope::ThisItem
                ))
            );
        }
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn sftp_collision_modal_preserves_pixels_focus_and_choices_with_shared_painting() {
        use crate::software_background::{
            set_picker_backdrops_enabled, set_picker_frames_enabled, PanelTestProbe,
        };
        use egui_kittest::wgpu::{create_render_state, default_wgpu_setup, WgpuTestRenderer};

        let source = SftpPathMetadata {
            path: SftpPath::local("owned-source.txt"),
            file_type: SftpEntryType::File,
            size: Some(1234),
            modified_at: None,
            permissions: Some(0o600),
        };
        let destination = SftpPathMetadata {
            path: SftpPath::remote("/owned-destination.txt"),
            ..source.clone()
        };
        let allowed = [
            SftpCollisionDecision::Replace,
            SftpCollisionDecision::Skip,
            SftpCollisionDecision::KeepBoth,
        ];
        for scale in [1.0, 2.0] {
            for width in [900.0, 480.0] {
                let state = create_render_state(default_wgpu_setup(), Default::default());
                let probe = std::cell::OnceCell::new();
                let mut harness = Harness::builder()
                    .with_size(egui::vec2(width, 700.0))
                    .with_pixels_per_point(scale)
                    .renderer(WgpuTestRenderer::from_render_state(state.clone()))
                    .build_ui_state(
                        |ui, outcome: &mut (Option<CollisionChoice>, bool)| {
                            if outcome.1 {
                                return;
                            }
                            ui.ctx().all_styles_mut(|style| style.animation_time = 0.0);
                            probe.get_or_init(|| PanelTestProbe::install(ui.ctx(), &state));
                            let (decision, close) = show_collision_modal(
                                ui.ctx(),
                                "owned-collision",
                                &source,
                                &destination,
                                &allowed,
                                true,
                            );
                            outcome.0 = decision.or(outcome.0);
                            outcome.1 |= close;
                        },
                        (None, false),
                    );
                set_picker_backdrops_enabled(&harness.ctx, false);
                set_picker_frames_enabled(&harness.ctx, false);
                harness.run();
                assert!(harness.get_by_label("Skip").is_focused());
                assert!(harness.query_by_label("Merge folders").is_none());
                let before = probe.get().unwrap().paints();
                let ordinary = harness.render().unwrap();
                let ordinary_paints = probe.get().unwrap().paints() - before;
                set_picker_backdrops_enabled(&harness.ctx, true);
                set_picker_frames_enabled(&harness.ctx, true);
                harness.run();
                let before = probe.get().unwrap().paints();
                let optimized = harness.render().unwrap();
                assert_eq!(ordinary, optimized, "width={width}, scale={scale}");
                assert!(harness.get_by_label("Skip").is_focused());
                assert_eq!(
                    probe.get().unwrap().paints() - before,
                    ordinary_paints + if width == 900.0 { 2 } else { 1 },
                    "width={width}, scale={scale}"
                );
                harness.get_by_label("Cancel").click();
                harness.run();
                assert!(harness.state().1);
                assert!(
                    harness.state().0.is_none(),
                    "Cancel must never choose Replace"
                );
                for (label, expected) in [
                    ("Replace", SftpCollisionDecision::Replace),
                    ("Skip", SftpCollisionDecision::Skip),
                    ("Keep Both", SftpCollisionDecision::KeepBoth),
                ] {
                    *harness.state_mut() = (None, false);
                    harness.run();
                    harness.get_by_label(label).click();
                    harness.run();
                    assert_eq!(
                        harness.state().0,
                        Some((expected, SftpCollisionScope::ThisItem))
                    );
                }
                *harness.state_mut() = (None, false);
                harness.run();
                harness.key_press(Key::Escape);
                harness.run();
                assert!(harness.state().1);
                assert!(harness.state().0.is_none());
            }
        }
    }

    #[test]
    fn keyboard_shortcut_mapping_matches_expected_commands() {
        let modifiers = egui::Modifiers {
            alt: false,
            ctrl: false,
            shift: false,
            mac_cmd: false,
            command: true,
        };
        assert!(keyboard_shortcut_matches(
            SftpShortcut::CopySelection,
            modifiers,
            Key::Enter
        ));
        assert!(keyboard_shortcut_matches(
            SftpShortcut::FocusPath,
            modifiers,
            Key::L
        ));
        assert!(keyboard_shortcut_matches(
            SftpShortcut::FocusFilter,
            modifiers,
            Key::F
        ));
    }

    #[test]
    fn visual_spec_matches_mockup_metrics() {
        assert_eq!(SFTP_VISUAL_SPEC.pane_header_height, 35.0);
        assert_eq!(SFTP_VISUAL_SPEC.pane_toolbar_height, 39.0);
        assert_eq!(SFTP_VISUAL_SPEC.pane_filter_row_height, 37.0);
        assert_eq!(SFTP_VISUAL_SPEC.pane_footer_height, 26.0);
        assert_eq!(SFTP_VISUAL_SPEC.toolbar_button_size, 28.0);
        assert_eq!(SFTP_VISUAL_SPEC.breadcrumb_height, 28.0);
        assert_eq!(SFTP_VISUAL_SPEC.filter_field_height, 26.0);
        assert_eq!(SFTP_VISUAL_SPEC.table_header_height, 27.0);
        assert_eq!(SFTP_VISUAL_SPEC.table_row_height, 31.0);
        assert_eq!(SFTP_VISUAL_SPEC.transfer_rail_width, 76.0);
        assert_eq!(SFTP_VISUAL_SPEC.transfer_button_width, 54.0);
        assert_eq!(SFTP_VISUAL_SPEC.transfer_button_height, 57.0);
    }

    #[test]
    fn typography_uses_monospace_for_paths_and_metadata() {
        for role in [
            SftpTextRole::PaneMeta,
            SftpTextRole::Breadcrumb,
            SftpTextRole::TableMetadata,
            SftpTextRole::DialogMeta,
        ] {
            assert_eq!(font_for_text_role(role).family, FontFamily::Monospace);
        }
        for role in [
            SftpTextRole::PaneLabel,
            SftpTextRole::Filter,
            SftpTextRole::TableBody,
            SftpTextRole::DialogBody,
        ] {
            assert_eq!(font_for_text_role(role).family, FontFamily::Proportional);
        }
    }

    #[test]
    fn toolbar_and_transfer_controls_keep_mockup_sizing() {
        let mut harness = Harness::builder().build_ui_state(
            move |ui, command: &mut Option<()>| {
                let _ = toolbar_icon_button(ui, SftpGlyph::Back, "Back Local folder");
                let _ = transfer_button(
                    ui,
                    SftpGlyph::TransferToRemote,
                    "Upload\nto Remote",
                    "Upload to Remote",
                    true,
                );
                *command = None;
            },
            None,
        );

        harness.run();

        let toolbar = harness.get_by_label("Back Local folder").rect();
        assert_eq!(toolbar.width(), 28.0);
        assert_eq!(toolbar.height(), 28.0);

        let transfer = harness.get_by_label("Upload to Remote").rect();
        assert_eq!(transfer.width(), 54.0);
        assert_eq!(transfer.height(), 57.0);
    }

    #[test]
    fn split_view_min_width_matches_two_panes_and_rail() {
        // fesTerm's default application window (80 columns at the approximate
        // monospace cell metrics used in `main.rs`) must be wide enough to
        // show the split-pane SFTP layout without requiring the user to
        // manually resize the window first. This is deliberately the raw
        // default window width with no margin subtracted: the SFTP tab's
        // render path (`FesTermApp::ui` -> `chrome::show` -> `tab.show`)
        // passes the egui `Ui` straight through with no intervening
        // `CentralPanel`/`Frame` inner margin, so no such margin exists to
        // subtract here. `SFTP_SPLIT_VIEW_MIN_WIDTH` itself is derived from
        // (not independent of) `SFTP_PANE_MIN_WIDTH`/`SFTP_TRANSFER_RAIL_WIDTH`/
        // `SFTP_SECTION_GAP`, so this assertion is what actually guards
        // against the split-pane layout becoming unreachable again at
        // fesTerm's default window size (see issue #121, which this
        // threshold was previously too large to satisfy).
        //
        // Both sides are compile-time constants, so this is enforced as a
        // `const` assertion: a future edit that pushes the threshold past
        // the default window width fails the build itself, not just this
        // test.
        const APPROX_DEFAULT_WINDOW_WIDTH: f32 = 80.0 * 9.0 + 16.0 * 2.0;
        const _: () = assert!(APPROX_DEFAULT_WINDOW_WIDTH >= SFTP_SPLIT_VIEW_MIN_WIDTH);
    }

    #[test]
    fn table_columns_follow_mockup_proportions() {
        let columns = sftp_table_columns(1000.0);
        assert_eq!(columns, [530.0, 150.0, 220.0, 100.0]);
    }

    #[test]
    fn narrow_table_columns_keep_metadata_legible() {
        let columns = sftp_table_columns(372.0);
        assert_eq!(columns[1], SFTP_SIZE_COLUMN_MIN_WIDTH);
        assert_eq!(columns[2], SFTP_MODIFIED_COLUMN_MIN_WIDTH);
        assert_eq!(columns[3], SFTP_TYPE_COLUMN_MIN_WIDTH);
        assert!(columns[0] >= SFTP_NAME_COLUMN_MIN_WIDTH);
        assert!((columns.iter().sum::<f32>() - 372.0).abs() < 0.01);
    }

    #[test]
    fn table_columns_never_exceed_available_width() {
        for width in [0.0, 40.0, 120.0, 361.0, 362.0, 800.0, 1600.0] {
            let columns = sftp_table_columns(width);
            let total = columns.iter().sum::<f32>();
            assert!(
                total <= width + 0.01,
                "columns {columns:?} overflow width {width}"
            );
        }
    }

    #[test]
    fn toolbar_and_filter_rows_share_horizontal_padding() {
        // Their boxes stack directly on top of each other, so unequal padding
        // reads as a misaligned right edge.
        assert_eq!(SFTP_TOOLBAR_PADDING, SFTP_FILTER_ROW_PADDING);
    }

    fn remote_item(name: &str, path: &str, file_type: SftpEntryType) -> SftpDirectoryItem {
        SftpDirectoryItem {
            name: name.to_owned(),
            path: SftpPath::remote(path),
            file_type,
            size: Some(1),
            modified_at: None,
            permissions: None,
        }
    }

    #[test]
    fn is_markdown_file_recognizes_md_and_markdown_extensions_case_insensitively() {
        assert!(is_markdown_file(&item(
            "README.md",
            SftpEntryType::File,
            Some(1)
        )));
        assert!(is_markdown_file(&item(
            "NOTES.MARKDOWN",
            SftpEntryType::File,
            Some(1)
        )));
        assert!(is_markdown_file(&remote_item(
            "guide.md",
            "/srv/docs/guide.md",
            SftpEntryType::File
        )));
        assert!(!is_markdown_file(&item(
            "README.txt",
            SftpEntryType::File,
            Some(1)
        )));
        assert!(!is_markdown_file(&item(
            "docs",
            SftpEntryType::Directory,
            None
        )));
    }

    fn test_launch_target(profile_id: Option<&str>) -> SftpFileManagerLaunchTarget {
        SftpFileManagerLaunchTarget {
            label: "production".to_owned(),
            username: "deploy".to_owned(),
            host: "sftp.example.test".to_owned(),
            port: 22,
            profile_id: profile_id.map(str::to_owned),
            stored_credential_kind: None,
            known_host_persisted: true,
            local_bind_policy: LocalBindPolicy::Automatic,
        }
    }

    #[test]
    fn build_remote_markdown_source_pins_host_port_and_verified_fingerprint() {
        let target = test_launch_target(None);
        let source = build_remote_markdown_source(&target, "SHA256:abc123", "/srv/docs/guide.md")
            .expect("valid launch target and fingerprint produce a source");
        assert_eq!(source.host(), "sftp.example.test");
        assert_eq!(source.port(), 22);
        assert_eq!(source.verified_host_key_fingerprint(), "SHA256:abc123");
        assert_eq!(source.remote_path(), "/srv/docs/guide.md");
    }

    #[test]
    fn build_remote_markdown_source_uses_profile_owner_when_a_profile_is_saved() {
        let target = test_launch_target(Some("production"));
        let source = build_remote_markdown_source(&target, "SHA256:abc123", "/etc/motd")
            .expect("valid launch target and fingerprint produce a source");
        assert_eq!(
            source.owner(),
            &RemoteSourceOwner::username_and_profile("deploy", "production")
                .expect("valid owner fields")
        );
    }

    #[test]
    fn build_remote_markdown_source_uses_username_owner_without_a_saved_profile() {
        let target = test_launch_target(None);
        let source = build_remote_markdown_source(&target, "SHA256:abc123", "/etc/motd")
            .expect("valid launch target and fingerprint produce a source");
        assert_eq!(
            source.owner(),
            &RemoteSourceOwner::username("deploy").expect("valid owner fields")
        );
    }

    #[test]
    fn remote_directory_loaded_refreshes_the_cached_verified_fingerprint() {
        let mut tab = test_tab();
        tab.verified_host_key_fingerprint = Some("SHA256:original".to_owned());
        tab.apply_event(WorkerEvent::RemoteDirectoryLoaded {
            connection_scope: tab.file_operations.connection.capture(),
            snapshot: SftpDirectorySnapshot {
                location: SftpLocation::Remote,
                path: SftpPath::remote("/"),
                loaded_at: SystemTime::now(),
                entries: Vec::new(),
            },
            metadata: None,
            // Simulates a mid-session host-key rotation: a transparent
            // reconnect approved a new key, and the fingerprint that comes
            // back with the next directory load reflects it.
            verified_host_key_fingerprint: "SHA256:rotated".to_owned(),
        });
        assert_eq!(
            tab.verified_host_key_fingerprint.as_deref(),
            Some("SHA256:rotated"),
            "a later RemoteDirectoryLoaded must update the cached fingerprint, \
             not just the one-time Connected event (issue #135)"
        );
    }

    #[test]
    fn markdown_snapshot_loaded_refreshes_the_cached_verified_fingerprint() {
        let mut tab = test_tab();
        tab.verified_host_key_fingerprint = Some("SHA256:original".to_owned());
        tab.pending_markdown_request = Some(PendingMarkdownRequest {
            request_id: 7,
            path: "/srv/docs/guide.md".to_owned(),
        });
        tab.apply_event(WorkerEvent::MarkdownSnapshotLoaded {
            request_id: 7,
            path: "/srv/docs/guide.md".to_owned(),
            content: b"# Guide".to_vec(),
            verified_host_key_fingerprint: "SHA256:rotated".to_owned(),
        });
        assert_eq!(
            tab.verified_host_key_fingerprint.as_deref(),
            Some("SHA256:rotated"),
            "a Markdown snapshot fetched after a reconnect must refresh the \
             cached fingerprint used to pin RemoteMarkdownSource (issue #135)"
        );
        // The refreshed fingerprint is what gets pinned into the resulting
        // RemoteMarkdownSource for this open, not the stale one.
        let opened = tab
            .pending_markdown_open
            .as_ref()
            .expect("a successful snapshot with a cached fingerprint opens the file");
        assert_eq!(
            opened.source.verified_host_key_fingerprint(),
            "SHA256:rotated"
        );
    }

    #[test]
    fn file_type_labels_and_icons_follow_entry_semantics() {
        let folder = item("release", SftpEntryType::Directory, None);
        assert_eq!(item_type_label(&folder), "Folder");
        assert_eq!(item_glyph(&folder), SftpGlyph::Folder);

        let archive = item("festerm.tar.gz", SftpEntryType::File, Some(1));
        assert_eq!(item_type_label(&archive), "Archive");
        assert_eq!(item_glyph(&archive), SftpGlyph::Archive);

        let code = item("README.md", SftpEntryType::File, Some(1));
        assert_eq!(item_type_label(&code), "Text/Code");
        assert_eq!(item_glyph(&code), SftpGlyph::Code);
    }

    #[test]
    fn collision_decisions_keep_skip_between_replace_and_keep_both() {
        assert_eq!(
            collision_decision_order(),
            [
                SftpCollisionDecision::Replace,
                SftpCollisionDecision::Skip,
                SftpCollisionDecision::KeepBoth,
                SftpCollisionDecision::MergeFolders,
            ]
        );
    }

    /// Polls `picker` until its pane finishes loading (or a bounded number
    /// of attempts elapses), since directory listing happens on a spawned
    /// background thread.
    fn wait_for_picker_load(picker: &mut MarkdownFilePicker) {
        for _ in 0..200 {
            picker.poll();
            if !picker.pane.loading {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("markdown file picker did not finish loading in time");
    }

    fn paused_picker(start_dir: PathBuf) -> MarkdownFilePicker {
        MarkdownFilePicker::with_local_loader(
            start_dir,
            egui::Context::default(),
            LocalDirectoryLoader::paused_for_test(),
        )
    }

    // Path resolution can enqueue one directory listing. Run both tasks through
    // the real event channel without depending on background-thread scheduling.
    fn finish_paused_picker_load(picker: &mut MarkdownFilePicker) {
        for _ in 0..2 {
            picker.poll();
            if !picker.pane.loading {
                return;
            }
            picker.local_loader.run_pending_for_test();
        }
        picker.poll();
        assert!(
            !picker.pane.loading,
            "path resolution and its directory listing must finish the load"
        );
    }

    #[test]
    fn virtualized_open_picker_reaches_the_final_row_and_activates_its_selection() {
        let directory = tempfile::tempdir().unwrap();
        let mut picker =
            MarkdownFilePicker::new(directory.path().to_path_buf(), egui::Context::default());
        wait_for_picker_load(&mut picker);
        picker.pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local(directory.path()),
                loaded_at: SystemTime::UNIX_EPOCH,
                entries: (0..1000)
                    .map(|index| {
                        let name = format!("row-{index:05}.txt");
                        SftpDirectoryItem {
                            path: SftpPath::local(directory.path().join(&name)),
                            ..item(&name, SftpEntryType::File, Some(1))
                        }
                    })
                    .collect(),
            },
            None,
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 650.0))
            .build_ui_state(
                |ui, (picker, outcome): &mut (MarkdownFilePicker, MarkdownPickerOutcome)| {
                    let current = picker.ui(ui);
                    if !matches!(current, MarkdownPickerOutcome::Pending) {
                        *outcome = current;
                    }
                },
                (picker, MarkdownPickerOutcome::Pending),
            );
        harness.run();
        harness.get_by_label("row-00000.txt");
        assert!(harness.query_by_label("row-00999.txt").is_none());
        harness.state_mut().0.pane.scroll_offset = 100_000.0;
        harness.run_steps(2);
        let last_row = harness.get_by_label("row-00999.txt").rect();
        assert!(
            last_row.top() > 0.0 && last_row.bottom() < 650.0,
            "{last_row:?}"
        );
        harness.get_by_label("row-00999.txt").click();
        harness.run();
        assert!(harness.query_by_label("row-00000.txt").is_none());
        assert_eq!(
            harness.state().0.pane.selected_paths,
            BTreeSet::from([path_key(&SftpPath::local(
                directory.path().join("row-00999.txt")
            ))]),
        );
        harness.key_press(Key::Enter);
        harness.run();
        assert!(matches!(
            &harness.state().1,
            MarkdownPickerOutcome::Open(path) if path == &directory.path().join("row-00999.txt")
        ));
    }

    #[test]
    fn markdown_file_picker_loads_its_starting_directory_and_identifies_markdown_files() {
        let dir = std::env::temp_dir().join(format!(
            "festerm-markdown-picker-load-{}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("subdir")).expect("temp directories should be creatable");
        fs::write(dir.join("readme.md"), b"# Title\n").expect("markdown file should be writable");
        fs::write(dir.join("notes.txt"), b"plain text\n").expect("text file should be writable");

        let mut picker = MarkdownFilePicker::new(dir.clone(), egui::Context::default());
        wait_for_picker_load(&mut picker);

        let entries = picker.pane.visible_entries().to_vec();
        let readme = entries
            .iter()
            .find(|item| item.name == "readme.md")
            .expect("readme.md should be listed")
            .clone();
        assert!(is_markdown_file(&readme));
        let notes = entries
            .iter()
            .find(|item| item.name == "notes.txt")
            .expect("notes.txt should be listed")
            .clone();
        assert!(!is_markdown_file(&notes));
        assert!(
            is_openable_text_file(&notes),
            "a .txt file is something the editor can open"
        );
        let subdir = entries
            .iter()
            .find(|item| item.name == "subdir")
            .expect("subdir should be listed")
            .clone();

        // Picking the markdown file reports it as the open outcome...
        match picker.open_item(&readme) {
            MarkdownPickerOutcome::Open(path) => assert_eq!(path, dir.join("readme.md")),
            _ => panic!("expected picking a Markdown file to report MarkdownPickerOutcome::Open"),
        }

        // ...and so is a plain text file, which the caller opens in the
        // editor rather than in a viewer with nothing to render...
        match picker.open_item(&notes) {
            MarkdownPickerOutcome::Open(path) => assert_eq!(path, dir.join("notes.txt")),
            _ => panic!("expected picking a text file to report MarkdownPickerOutcome::Open"),
        }
        // ...and a directory navigates into it instead of picking a file.
        assert!(matches!(
            picker.open_item(&subdir),
            MarkdownPickerOutcome::Pending
        ));
        wait_for_picker_load(&mut picker);
        assert_eq!(
            picker.pane.current_path,
            SftpPath::local(dir.join("subdir"))
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn local_directory_loader_coalesces_navigation_to_the_newest_pending_path() {
        let loader = LocalDirectoryLoader::paused_for_test();
        for path in ["/first", "/second", "/newest"] {
            loader.schedule(LocalDirectoryLoadRequest {
                path: SftpPath::local(path),
                complete: Box::new(|_| {}),
            });
        }

        assert_eq!(
            loader.pending_path_for_test(),
            Some(SftpPath::local("/newest"))
        );
    }

    #[test]
    fn directory_scroll_history_resets_new_entries_and_keeps_the_filter() {
        let root = SftpPath::local("/root");
        let child = SftpPath::local("/root/child");
        let mut pane = SftpPaneState::new(root);
        pane.set_filter("release".to_owned());
        pane.update_scroll_offset(144.0);

        pane.push_history(child);

        assert_eq!(pane.scroll_offset, 0.0);
        assert_eq!(pane.filter, "release");
    }

    #[test]
    fn directory_scroll_history_restores_direct_parent_and_discards_reentry() {
        let root = SftpPath::local("/root");
        let child = SftpPath::local("/root/child");
        let mut pane = SftpPaneState::new(root.clone());
        pane.update_scroll_offset(144.0);
        pane.push_history(child.clone());
        pane.update_scroll_offset(72.0);

        assert_eq!(pane.pop_history(), Some(root));
        assert_eq!(pane.scroll_offset, 144.0);

        pane.push_history(child);
        assert_eq!(pane.scroll_offset, 0.0);
        assert_eq!(pane.history.len(), 2);
    }

    #[test]
    fn directory_scroll_history_discards_every_skipped_descendant() {
        let root = SftpPath::local("/root");
        let intermediate = SftpPath::local("/root/intermediate");
        let child = SftpPath::local("/root/intermediate/child");
        let mut pane = SftpPaneState::new(root.clone());
        pane.update_scroll_offset(18.0);
        pane.push_history(intermediate.clone());
        pane.update_scroll_offset(96.0);
        pane.push_history(child);

        assert_eq!(pane.restore_history_path(&root), Some(root));
        assert_eq!(pane.scroll_offset, 18.0);
        assert_eq!(pane.history, vec![SftpPath::local("/root")]);

        pane.push_history(intermediate);
        assert_eq!(pane.scroll_offset, 0.0);
    }

    #[test]
    fn bounded_transfer_rejection_is_exposed_without_disconnect() {
        let mut tab = test_tab();
        tab.connection_state = SftpConnectionState::Ready;

        tab.apply_event(WorkerEvent::TransferCommandFailed {
            action: "queue the transfer",
            details: "SFTP transfer queue is saturated".to_owned(),
        });

        assert!(matches!(tab.connection_state, SftpConnectionState::Ready));
        assert_eq!(
            tab.operation_error,
            Some((
                "Could not queue the transfer.".to_owned(),
                "SFTP transfer queue is saturated".to_owned(),
            ))
        );
    }

    #[test]
    fn markdown_file_picker_navigation_moves_up_home_and_back() {
        let dir = std::env::temp_dir().join(format!(
            "festerm-markdown-picker-nav-{}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("child")).expect("temp directories should be creatable");

        let mut picker = MarkdownFilePicker::new(dir.join("child"), egui::Context::default());
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.pane.current_path, SftpPath::local(dir.join("child")));

        picker.navigate_up();
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.pane.current_path, SftpPath::local(dir.clone()));

        picker.navigate_home();
        wait_for_picker_load(&mut picker);
        assert_eq!(
            picker.pane.current_path,
            SftpPath::local(local_home_directory())
        );

        picker.navigate_back();
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.pane.current_path, SftpPath::local(dir.clone()));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn markdown_file_picker_resolves_literal_paths_against_its_directory() {
        let directory = std::env::temp_dir().join("picker base");
        let home = std::env::temp_dir().join("picker home");
        for text in [
            "notes.txt",
            "./notes.txt",
            "../notes.txt",
            " spaced name .txt",
        ] {
            assert_eq!(
                resolve_picker_path(text, &directory, &home).unwrap(),
                directory.join(text)
            );
        }
        assert_eq!(
            resolve_picker_path("'two words.txt'", &directory, &home).unwrap(),
            directory.join("two words.txt")
        );
        assert_eq!(
            resolve_picker_path("\"日本語.md\"", &directory, &home).unwrap(),
            directory.join("日本語.md")
        );
        assert_eq!(resolve_picker_path("~", &directory, &home).unwrap(), home);
        assert_eq!(
            resolve_picker_path("~/notes.txt", &directory, &home).unwrap(),
            home.join("notes.txt")
        );
        let absolute = directory.join("absolute.txt");
        assert_eq!(
            resolve_picker_path(absolute.to_str().unwrap(), &home, &home).unwrap(),
            absolute
        );
        for invalid in ["", "''", "~someone/notes.txt", "a\nb", "a\0b"] {
            assert!(
                resolve_picker_path(invalid, &directory, &home).is_err(),
                "{invalid:?}"
            );
        }
        // Shell syntax is literal filename text, never evaluated.
        assert_eq!(
            resolve_picker_path("$(pwd).txt", &directory, &home).unwrap(),
            directory.join("$(pwd).txt")
        );
        #[cfg(windows)]
        {
            for invalid in ["C:notes.txt", "\\notes.txt"] {
                assert!(resolve_picker_path(invalid, &directory, &home).is_err());
            }
            for absolute in [r"C:\notes.txt", r"\\server\share\notes.txt"] {
                assert_eq!(
                    resolve_picker_path(absolute, &directory, &home).unwrap(),
                    PathBuf::from(absolute)
                );
            }
        }
    }

    #[test]
    fn markdown_file_picker_typed_paths_open_files_navigate_folders_and_preserve_errors() {
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path();
        fs::create_dir_all(dir.join("child")).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        fs::write(dir.join("child/two words.txt"), b"hello").unwrap();
        let mut picker = paused_picker(dir.clone());
        finish_paused_picker_load(&mut picker);
        picker.entered_path = "child".to_owned();
        picker.submit_path();
        assert!(picker.resolving_path);
        assert!(picker.pane.loading);
        picker.local_loader.run_pending_for_test();
        assert_eq!(picker.current_directory(), Some(dir.clone()));
        picker.poll();
        assert!(!picker.resolving_path);
        assert!(
            picker.pane.loading,
            "resolving a directory must still wait for its listing"
        );
        assert_eq!(
            picker.local_loader.pending_path_for_test(),
            Some(SftpPath::local(dir.join("child")))
        );
        finish_paused_picker_load(&mut picker);
        assert_eq!(picker.current_directory(), Some(dir.join("child")));
        picker.entered_path = "\"two words.txt\"".to_owned();
        picker.submit_path();
        finish_paused_picker_load(&mut picker);
        assert_eq!(
            picker.pending_file.take(),
            Some(dir.join("child/two words.txt"))
        );
        picker.entered_path = dir.join("child/two words.txt").display().to_string();
        picker.submit_path();
        finish_paused_picker_load(&mut picker);
        assert_eq!(
            picker.pending_file.take(),
            Some(dir.join("child/two words.txt"))
        );
        picker.entered_path = "missing.txt".to_owned();
        picker.submit_path();
        finish_paused_picker_load(&mut picker);
        assert_eq!(picker.entered_path, "missing.txt");
        assert!(picker.pane.error.is_some());
        assert!(picker.pane.details.is_some());
        assert!(picker.pending_file.is_none());
        picker.entered_path = "../child/..".to_owned();
        picker.submit_path();
        finish_paused_picker_load(&mut picker);
        assert_eq!(picker.current_directory(), Some(dir.clone()));
        assert!(picker
            .current_directory()
            .unwrap()
            .components()
            .all(|part| !matches!(
                part,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )));
        drop(picker);
    }

    #[test]
    fn markdown_file_picker_stale_path_results_cannot_open_after_edit_or_navigation() {
        let fixture = tempfile::tempdir().unwrap();
        let mut picker = paused_picker(fixture.path().to_path_buf());
        finish_paused_picker_load(&mut picker);
        picker.entered_path = "old.txt".to_owned();
        picker.submit_path();
        let stale = picker.pane.pending_request_id;
        picker.entered_path = "new.txt".to_owned();
        picker.cancel_path_request();
        picker
            .event_sender
            .send(MarkdownPickerEvent::PathResolved {
                request_id: stale,
                result: Ok((fixture.path().join("old.txt"), false)),
            })
            .unwrap();
        picker.poll();
        assert!(picker.pending_file.is_none());
        picker.submit_path();
        let stale = picker.pane.pending_request_id;
        picker.navigate_home();
        picker
            .event_sender
            .send(MarkdownPickerEvent::PathResolved {
                request_id: stale,
                result: Ok((fixture.path().join("new.txt"), false)),
            })
            .unwrap();
        picker.poll();
        assert!(picker.pending_file.is_none());
        picker.entered_path = "invalid\npath".to_owned();
        picker.submit_path();
        assert!(picker.pane.error.is_some());
        assert!(picker.pending_file.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn markdown_file_picker_parent_navigation_follows_the_symlink_target() {
        let dir =
            std::env::temp_dir().join(format!("festerm-picker-symlink-{}", std::process::id()));
        fs::create_dir_all(dir.join("target/child")).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        std::os::unix::fs::symlink(dir.join("target/child"), dir.join("alias")).unwrap();
        let mut picker = MarkdownFilePicker::new(dir.clone(), egui::Context::default());
        wait_for_picker_load(&mut picker);
        picker.entered_path = "alias/..".to_owned();
        picker.submit_path();
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.current_directory(), Some(dir.join("target")));
        assert_eq!(
            breadcrumb_segments(&picker.pane.current_path)
                .last()
                .unwrap()
                .label,
            "target"
        );
        drop(picker);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn markdown_file_picker_path_focus_shortcut_and_cancel_own_pending_results() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("existing.txt"), b"fixture").unwrap();
        let mut picker =
            MarkdownFilePicker::new(directory.path().to_path_buf(), egui::Context::default());
        wait_for_picker_load(&mut picker);
        assert!(picker.pane.error.is_none());
        picker.pane.set_error(
            "A previous lookup failed.".to_owned(),
            "Controlled fixture detail.".to_owned(),
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 650.0))
            .build_ui_state(
                |ui, (picker, outcomes): &mut (MarkdownFilePicker, Vec<MarkdownPickerOutcome>)| {
                    let outcome = picker.ui(ui);
                    if !matches!(outcome, MarkdownPickerOutcome::Pending) {
                        outcomes.push(outcome);
                    }
                },
                (picker, Vec::new()),
            );
        harness.run();
        harness.event(egui::Event::Key {
            key: Key::L,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
        harness.run();
        harness.event(egui::Event::Paste("focused.txt".to_owned()));
        harness.run();
        assert_eq!(harness.state().0.entered_path, "focused.txt");
        harness.state_mut().0.local_loader = LocalDirectoryLoader::paused_for_test();
        harness.state_mut().0.submit_path();
        let request_id = harness.state().0.pane.pending_request_id;
        // Submitting clears the prior error rows and moves the footer.
        harness.run();
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(matches!(
            harness.state().1.as_slice(),
            [MarkdownPickerOutcome::Cancelled]
        ));
        harness
            .state()
            .0
            .event_sender
            .send(MarkdownPickerEvent::PathResolved {
                request_id,
                result: Ok((directory.path().join("must-not-open.txt"), false)),
            })
            .unwrap();
        harness.state_mut().0.poll();
        assert!(harness.state().0.pending_file.is_none());
    }

    #[test]
    fn markdown_file_picker_path_paste_and_enter_do_not_activate_the_selected_row() {
        let dir = std::env::temp_dir().join(format!("festerm-picker-paste-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("selected.txt"), b"selected").unwrap();
        fs::write(dir.join("pasted.txt"), b"pasted").unwrap();
        let mut picker = MarkdownFilePicker::new(dir.clone(), egui::Context::default());
        wait_for_picker_load(&mut picker);
        picker
            .pane
            .select_single(&SftpPath::local(dir.join("selected.txt")));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 650.0))
            .build_ui_state(
            |ui, (picker, opened, leaked_enter): &mut (MarkdownFilePicker, Vec<PathBuf>, bool)| {
                picker.poll();
                if let MarkdownPickerOutcome::Open(path) = picker.ui(ui) {
                    opened.push(path);
                }
                *leaked_enter = ui.input(|input| input.key_pressed(Key::Enter));
            },
            (picker, Vec::new(), false),
        );
        harness.run();
        harness.get_by_label("File or folder path").click();
        harness.event(egui::Event::Paste("pasted.txt".to_owned()));
        harness.run();
        assert_eq!(harness.state().0.entered_path, "pasted.txt");
        harness.key_press(Key::Enter);
        harness.run();
        assert!(
            !harness.state().2,
            "Enter must be consumed by the path field"
        );
        for _ in 0..200 {
            harness.run();
            if !harness.state().1.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(harness.state().1, vec![dir.join("pasted.txt")]);
        harness.run();
        assert_eq!(harness.state().1.len(), 1);
        drop(harness);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Home has to be a real directory on every platform. Windows sets
    /// `USERPROFILE` and not `HOME`, so consulting only `HOME` (as this did)
    /// sent every Home navigation to the filesystem root.
    #[test]
    fn local_home_directory_resolves_to_a_real_directory() {
        let home = local_home_directory();
        assert!(
            home.is_dir(),
            "home directory should exist on this platform: {home:?}"
        );
        assert_ne!(home, PathBuf::from(std::path::MAIN_SEPARATOR_STR));
    }

    /// The picker exposes where it is browsing so the next picker can resume
    /// there instead of starting over at Home.
    #[test]
    fn markdown_file_picker_reports_the_directory_it_is_browsing() {
        let dir = std::env::temp_dir().join(format!(
            "festerm-markdown-picker-dir-{}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("child")).expect("temp directories should be creatable");

        let mut picker = MarkdownFilePicker::new(dir.join("child"), egui::Context::default());
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.current_directory(), Some(dir.join("child")));

        picker.navigate_up();
        wait_for_picker_load(&mut picker);
        assert_eq!(picker.current_directory(), Some(dir.clone()));

        fs::remove_dir_all(&dir).ok();
    }

    /// The filter row's glyph and hint text used to sit against the top of
    /// the field, with all the slack dumped below them. `ui.horizontal`
    /// centres children against *each other* -- the row is only as tall as
    /// its tallest widget -- and the field's `set_min_height` then grew the
    /// box underneath the finished row.
    #[test]
    fn the_filter_field_centres_its_contents_in_the_box() {
        let mut filter = String::new();
        let mut harness = Harness::builder().build_ui_state(
            move |ui, state: &mut Option<(f32, f32)>| {
                let top = ui.cursor().top();
                let response = show_filter_field(ui, &mut filter, PaneFocus::Local, 240.0);
                *state = Some((top, response.rect.center().y));
            },
            None,
        );
        harness.run();

        let (top, text_center) = harness.state().expect("the filter field renders");
        let field_center = top + SFTP_FILTER_FIELD_HEIGHT / 2.0;
        assert!(
            (text_center - field_center).abs() <= 1.0,
            "the filter text is centred on {text_center}, but the field's \
             centre line is {field_center}"
        );
    }

    /// `sftp_table_columns` divides up exactly the width it is given, so any
    /// inter-cell spacing makes the table wider than the filter field and
    /// breadcrumbs above it. The SFTP pane zeroes spacing for this reason;
    /// the Markdown picker did not, and its table overhung the dialog.
    #[test]
    fn the_markdown_pickers_table_spans_the_same_width_as_its_filter_field() {
        let dir = std::env::temp_dir().join(format!(
            "festerm-markdown-picker-align-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("temp directory should be creatable");
        let mut picker = MarkdownFilePicker::new(dir.clone(), egui::Context::default());
        wait_for_picker_load(&mut picker);

        let mut harness = Harness::builder().build_ui_state(
            move |ui, width: &mut f32| {
                *width = ui.available_width();
                picker.ui(ui);
            },
            0.0,
        );
        harness.run();

        let width = *harness.state();
        let columns = sftp_table_columns(width);
        let name = harness.get_by_label("Name").rect();
        let type_column = harness.get_by_label("Type").rect();
        let expected = columns[0] + columns[1] + columns[2];

        assert!(
            (type_column.left() - name.left() - expected).abs() <= 0.5,
            "the last column starts {} px after the first, but its three \
             preceding columns are only {expected} px wide, so the header row \
             is wider than the field above it",
            type_column.left() - name.left()
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn enqueue_external_drop_upload_rejects_when_remote_connection_is_not_ready() {
        let mut tab = test_tab();
        tab.connection_state = SftpConnectionState::Connecting;
        let result = tab.enqueue_external_drop_upload(vec![PathBuf::from("/tmp/example.txt")]);
        assert_eq!(
            result,
            Err("The remote SFTP connection is unavailable.".to_owned())
        );
    }

    #[test]
    fn enqueue_external_drop_upload_rejects_a_read_only_remote_destination() {
        let mut tab = test_tab();
        tab.connection_state = SftpConnectionState::Ready;
        // A stale remote pane without directory metadata reports itself as
        // read-only -- see `SftpPaneState::is_writable`.
        tab.remote_pane.stale = true;
        let result = tab.enqueue_external_drop_upload(vec![PathBuf::from("/tmp/example.txt")]);
        assert_eq!(
            result,
            Err("The remote destination is read-only.".to_owned())
        );
    }

    #[test]
    fn enqueue_external_drop_upload_enqueues_one_request_per_dropped_path() {
        let (command_sender, mut command_receiver) =
            tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        let mut tab = test_tab();
        tab.command_sender = command_sender;
        tab.connection_state = SftpConnectionState::Ready;
        tab.remote_pane.current_path = SftpPath::remote("/uploads");

        let result = tab.enqueue_external_drop_upload(vec![
            PathBuf::from("/tmp/a.txt"),
            PathBuf::from("/tmp/b.txt"),
        ]);
        assert_eq!(result, Ok(2));

        let WorkerCommand::Enqueue(requests) = command_receiver
            .try_recv()
            .expect("a transfer batch should have been queued")
        else {
            panic!("expected a WorkerCommand::Enqueue");
        };
        assert_eq!(requests.len(), 2);
        assert!(requests
            .iter()
            .all(|request| request.destination == SftpPath::remote("/uploads")));
        assert_eq!(requests[0].source, SftpPath::local("/tmp/a.txt"));
        assert_eq!(requests[1].source, SftpPath::local("/tmp/b.txt"));
    }

    #[test]
    fn pane_drop_should_transfer_only_between_different_panes() {
        // This is exactly the decision `show_pane` makes at the drop site
        // (`if pane_drop_should_transfer(payload.source, focus) { queue_transfer(...) }`);
        // asserting it directly (rather than only via a full render pass)
        // catches a flipped comparison regardless of whether a future
        // refactor still routes through egui's `DragAndDrop` plugin.
        assert!(pane_drop_should_transfer(
            PaneFocus::Local,
            PaneFocus::Remote
        ));
        assert!(pane_drop_should_transfer(
            PaneFocus::Remote,
            PaneFocus::Local
        ));
        assert!(!pane_drop_should_transfer(
            PaneFocus::Local,
            PaneFocus::Local
        ));
        assert!(!pane_drop_should_transfer(
            PaneFocus::Remote,
            PaneFocus::Remote
        ));
    }

    #[test]
    fn cross_pane_drag_drop_enqueues_the_dragged_selection_but_same_pane_does_not() {
        let (command_sender, mut command_receiver) =
            tokio::sync::mpsc::channel(GUI_SFTP_COMMAND_CAPACITY);
        let mut tab = test_tab();
        tab.command_sender = command_sender;
        tab.connection_state = SftpConnectionState::Ready;
        tab.local_pane.set_snapshot(
            SftpDirectorySnapshot {
                location: SftpLocation::Local,
                path: SftpPath::local("/local/dir"),
                loaded_at: SystemTime::now(),
                entries: vec![item("file.txt", SftpEntryType::File, Some(4))],
            },
            None,
        );
        tab.remote_pane.current_path = SftpPath::remote("/remote/dir");
        tab.local_pane.select_single(&SftpPath::local("file.txt"));

        // A drop that lands back on its own source pane (Local -> Local) is
        // a deliberate no-op: nothing should be enqueued.
        if pane_drop_should_transfer(PaneFocus::Local, PaneFocus::Local) {
            tab.queue_transfer(PaneFocus::Local);
        }
        assert!(
            command_receiver.try_recv().is_err(),
            "a same-pane drop must not enqueue a transfer"
        );

        // A drop on the *other* pane (Local -> Remote) enqueues exactly what
        // `queue_transfer` would for the current selection.
        if pane_drop_should_transfer(PaneFocus::Local, PaneFocus::Remote) {
            tab.queue_transfer(PaneFocus::Local);
        }
        let WorkerCommand::Enqueue(requests) = command_receiver
            .try_recv()
            .expect("a cross-pane drop should enqueue a transfer")
        else {
            panic!("expected a WorkerCommand::Enqueue");
        };
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].source, SftpPath::local("file.txt"));
        assert_eq!(requests[0].destination, SftpPath::remote("/remote/dir"));
    }

    #[test]
    fn build_reveal_command_targets_the_given_path_on_this_platform() {
        let path = PathBuf::from("/tmp/reveal-me.txt");
        let command = build_reveal_command(&path);
        #[cfg(target_os = "macos")]
        {
            assert_eq!(command.program, "open");
            assert_eq!(
                command.args,
                vec![OsString::from("-R"), path.into_os_string()]
            );
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(command.program, "explorer.exe");
            let mut expected = OsString::from("/select,");
            expected.push(path.as_os_str());
            assert_eq!(command.args, vec![expected]);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            assert_eq!(command.program, "xdg-open");
            // `/tmp/reveal-me.txt` doesn't exist, so `Path::is_dir` is false
            // and the fallback opens its parent folder.
            assert_eq!(command.args, vec![OsString::from("/tmp")]);
        }
    }

    #[test]
    fn reveal_in_file_manager_label_names_the_current_platform_action() {
        let label = reveal_in_file_manager_label();
        #[cfg(target_os = "macos")]
        assert_eq!(label, "Reveal in Finder");
        #[cfg(target_os = "windows")]
        assert_eq!(label, "Show in File Explorer");
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        assert_eq!(label, "Open Containing Folder");
    }
    #[test]
    fn files_uncertain_publication_is_finished_history_without_retry_or_completed_copy() {
        let started = festerm_ssh::gallery_transfer_events(false)
            .into_iter()
            .find(|event| matches!(event, SftpTransferEvent::ItemStarted { .. }))
            .unwrap();
        let (batch_id, transfer_id) = match &started {
            SftpTransferEvent::ItemStarted {
                batch_id,
                transfer_id,
                ..
            } => (*batch_id, *transfer_id),
            _ => unreachable!(),
        };
        let mut tab = test_tab();
        tab.apply_transfer_event(started);
        tab.apply_transfer_event(SftpTransferEvent::ItemPublicationUncertain {
            batch_id,
            transfer_id,
            destination: Some(SftpPath::remote("/owned-target")),
            reason: "Owned Finish result was not observed.".into(),
        });
        assert!(matches!(
            tab.transfer_drawer.items[0].state,
            SftpTransferState::PublicationUncertain { .. }
        ));
        assert!(!tab.transfer_drawer.has_active_transfer(transfer_id));
        assert_eq!(
            tab.transfer_drawer.summary().unwrap().summary,
            "1 outcome unknown"
        );
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 600.0))
            .build_ui_state(
                |ui, tab: &mut SftpFileManagerTab| {
                    tab.show_transfer_drawer(ui);
                },
                tab,
            );
        harness.run();
        assert!(harness.query_by_label("Outcome uncertain").is_some());
        assert!(harness.query_by_label("Retry").is_none());
        assert!(harness.query_by_label("1 outcome unknown").is_some());
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    #[test]
    fn files_account_retirement_clears_review_and_refuses_late_ready_disclosure() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let target = HostFilesLaunchTarget {
            label: "owned Files".into(),
            profile_id: None,
            account: Some("owned-account".into()),
            locator: "owned.use".into(),
        };
        let mut tab = SftpFileManagerTab::disconnected_files(
            target,
            root.path().into(),
            SftpPaneOrderPreference::LocalLeft,
            &context,
        );
        let cancel = tokio_util::sync::CancellationToken::new();
        tab.host_files_cancel = Some(cancel.clone());
        let scope = tab.file_operations.connection.capture();
        let snapshot = SftpDirectorySnapshot {
            location: SftpLocation::Remote,
            path: SftpPath::remote("/"),
            loaded_at: SystemTime::now(),
            entries: vec![SftpDirectoryItem {
                path: SftpPath::remote("/known-before.txt"),
                ..item("known-before.txt", SftpEntryType::File, Some(3))
            }],
        };
        let metadata = SftpPathMetadata {
            path: SftpPath::remote("/"),
            file_type: SftpEntryType::Directory,
            size: Some(0),
            modified_at: None,
            permissions: Some(0o700),
        };
        tab.apply_event(WorkerEvent::Connected {
            connection_scope: scope.clone(),
            remote_directory: snapshot.clone(),
            remote_metadata: Some(metadata.clone()),
            verified_host_key_fingerprint: String::new(),
        });
        let mut source = host_files::FilesSource::reviewed_delete_fixture(true);
        source.display_root = Some("/Users/example".to_owned().try_into().unwrap());
        tab.files_source = Some(source);
        tab.review_file_operation(PaneFocus::Remote, false);
        assert!(tab.file_operation_open());
        tab.pending_markdown_request = Some(PendingMarkdownRequest {
            request_id: 1,
            path: "/owned.md".into(),
        });
        let mut late_snapshot = snapshot.clone();
        late_snapshot.entries = vec![SftpDirectoryItem {
            path: SftpPath::remote("/undisclosed-after.txt"),
            ..item("undisclosed-after.txt", SftpEntryType::File, Some(99))
        }];
        let mut late_metadata = metadata.clone();
        late_metadata.permissions = Some(0o500);
        tab.event_sender
            .try_send(WorkerEvent::FilesDirectoryLoaded {
                request_id: 0,
                connection_scope: scope.clone(),
                snapshot: late_snapshot,
                metadata: late_metadata,
                skipped: 0,
            })
            .unwrap();
        let mut transfer_events = festerm_ssh::gallery_transfer_events(true).into_iter();
        let started = transfer_events.next().unwrap();
        let (batch_id, transfer_id) = match &started {
            SftpTransferEvent::ItemStarted {
                batch_id,
                transfer_id,
                ..
            } => (*batch_id, *transfer_id),
            _ => unreachable!(),
        };
        tab.apply_transfer_event(started);
        let progress = transfer_events.next().unwrap();
        let collision = transfer_events
            .find(|event| matches!(event, SftpTransferEvent::Collision(_)))
            .unwrap();
        tab.event_sender
            .try_send(WorkerEvent::Transfer(collision))
            .unwrap();
        tab.event_sender
            .try_send(WorkerEvent::Transfer(
                SftpTransferEvent::DestinationDirectoryRefreshRequested {
                    batch_id,
                    transfer_id,
                    directory: SftpPath::remote("/"),
                },
            ))
            .unwrap();
        cancel.cancel();
        tab.poll();
        assert_eq!(
            tab.remote_pane.snapshot.as_ref().unwrap().entries[0].name,
            "known-before.txt"
        );
        assert_eq!(
            tab.remote_pane
                .directory_metadata
                .as_ref()
                .unwrap()
                .permissions,
            Some(0o700)
        );
        assert!(tab.host_files_retired);
        assert!(tab.remote_pane.stale);
        assert!(!tab.file_operation_open());
        assert!(tab.pending_markdown_request.is_none());
        assert!(tab.collision_dialog.is_none());
        assert!(tab.transfer_drawer.items[0].pending_collision.is_none());
        assert!(
            tab.operation_error.is_none(),
            "retired remote refresh must not dispatch"
        );
        tab.event_sender
            .try_send(WorkerEvent::Transfer(progress))
            .unwrap();
        tab.event_sender
            .try_send(WorkerEvent::Transfer(
                SftpTransferEvent::ItemPublicationUncertain {
                    batch_id,
                    transfer_id,
                    destination: Some(SftpPath::remote("/owned-target")),
                    reason: "Owned publication result was not observed.".into(),
                },
            ))
            .unwrap();
        tab.poll();
        assert_eq!(tab.transfer_drawer.items[0].bytes_transferred, 4096);
        assert!(matches!(
            tab.transfer_drawer.items[0].state,
            SftpTransferState::PublicationUncertain { .. }
        ));
        assert!(!Arc::ptr_eq(
            &scope,
            &tab.file_operations.connection.capture()
        ));
        tab.apply_event(WorkerEvent::Connected {
            connection_scope: scope,
            remote_directory: snapshot,
            remote_metadata: Some(metadata),
            verified_host_key_fingerprint: "late-public-key".into(),
        });
        assert!(matches!(
            tab.connection_state,
            SftpConnectionState::Disconnected { .. }
        ));
        assert!(tab.remote_pane.stale);
        assert!(tab.files_source.is_none());
    }
    #[test]
    fn files_workspace_restore_is_disconnected_without_transport_and_keeps_files_kind() {
        let context = egui::Context::default();
        let local = tempfile::tempdir().unwrap();
        let workspace = festerm_config::WorkspaceConfiguration::new(
            vec![
                festerm_config::WorkspaceTab::dev_tunnel_files("owned-files-tab", "owned-files")
                    .unwrap(),
            ],
            Some("owned-files-tab".into()),
        )
        .unwrap();
        let configuration = festerm_config::Configuration::new_with_workspace(
            vec![
                festerm_config::Profile::dev_tunnel_files("owned-files", None, "owned.use")
                    .unwrap(),
            ],
            workspace.clone(),
        )
        .unwrap()
        .with_interface_settings(
            festerm_config::InterfaceSettings::DEFAULT.with_default_sftp_local_directory(Some(
                local.path().to_string_lossy().into_owned(),
            )),
        )
        .unwrap();
        let state =
            crate::tabs::AppState::with_restored_workspace(&context, configuration, &workspace);
        let crate::tabs::TabContent::SftpFileManager(tab) = &state.active_tab().content else {
            panic!("Files metadata must restore the shared file presentation")
        };
        assert!(matches!(
            tab.launch_target,
            FileManagerLaunchTarget::HostFiles(_)
        ));
        assert!(matches!(
            tab.connection_state,
            SftpConnectionState::Disconnected { .. }
        ));
        assert!(tab.shutdown_sender.is_none());
        assert!(tab.command_sender.is_closed());
        assert!(tab.transfer_drawer.items.is_empty());
        assert_eq!(tab.kind_label(), "Dev Tunnels Files");
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            assert!(tab.host_files_cancel.is_none());
            assert!(tab.files_source.is_none());
        }
        let mut next_profile_id = 1;
        let captured = state
            .capture_workspace_configuration(Vec::new(), &mut next_profile_id, None)
            .unwrap();
        assert!(matches!(
            captured.workspace().unwrap().tabs()[0],
            festerm_config::WorkspaceTab::DevTunnelFiles(_)
        ));
    }
}
