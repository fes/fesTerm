//! Independent session-chip application chrome.
//!
//! This module implements the chip-row presentation contract in
//! `docs/gui-design.md` ("Tab Model", "Application chrome and session
//! context"): every session is an independent lozenge with visible space
//! around it, a neutral surface, a compact non-color-exclusive status
//! indicator, and a stable primary identity that transient terminal titles
//! never replace.
//!
//! This module is pure presentation. It owns no session, tab, or terminal
//! state and performs no protocol or backend work; callers translate the
//! returned [`ChromeAction`] values into application commands per
//! `docs/application-command-model.md`.

use egui::viewport::ResizeDirection;
use egui::{
    emath::TSTransform, vec2, Align, Align2, Color32, CursorIcon, DragAndDrop, Id, Key, LayerId,
    Layout, Order, PointerButton, Popup, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, UiBuilder, WidgetInfo, WidgetType,
};

use crate::theme;

mod chip;
mod controls;
pub mod tab_drag;

/// Chip footprint bounds (`docs/gui-design.md` "Single-row allocation
/// contract"). The focused chip keeps its ordinary minimum because it owns
/// the stable identity and Close control. Inactive chips may compact much
/// further before the row starts scrolling.
const CHIP_FOCUSED_MIN_WIDTH: f32 = 132.0;
const CHIP_INACTIVE_MIN_WIDTH: f32 = 72.0;
const CHIP_MAX_WIDTH: f32 = 220.0;
/// Fixed two-line chip height (primary line + secondary line), used row-wide
/// whenever "Show session details in chips" is on - independent of whether
/// any one chip currently has secondary text (see `paint_chip`'s doc
/// comment: a Launcher chip with no secondary line still claims this same
/// height so every chip in the row lines up evenly). Trimmed from an
/// earlier `38.0`: pixel-measurement of a live screenshot showed the two
/// text lines' own ink plus font leading only need about 30 logical px, so
/// the remaining ~8px was pure top/bottom breathing room (`ui.add_space`
/// calls in `paint_chip`) rather than text-adjacent minimum spacing -
/// trimming just that padding (not the shared
/// `CHROME_TOP_INSET`/`CHROME_SIDE_INSET`, which also sizes the terminal
/// viewport's border) shrinks the whole top chrome band without crowding
/// either text line or the 22px window-control icons that share this row.
const CHIP_HEIGHT_FULL: f32 = 34.0;
/// Single-line chip height used row-wide once "Show session details in
/// chips" is off (`docs/gui-design.md` "compact single-line chip"): the
/// secondary line never paints in that mode (`show`'s `suppressed_chips`),
/// so the row-wide chip height - and the whole top chrome band above the
/// terminal, via `CHROME_TOP_INSET + chip_height(..)` - shrinks to match
/// instead of leaving an empty second line's worth of dead vertical space.
/// Sized the same way `CHIP_HEIGHT_FULL` was: primary line's own ink/leading
/// plus the same top/bottom breathing room `paint_chip` reserves for a
/// single line, without the second line's height or the inter-line gap.
const CHIP_HEIGHT_COMPACT: f32 = 28.0;

/// The chip row's height for the current "Show session details in chips"
/// preference: [`CHIP_HEIGHT_FULL`] (two lines) when chips show their
/// secondary text, or [`CHIP_HEIGHT_COMPACT`] (one line) once that detail
/// relocates to the status bar instead.
const fn chip_height(show_session_details: bool) -> f32 {
    if show_session_details {
        CHIP_HEIGHT_FULL
    } else {
        CHIP_HEIGHT_COMPACT
    }
}

// This chrome band defines its own small, fixed color palette rather than
// pulling from `ui.visuals()` (`docs/gui-design.md`): egui's derived
// widget-interaction colors (e.g. `strong_text_color()`, which maps to a
// pressed-button style, or `weak_text_color()`, which can end up
// unreadably dark against a near-black fill) are tuned for generic
// buttons/labels, not this row's specific dark-chip design, and produced
// exactly this readability bug in practice.
/// Cool light grey used for the active chip's outline and its close control, so
/// the two read as the same visual "active" affordance rather than the
/// close control looking dimmer/disabled by comparison.
const CHIP_ACTIVE_OUTLINE: Color32 = theme::BORDER_ACTIVE;
/// Subtle blue-grey outline for inactive chips and the Launcher control.
const CHIP_INACTIVE_OUTLINE: Color32 = theme::BORDER_SUBTLE;
/// Always-legible text colors for chip content.
const CHIP_PRIMARY_TEXT: Color32 = theme::TEXT_PRIMARY;
const CHIP_SECONDARY_TEXT: Color32 = theme::TEXT_SECONDARY;
/// Default and hovered colors for the row's painter-drawn icon controls
/// (new-tab, search, panel toggle, overflow menu).
const CHROME_ICON_COLOR: Color32 = theme::TEXT_SECONDARY;
const CHROME_ICON_COLOR_HOVERED: Color32 = theme::TEXT_PRIMARY;
/// Close-button hover color, distinct from the chip outline/icon palette to
/// keep its "destructive" affordance recognizable.
const CHROME_CLOSE_HOVER: Color32 = theme::STATUS_ERROR;
/// Quick-switch number overlay color (feature request #69): distinct from
/// every `ChipStatus` color so it never reads as a new connection state.
const CHIP_QUICK_SWITCH_NUMBER: Color32 = theme::TEXT_PRIMARY;

/// Background fill for the top chrome band. It deliberately matches the
/// terminal well so there is no extra title-band border; chips and controls
/// provide the hierarchy within one continuous surface.
const CHROME_BACKGROUND: Color32 = theme::SURFACE_CHROME;
/// Fill for an inactive chip and the "new tab" control, raised just enough
/// from the continuous chrome/terminal well to remain an independent object.
const CHIP_INACTIVE_FILL: Color32 = theme::SURFACE_TAB_INACTIVE;
/// Fill for the *active* chip: the lightest blue-graphite surface in the
/// chrome hierarchy. It stays lighter than both the inactive chip and chrome
/// band so fill and outline independently communicate selection.
const CHIP_ACTIVE_FILL: Color32 = theme::SURFACE_TAB_ACTIVE;

/// Horizontal inset from the window's left/right edges to the first/last
/// chrome element. The terminal content below shares the same side inset.
pub(crate) const CHROME_SIDE_INSET: f32 = 8.0;
/// Vertical inset from the window's top edge to the chip row itself.
///
const CHROME_TOP_INSET: f32 = 8.0;

/// The native macOS traffic lights occupy the left side of the transparent
/// titlebar. Keep the first application control clear of that hit-test area.
const MACOS_TRAFFIC_LIGHTS_RESERVED_WIDTH: f32 = 76.0;

/// Vertical distance, in points, from the window's top edge to the center
/// of the first chip row.
///
/// macOS uses this (`festerm_macos_window::offset_traffic_lights`) to keep
/// the native traffic lights vertically centered against the chip row,
/// re-applied every frame rather than assumed once from AppKit's default
/// titlebar placement at window creation — a placement that can drift
/// across macOS versions and would go stale the moment chip height itself
/// becomes runtime-configurable. Takes the current "Show session details in
/// chips" preference so it follows the row's actual height
/// (`CHIP_HEIGHT_FULL` vs `CHIP_HEIGHT_COMPACT`) with no further wiring.
pub const fn chrome_band_center_from_top(show_session_details: bool) -> f32 {
    CHROME_TOP_INSET + chip_height(show_session_details) / 2.0
}

const CHROME_CONTROL_SIZE: f32 = 22.0;
const CHIP_SCROLL_CONTROL_WIDTH: f32 = 20.0;
#[doc(hidden)]
pub const CHIP_SCROLL_ITEM_SPACING: f32 = 0.0;
/// Corner rounding shared by the chip shape and the new-chip button (which
/// visually matches a chip). Stored as `u8` since that's what
/// `paint_chip`'s corner radius is inferred as; the new-chip button casts
/// it to `f32` for `Painter::rect_filled`/`rect_stroke`, and both convert to
/// the same `CornerRadius` value (`CornerRadius::from(f32)` rounds to the
/// same `u8`).
const CHIP_CORNER_RADIUS: u8 = 6;

/// Space consumed by the controls at the trailing edge of the chrome row.
/// Search and Inspector are optional at narrow widths; Overflow and native
/// window controls remain visible.
const fn trailing_controls_reserved_width(show_search: bool, show_inspector: bool) -> f32 {
    let platform_controls = if cfg!(target_os = "macos") { 0 } else { 3 };
    let control_count = platform_controls + 1 + show_search as usize + show_inspector as usize;
    control_count as f32 * (CHROME_CONTROL_SIZE + 8.0) + CHROME_SIDE_INSET
}

/// Opaque, content-free chip identity correlated by the application layer to
/// its own stable tab identifier. It carries no terminal content.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ChipId(pub u64);

pub fn pane_details_open(context: &egui::Context, chip: ChipId) -> bool {
    Popup::is_id_open(context, chip_widget_id(chip).with("pane-details"))
        || context.memory(|memory| memory.has_focus(chip_widget_id(chip)))
}

/// Compact, non-color-exclusive connection-state vocabulary
/// (`docs/gui-design.md` "Connection states").
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChipStatus {
    Connected,
    Starting,
    Reconnecting,
    Disconnected,
    AuthRequired,
    Failed,
    Exited,
    /// An open document whose content matches its source.
    DocumentSaved,
    /// An open document with changes that are not on its source yet.
    DocumentUnsaved,
    /// An open document whose source changed underneath it.
    DocumentConflict,
    /// Non-session application surfaces (Launcher, Settings) carry no
    /// connection state and show no status dot.
    Neutral,
}

/// The shape a chip's state marker is drawn as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChipMarker {
    Filled,
    Hollow,
    Triangle,
}

impl ChipStatus {
    /// The shape this state is drawn as.
    ///
    /// A document's state is carried by shape before colour (ADR 0034 §8), so
    /// a saved file, an edited one, and one in conflict remain three visibly
    /// different chips in monochrome. Connection states keep the filled dot
    /// they have always had.
    pub const fn marker(self) -> ChipMarker {
        match self {
            Self::DocumentUnsaved => ChipMarker::Hollow,
            Self::DocumentConflict => ChipMarker::Triangle,
            _ => ChipMarker::Filled,
        }
    }

    /// Semantic `status.*` role color (`docs/gui-design.md` "Semantic color
    /// roles"). These are placeholder concrete values until a theme system
    /// exists; the accessible label, not color alone, carries the meaning.
    pub const fn color(self) -> Color32 {
        match self {
            Self::Connected => theme::STATUS_RUNNING,
            Self::Starting => theme::STATUS_STARTING,
            Self::Reconnecting => theme::STATUS_RECONNECTING,
            Self::Disconnected => theme::STATUS_DISCONNECTED,
            Self::AuthRequired => theme::STATUS_ATTENTION,
            Self::Failed => theme::STATUS_ERROR,
            Self::Exited => theme::STATUS_EXITED,
            Self::DocumentSaved => theme::STATUS_RUNNING,
            Self::DocumentUnsaved => theme::STATUS_STARTING,
            Self::DocumentConflict => theme::STATUS_ERROR,
            Self::Neutral => Color32::TRANSPARENT,
        }
    }

    /// Accessible, human-readable state name shown via hover/tooltip text so
    /// state is never encoded through color alone.
    pub const fn accessible_label(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Starting => "Starting",
            Self::Reconnecting => "Reconnecting",
            Self::Disconnected => "Disconnected",
            Self::AuthRequired => "Authentication required",
            Self::Failed => "Failed",
            Self::Exited => "Exited",
            Self::DocumentSaved => "Saved",
            Self::DocumentUnsaved => "Unsaved",
            Self::DocumentConflict => "In conflict",
            Self::Neutral => "",
        }
    }

    /// This state's wording for the middle of a sentence, for the states a
    /// document has. `None` for the connection states, which a chip's
    /// accessible name has never carried.
    pub const fn document_state(self) -> Option<&'static str> {
        match self {
            Self::DocumentSaved => Some("saved"),
            Self::DocumentUnsaved => Some("unsaved"),
            Self::DocumentConflict => Some("in conflict"),
            _ => None,
        }
    }
}

/// One chip's presentation state for one frame.
///
/// `primary` is the stable identity (`docs/gui-design.md` "Identity
/// precedence"); `secondary` is optional transient terminal-provided metadata
/// that must never replace it.
#[derive(Clone)]
pub struct PaneMemberViewModel {
    pub id: ChipId,
    pub label: String,
    pub recording: bool,
    pub surface: &'static str,
    pub status: ChipStatus,
    pub focused: bool,
    pub unread: bool,
    pub bounds: Rect,
}

pub struct ChipViewModel {
    pub id: ChipId,
    pub panes: Vec<PaneMemberViewModel>,
    pub primary: String,
    pub recording: bool,
    pub secondary: Option<String>,
    pub status: ChipStatus,
    pub closable: bool,
    /// Whether this chip's identity may be renamed in place
    /// (`docs/gui-design.md` "Identity precedence"): session chips back a
    /// real, storable label, while singleton application surfaces such as
    /// Launcher and Settings do not.
    pub renamable: bool,
    /// Enables the explicit reset intent without treating the default as an
    /// alias. The application, not this widget, owns naming policy.
    /// Includes an unsaved reset, allowing its metadata removal to be retried.
    pub has_explicit_alias: bool,
    /// Whether this chip's tab may be dragged out of its window - into
    /// another window, or onto the desktop to detach (ADR 0033). Session
    /// chips may; the singleton application surfaces (Launcher, Settings,
    /// Profiles) may not, since every window opens its own copy of those on
    /// demand and moving one would leave the source window without the
    /// surface it is showing. Reordering inside the window stays allowed
    /// either way.
    pub movable_across_windows: bool,
    /// This chip's 1-based quick-switch position (`Cmd+1`..`Cmd+9` /
    /// `Ctrl+1`..`Ctrl+9`), or `None` if it's beyond the first
    /// `MAX_QUICK_SWITCH_TABS` chips and has no shortcut. Used to paint the
    /// quick-switch number overlay (feature request #69) when the caller
    /// reports the modifier is currently held.
    pub quick_switch_number: Option<u8>,
    /// Whether this background session has produced output since it was
    /// last active. Renders a static ring-and-dot without scheduling repaints.
    /// Always false for the active chip and for non-session chips.
    pub has_unread_output: bool,
}

/// A user gesture translated from the chip row. The application layer maps
/// this to an `AppCommand`; this crate does not dispatch or interpret it.
/// Carries a screen position for detach, so this is compared by value rather
/// than hashed.
#[derive(Clone, Debug, PartialEq)]
pub enum ChromeAction {
    FocusPane(ChipId),
    PaneLayout(ChipId),
    Activate(ChipId),
    Close(ChipId),
    NewTab,
    NewTextDocument,
    NewJavaScriptWorkflowDraft,
    OpenMarkdownFile,
    OpenJavaScriptWorkflowEditorPicker,
    OpenSettings,
    OpenRecording,
    OpenProfiles,
    ToggleInspector,
    OpenAbout,
    /// Emitted by the search-icon control; mirrors the `Ctrl+Shift+P`
    /// shortcut precedent (`app.rs::handle_shortcuts`) by asking the caller
    /// to toggle its transient, chrome-external command-palette overlay.
    TogglePalette,
    /// Emitted by drag-and-drop: `moved` should be relocated to sit
    /// immediately before `before` (or at the end of the row if `None`).
    /// Reordering only changes chip position; it must preserve the moved
    /// chip's identity, session, and active/inactive state
    /// (`docs/gui-design.md` "Drag-and-drop reorders independent session
    /// objects and should preserve their identity and state.").
    Reorder {
        moved: ChipId,
        before: Option<ChipId>,
    },
    /// Emitted when a chip is released outside the window it was dragged
    /// from (ADR 0033): either onto another window's chip row or body, or -
    /// with `target: None` - outside every window, asking for the tab to be
    /// detached into a window of its own at `screen_position`.
    ///
    /// Moving a tab between windows is Application-scoped, so this only names
    /// the destination; this crate owns no window list and performs no move.
    MoveToWindow {
        moved: ChipId,
        target: Option<egui::ViewportId>,
        before: Option<ChipId>,
        screen_position: Pos2,
    },
    /// Moves one chip exactly one place without activating it. These are
    /// semantic context-menu gestures; the application owns tab-order policy.
    MoveLeft(ChipId),
    MoveRight(ChipId),
    RenameStarted {
        restore_focus: Option<Id>,
    },
    RenameFinished,
    /// Emitted when a rename edit is committed with a non-empty trimmed
    /// name. Only emitted for chips with `renamable: true`.
    Rename {
        id: ChipId,
        name: String,
    },
    UseDefaultName {
        id: ChipId,
        restore_focus: Option<Id>,
    },
}

/// User-configurable chip layout mode
/// (`docs/gui-design.md` "Tab overflow and wrapping": "Wrapping must remain
/// user-configurable because some users will prefer a single scrolling
/// row.").
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChipLayout {
    /// Many chips wrap onto additional rows.
    Wrap,
    /// Chips stay on a single row; overflow scrolls horizontally instead of
    /// wrapping.
    SingleRowScroll,
}

/// Renders the top-of-window chrome band: New Tab, the independent session
/// chips, and the session-inspector toggle. Returns every gesture observed
/// this frame; callers apply at most the ones they recognize.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    chips: &[ChipViewModel],
    active: ChipId,
    _inspector_open: bool,
    inspector_available: bool,
    layout: ChipLayout,
    show_session_details: bool,
    quick_switch_overlay_active: bool,
    available_update: Option<&str>,
) -> Vec<ChromeAction> {
    // Compact chips (`docs/gui-design.md` "Show session details in chips"):
    // when the preference is off, every chip is a single-line chip - the
    // secondary detail line never paints or affects chip width - and the
    // active session's same detail relocates to the status bar instead
    // (handled by the caller, which still has the original `chips` values).
    let suppressed_chips;
    let chips: &[ChipViewModel] = if show_session_details {
        chips
    } else {
        suppressed_chips = chips
            .iter()
            .map(|chip| ChipViewModel {
                id: chip.id,
                panes: chip.panes.clone(),
                primary: chip.primary.clone(),
                recording: chip.recording,
                secondary: None,
                status: chip.status,
                closable: chip.closable,
                renamable: chip.renamable,
                has_explicit_alias: chip.has_explicit_alias,
                movable_across_windows: chip.movable_across_windows,
                quick_switch_number: chip.quick_switch_number,
                has_unread_output: chip.has_unread_output,
            })
            .collect::<Vec<_>>();
        &suppressed_chips
    };
    let chip_row_height = chip_height(show_session_details);
    let active_chip_changed_id = Id::new("chrome_chip_row_last_active");
    let previous_active = ui.data_mut(|data| data.get_temp::<ChipId>(active_chip_changed_id));
    let active_just_changed = previous_active != Some(active);
    ui.data_mut(|data| data.insert_temp(active_chip_changed_id, active));
    let mut actions = Vec::new();
    // Each chip's footprint in this window, published after the row is
    // painted so a drag in a *sibling* window can resolve a drop onto one of
    // these chips (ADR 0033): the dragged-over window receives no pointer
    // events of its own while a button is held.
    let mut chip_footprints: Vec<(ChipId, Rect)> = Vec::new();
    // Paint the full inset-inclusive row first. This uses the same surface as
    // the terminal below, making the frameless chrome and terminal one visual
    // well instead of stacking a separate colored title band above content.
    let band_rect = egui::Rect::from_min_size(
        ui.cursor().min,
        vec2(ui.available_width(), CHROME_TOP_INSET + chip_row_height),
    );
    crate::background::paint_panel_fill(ui, band_rect, CHROME_BACKGROUND);
    ui.add_space(CHROME_TOP_INSET);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // Clamp this row's own height to the chip's compact content height
        // (rather than letting it inherit the full remaining panel height,
        // as a fresh `ui.horizontal` otherwise would): both the chip row's
        // `Align::Min` sub-layout and the icon block's `Align::Center`
        // sub-layout below need to agree on the *same* row height for
        // their vertical centering to land on the same line - previously
        // only the chip row was height-constrained, so the icon block's
        // `Align::Center` centered within the whole remaining panel height
        // instead, landing visibly off from the chips' own vertical
        // center.
        ui.set_min_height(chip_row_height);
        ui.set_max_height(chip_row_height);
        ui.add_space(CHROME_SIDE_INSET);
        if cfg!(target_os = "macos") {
            ui.add_space(MACOS_TRAFFIC_LIGHTS_RESERVED_WIDTH);
        }
        // Background drag-to-move region for this frameless window
        // (`docs/gui-design.md` "native min/max/close window buttons
        // directly in the same band as the chips"): a fixed-height band
        // matching the row's own compact content height (not
        // `ui.max_rect()`, which - before any content has been laid out -
        // still spans the full remaining panel height, and would swallow
        // pointer events meant for the terminal view painted below this
        // row by the caller). Registered *before* the chips/icons below so
        // their own click handling still takes priority over this
        // catch-all background sense wherever they visually sit on top of
        // it (mirrors egui's own `custom_window_frame` example).
        let row_band = egui::Rect::from_min_size(
            ui.cursor().min,
            vec2(ui.available_width(), chip_row_height + 6.0),
        );
        let drag_response = ui.interact(
            row_band,
            Id::new("chrome_row_drag_region"),
            Sense::click_and_drag(),
        );
        if drag_response.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag_response.double_clicked() {
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        let natural_widths: Vec<f32> = chips
            .iter()
            .map(|chip| chip::natural_chip_width(ui, chip, chip.id == active))
            .collect();
        let active_index = chips.iter().position(|chip| chip.id == active);
        let mut show_search = true;
        let mut show_inspector = inspector_available;
        let available_row_width = ui.available_width();
        let fixed_new_session_width = if matches!(layout, ChipLayout::SingleRowScroll) {
            chip_row_height + 8.0
        } else {
            0.0
        };
        let mut max_chip_row_width = (available_row_width
            - trailing_controls_reserved_width(show_search, show_inspector)
            - fixed_new_session_width)
            .max(0.0);
        let mut allocation = allocate_single_row_widths(
            &natural_widths,
            active_index,
            max_chip_row_width,
            ui.spacing().item_spacing.x,
        );

        // Optional global controls collapse into Overflow only after inactive
        // chips have reached minimum width, and before the strip may scroll.
        if matches!(layout, ChipLayout::SingleRowScroll) && allocation.scrolling {
            show_search = false;
            max_chip_row_width = (available_row_width
                - trailing_controls_reserved_width(show_search, show_inspector)
                - fixed_new_session_width)
                .max(0.0);
            allocation = allocate_single_row_widths(
                &natural_widths,
                active_index,
                max_chip_row_width,
                ui.spacing().item_spacing.x,
            );
        }
        if matches!(layout, ChipLayout::SingleRowScroll) && allocation.scrolling && show_inspector {
            show_inspector = false;
            max_chip_row_width = (available_row_width
                - trailing_controls_reserved_width(show_search, show_inspector)
                - fixed_new_session_width)
                .max(0.0);
            allocation = allocate_single_row_widths(
                &natural_widths,
                active_index,
                max_chip_row_width,
                ui.spacing().item_spacing.x,
            );
        }
        let scroll_width_id = Id::new("chrome_chip_row_last_scroll_width");
        let previous_scroll_width = ui.data_mut(|data| data.get_temp::<f32>(scroll_width_id));
        let scroll_width_changed =
            previous_scroll_width.is_none_or(|width| (width - max_chip_row_width).abs() > 0.5);
        ui.data_mut(|data| data.insert_temp(scroll_width_id, max_chip_row_width));
        let reveal_active = active_just_changed || (allocation.scrolling && scroll_width_changed);

        // Scope the chip row to its own top-aligned sub-layout, rather than
        // changing this whole row's (or `ui.horizontal_top`'s) cross-axis
        // alignment: both alternatives hand the *entire* remaining panel
        // height down to the trailing icon controls' own `Align::Center`
        // sub-layout below (instead of just this row's compact content
        // height), centering the icons somewhere in the middle of the whole
        // window and leaving no room for the terminal view painted after
        // this function returns. Keeping the outer row's own layout as
        // plain `Align::Center` (proven safe:
        // `chrome_row_stays_a_compact_band_even_with_a_tall_available_area`)
        // while only this narrower sub-block opts into `Align::Min` fixes
        // the chip-row alignment without that regression.
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.set_max_width(max_chip_row_width);
            let mut chip_row =
                |ui: &mut Ui, forced_widths: Option<&[f32]>, include_new_session: bool| {
                    for (index, chip) in chips.iter().enumerate() {
                        let is_active = chip.id == active;
                        let footprint = chip::show_chip(
                            ui,
                            chip,
                            chip::ChipPresentation {
                                active: is_active,
                                can_move_left: index > 0,
                                can_move_right: index + 1 < chips.len(),
                                forced_width: forced_widths.map(|widths| widths[index]),
                                row_height: chip_row_height,
                                reveal: is_active && reveal_active,
                                quick_switch_overlay_active,
                            },
                            &mut actions,
                        );
                        chip_footprints.push((chip.id, footprint));
                    }
                    if include_new_session {
                        controls::paint_new_chip_button(ui, chip_row_height, &mut actions);
                    }
                    // A small strip past the last chip lets a drag be released
                    // (or live-shuffled to) the end of the row.
                    end_of_row_drop_target(ui, &mut actions);
                };
            match layout {
                ChipLayout::Wrap => {
                    ui.horizontal_wrapped(|ui| chip_row(ui, None, true));
                }
                ChipLayout::SingleRowScroll => {
                    if allocation.scrolling {
                        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.x = CHIP_SCROLL_ITEM_SPACING;
                            let scroll_left =
                                controls::paint_chip_scroll_control(ui, false, chip_row_height);
                            let viewport_width =
                                (max_chip_row_width - 2.0 * CHIP_SCROLL_CONTROL_WIDTH).max(0.0);
                            let output = ScrollArea::horizontal()
                                .id_salt("chip_row_scroll")
                                .max_width(viewport_width)
                                .max_height(chip_row_height)
                                .min_scrolled_height(chip_row_height)
                                .content_margin(0.0)
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                        chip_row(ui, Some(&allocation.widths), false)
                                    })
                                });
                            let scroll_right =
                                controls::paint_chip_scroll_control(ui, true, chip_row_height);
                            update_chip_scroll_state(ui, output, scroll_left, scroll_right);
                        });
                    } else {
                        ui.horizontal(|ui| chip_row(ui, Some(&allocation.widths), true));
                    }
                }
            }
        });
        if matches!(layout, ChipLayout::SingleRowScroll) && allocation.scrolling {
            controls::paint_new_chip_button(ui, chip_row_height, &mut actions);
        }
        // Anchor this block to the same fixed rect used to paint `band_rect`
        // (rather than inheriting whatever height this outer `ui` happens to
        // report at this point) so its `Align::Center` vertical center lands
        // on exactly the chips' own center line regardless of anything the
        // chip row/scroll area above did to this `ui`'s reported cursor or
        // remaining height while painting - the earlier
        // `set_min_height`/`set_max_height` calls constrain layout of the
        // *chip row*, but this statement runs after that content and a
        // platform's text/scroll-area metrics could otherwise leave this
        // `ui`'s own remaining rect subtly taller than `chip_row_height`.
        let trailing_controls_rect = egui::Rect::from_min_size(
            band_rect.min + vec2(0.0, CHROME_TOP_INSET),
            vec2(band_rect.width(), chip_row_height),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(trailing_controls_rect)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.add_space(CHROME_SIDE_INSET);
                if !cfg!(target_os = "macos") {
                    controls::paint_close_icon(ui);
                    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
                    controls::paint_maximize_icon(ui, maximized);
                    controls::paint_minimize_icon(ui);
                }
                controls::paint_overflow_menu(
                    ui,
                    !show_search,
                    inspector_available,
                    available_update,
                    &mut actions,
                );
                if show_search && controls::paint_search_icon(ui) {
                    actions.push(ChromeAction::TogglePalette);
                }
            },
        );
    });
    tab_drag::record_footprint(&ui.ctx().clone(), band_rect, &chip_footprints);
    let pane_strip_id = Id::new(("pane-tab-strip", ui.ctx().viewport_id()));
    let strip_left = chip_footprints
        .first()
        .map_or(band_rect.left() + 96.0, |(_, rect)| rect.left());
    let strip_right = band_rect.right()
        - if cfg!(target_os = "macos") {
            80.0
        } else {
            160.0
        };
    let after_chips = chip_footprints
        .last()
        .map_or(strip_left, |(_, rect)| rect.right() + 8.0);
    let left = after_chips;
    let strip = Rect::from_min_size(
        egui::pos2(left, band_rect.top() + CHROME_TOP_INSET),
        vec2((strip_right - left).clamp(0.0, 240.0), chip_row_height),
    );
    ui.data_mut(|data| data.insert_temp(pane_strip_id, strip));
    show_escaped_drag_ghost(ui, chips);
    if let Some(action) = released_cross_window_drag(ui, chips) {
        actions.push(action);
    }
    // Egui input events are global to the frame. The terminal view is painted
    // after this band and must not encode mouse gestures already claimed by
    // chrome controls or the window-drag region.
    ui.input_mut(|input| {
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::PointerButton { pos, .. } | egui::Event::PointerMoved(pos)
                    if band_rect.contains(*pos)
            )
        });
    });
    actions
}

pub fn pane_tab_strip_target(context: &egui::Context) -> Option<Rect> {
    let id = Id::new(("pane-tab-strip", context.viewport_id()));
    context.data(|data| data.get_temp(id))
}

const RESIZE_MARGIN: f32 = 6.0;
const RESIZE_CORNER_SIZE: f32 = 16.0;

fn resize_border_regions(
    rect: Rect,
) -> Option<[(Rect, ResizeDirection, CursorIcon, &'static str); 8]> {
    if !rect.is_finite()
        || rect.width() <= 2.0 * RESIZE_CORNER_SIZE
        || rect.height() <= 2.0 * RESIZE_CORNER_SIZE
    {
        return None;
    }
    // Corner squares stay disjoint, with thin strips between them.
    Some([
        (
            Rect::from_min_max(
                rect.left_top(),
                rect.left_top() + vec2(RESIZE_CORNER_SIZE, RESIZE_CORNER_SIZE),
            ),
            ResizeDirection::NorthWest,
            CursorIcon::ResizeNorthWest,
            "chrome_resize_nw",
        ),
        (
            Rect::from_min_max(
                rect.right_top() - vec2(RESIZE_CORNER_SIZE, 0.0),
                rect.right_top() + vec2(0.0, RESIZE_CORNER_SIZE),
            ),
            ResizeDirection::NorthEast,
            CursorIcon::ResizeNorthEast,
            "chrome_resize_ne",
        ),
        (
            Rect::from_min_max(
                rect.left_bottom() - vec2(0.0, RESIZE_CORNER_SIZE),
                rect.left_bottom() + vec2(RESIZE_CORNER_SIZE, 0.0),
            ),
            ResizeDirection::SouthWest,
            CursorIcon::ResizeSouthWest,
            "chrome_resize_sw",
        ),
        (
            Rect::from_min_max(
                rect.right_bottom() - vec2(RESIZE_CORNER_SIZE, RESIZE_CORNER_SIZE),
                rect.right_bottom(),
            ),
            ResizeDirection::SouthEast,
            CursorIcon::ResizeSouthEast,
            "chrome_resize_se",
        ),
        (
            Rect::from_min_max(
                rect.left_top() + vec2(RESIZE_CORNER_SIZE, 0.0),
                rect.right_top() + vec2(-RESIZE_CORNER_SIZE, RESIZE_MARGIN),
            ),
            ResizeDirection::North,
            CursorIcon::ResizeNorth,
            "chrome_resize_n",
        ),
        (
            Rect::from_min_max(
                rect.left_bottom() + vec2(RESIZE_CORNER_SIZE, -RESIZE_MARGIN),
                rect.right_bottom() + vec2(-RESIZE_CORNER_SIZE, 0.0),
            ),
            ResizeDirection::South,
            CursorIcon::ResizeSouth,
            "chrome_resize_s",
        ),
        (
            Rect::from_min_max(
                rect.left_top() + vec2(0.0, RESIZE_CORNER_SIZE),
                rect.left_bottom() + vec2(RESIZE_MARGIN, -RESIZE_CORNER_SIZE),
            ),
            ResizeDirection::West,
            CursorIcon::ResizeWest,
            "chrome_resize_w",
        ),
        (
            Rect::from_min_max(
                rect.right_top() + vec2(-RESIZE_MARGIN, RESIZE_CORNER_SIZE),
                rect.right_bottom() + vec2(0.0, -RESIZE_CORNER_SIZE),
            ),
            ResizeDirection::East,
            CursorIcon::ResizeEast,
            "chrome_resize_e",
        ),
    ])
}

fn window_resize_disabled(context: &egui::Context) -> bool {
    context.input(|input| {
        input.viewport().fullscreen.unwrap_or(false) || input.viewport().maximized.unwrap_or(false)
    })
}

/// Thin, invisible hit zones along the window's edges/corners that forward
/// drag starts to the platform window via [`egui::ViewportCommand::BeginResize`].
///
/// Disabling native OS decorations (`with_decorations(false)` on non-macOS
/// platforms, `app/festerm/src/main.rs`) removes the OS-provided resize
/// borders along with the native title bar; this restores that interaction.
/// The actual resizing is still performed by the windowing system - this
/// only detects the pointer gesture and forwards it, the same way
/// `ViewportCommand::Minimized`/`Maximized`/`Close` are sent directly for
/// the painter-drawn window controls above rather than routed through
/// `ChromeAction`/the application command model (an OS-window-level action
/// with no application-state implications).
///
/// No-op while the window is fullscreen or maximized (there is no edge to
/// grab). Callers retain native macOS resize gesture ownership.
/// Gesture ownership for undecorated desktop windows only. Cursor feedback is
/// applied separately after the complete application UI has selected its cursor.
pub fn handle_resize_border(ui: &Ui) {
    if window_resize_disabled(ui.ctx()) {
        return;
    }
    let Some(regions) = resize_border_regions(ui.max_rect()) else {
        return;
    };
    for (region_rect, direction, _, id) in regions {
        let response = ui.interact(region_rect, ui.id().with(id), Sense::click_and_drag());
        if response.drag_started_by(PointerButton::Primary) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

/// Final hover feedback only: no interaction registration or resize command.
/// Native decorations retain their gesture ownership and control hit testing;
/// their corner feedback is limited to the actual thin window edge, rather
/// than the larger interior corner squares used for undecorated gestures.
pub fn set_resize_border_cursor(ui: &Ui, window: Rect, native_decorations: bool) {
    let context = ui.ctx();
    if window_resize_disabled(context) {
        return;
    }
    let Some(pointer) = context.pointer_hover_pos() else {
        return;
    };
    let Some(regions) = resize_border_regions(window) else {
        return;
    };
    if native_decorations && window.shrink(RESIZE_MARGIN).contains(pointer) {
        return;
    }
    if let Some((_, _, cursor, id)) = regions
        .into_iter()
        .find(|(region, _, _, _)| region.contains(pointer))
    {
        if native_decorations {
            context.set_cursor_icon(cursor);
            return;
        }
        let resize_id = ui.id().with(id);
        let hovered = context
            .interaction_snapshot(|snapshot| snapshot.hovered.iter().copied().collect::<Vec<_>>());
        // egui can hover a click-only button AND the resize drag region below
        // it. Do not replace the cursor of the control that owns that click.
        let control_owns_click = hovered.into_iter().any(|other| {
            other != resize_id
                && context
                    .read_response(other)
                    .is_some_and(|response| response.sense.senses_click())
        });
        if !control_owns_click
            && context
                .read_response(resize_id)
                .is_some_and(|response| response.hovered() || response.dragged())
        {
            context.set_cursor_icon(cursor);
        }
    }
}

fn update_chip_scroll_state<R>(
    ui: &Ui,
    output: egui::scroll_area::ScrollAreaOutput<R>,
    scroll_left: bool,
    scroll_right: bool,
) {
    let max_offset = (output.content_size.x - output.inner_rect.width()).max(0.0);
    let mut state = output.state;
    let page = (output.inner_rect.width() * 0.8).max(CHIP_INACTIVE_MIN_WIDTH);
    let mut delta = if scroll_left {
        -page
    } else if scroll_right {
        page
    } else {
        0.0
    };

    if DragAndDrop::has_any_payload(ui.ctx()) {
        if let Some(pointer) = ui.ctx().pointer_interact_pos() {
            const EDGE_ZONE: f32 = 24.0;
            const EDGE_STEP: f32 = 10.0;
            if output.inner_rect.contains(pointer) {
                if pointer.x <= output.inner_rect.left() + EDGE_ZONE {
                    delta = -EDGE_STEP;
                } else if pointer.x >= output.inner_rect.right() - EDGE_ZONE {
                    delta = EDGE_STEP;
                }
            }
        }
    }

    if delta != 0.0 {
        state.offset.x = (state.offset.x + delta).clamp(0.0, max_offset);
        state.store(ui.ctx(), output.id);
        ui.ctx().request_repaint();
    }
}

/// An invisible strip past the last chip that accepts a live-dragged chip,
/// so a chip can be moved to the very end of the row (not just before
/// another chip).
fn end_of_row_drop_target(ui: &mut Ui, actions: &mut Vec<ChromeAction>) {
    let ctx = ui.ctx().clone();
    let id = Id::new("chrome_chip_row_end");
    let (_, rect) = ui.allocate_space(vec2(24.0, 1.0));
    let response = ui.interact(rect, id, Sense::hover());
    if let Some(dragged) = DragAndDrop::payload::<ChipId>(&ctx) {
        if response.contains_pointer() {
            actions.push(ChromeAction::Reorder {
                moved: *dragged,
                before: None,
            });
        }
    }
}

/// Carries the dragged chip's ghost in a window of its own once the drag
/// leaves the window it started in (ADR 0033).
///
/// A window's painter is clipped to its own surface, so the in-row ghost
/// disappears the moment the pointer crosses the window edge - exactly when
/// the user most needs to see what they are carrying and where it will land.
fn show_escaped_drag_ghost(ui: &Ui, chips: &[ChipViewModel]) {
    let ctx = ui.ctx().clone();
    let Some(dragged) = DragAndDrop::payload::<ChipId>(&ctx) else {
        return;
    };
    if ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let Some(pointer) = ctx.pointer_interact_pos() else {
        return;
    };
    let Some(screen_position) = tab_drag::ghost_escapes_window(&ctx, pointer) else {
        return;
    };
    let Some(chip) = chips
        .iter()
        .find(|chip| chip.id == *dragged && chip.movable_across_windows)
    else {
        return;
    };
    tab_drag::request_drag_ghost(&ctx, chip, screen_position);
}

/// Translates a chip released outside this window into a
/// [`ChromeAction::MoveToWindow`] (ADR 0033).
///
/// Only the window a drag *started* in receives the release, because the
/// platform holds pointer capture there for the whole gesture, so this is the
/// only place a cross-window drop can be observed. A release over this
/// window's own chips is left alone: that is an ordinary reorder, already
/// settled live while the pointer moved.
fn released_cross_window_drag(ui: &Ui, chips: &[ChipViewModel]) -> Option<ChromeAction> {
    let ctx = ui.ctx().clone();
    let moved = *DragAndDrop::payload::<ChipId>(&ctx)?;
    // A chip that cannot leave its window is still reorderable inside it,
    // so the drag itself is allowed to run; only its cross-window outcome
    // is dropped.
    if !chips
        .iter()
        .any(|chip| chip.id == moved && chip.movable_across_windows)
    {
        return None;
    }
    if !ctx.input(|input| input.pointer.any_released()) {
        return None;
    }
    let pointer = ctx.pointer_interact_pos()?;
    let drop = tab_drag::resolve_drop(&ctx, pointer)?;
    let screen_position = tab_drag::to_screen(&ctx, pointer)?;
    let (target, before) = match drop {
        tab_drag::TabDrop::Window { viewport, before } => (Some(viewport), before),
        tab_drag::TabDrop::Detached => (None, None),
    };
    Some(ChromeAction::MoveToWindow {
        moved,
        target,
        before,
        screen_position,
    })
}

/// Per-frame identity for a chip's interactive footprint, drag state, and
/// rename-edit buffer, keyed by the chip's stable `ChipId`.
fn chip_widget_id(id: ChipId) -> Id {
    Id::new("chrome_chip").with(id.0)
}

/// The drop target remains at the logical end of the scrollable chip strip.
/// New Session is reserved and painted outside that strip so it cannot scroll
/// away with inactive chips.
const fn chip_row_end_target_width() -> f32 {
    24.0
}

#[derive(Debug, PartialEq)]
struct SingleRowAllocation {
    widths: Vec<f32>,
    scrolling: bool,
}

/// Allocates the focused chip at its natural width when the scroll viewport
/// can contain it, then water-fills the remaining budget across inactive
/// chips. Once every inactive chip reaches its minimum, those compact widths
/// are retained inside the scroll area.
fn allocate_single_row_widths(
    natural_widths: &[f32],
    active_index: Option<usize>,
    available_width: f32,
    item_spacing: f32,
) -> SingleRowAllocation {
    let count = natural_widths.len();
    if count == 0 {
        return SingleRowAllocation {
            widths: Vec::new(),
            scrolling: false,
        };
    }
    let spacing_total = item_spacing * count as f32;
    let available_for_chips =
        (available_width - chip_row_end_target_width() - spacing_total).max(0.0);
    let natural_total: f32 = natural_widths.iter().sum();
    if natural_total <= available_for_chips {
        return SingleRowAllocation {
            widths: natural_widths.to_vec(),
            scrolling: false,
        };
    }

    let focused_width = active_index.and_then(|index| natural_widths.get(index).copied());
    let inactive_count = count - usize::from(focused_width.is_some());
    let inactive_budget = (available_for_chips - focused_width.unwrap_or(0.0)).max(0.0);
    let inactive_minimum_total = CHIP_INACTIVE_MIN_WIDTH * inactive_count as f32;
    let scrolling = inactive_minimum_total > inactive_budget;
    if scrolling {
        let focused_max_width = (available_width - 2.0 * CHIP_SCROLL_CONTROL_WIDTH).max(0.0);
        let widths = natural_widths
            .iter()
            .enumerate()
            .map(|(index, &width)| {
                if Some(index) == active_index {
                    width.min(focused_max_width)
                } else {
                    CHIP_INACTIVE_MIN_WIDTH
                }
            })
            .collect();
        return SingleRowAllocation {
            widths,
            scrolling: true,
        };
    }

    let mut low = CHIP_INACTIVE_MIN_WIDTH;
    let mut high = natural_widths
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != active_index)
        .map(|(_, &width)| width)
        .fold(CHIP_INACTIVE_MIN_WIDTH, f32::max);
    for _ in 0..32 {
        let cap = (low + high) / 2.0;
        let used: f32 = natural_widths
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != active_index)
            .map(|(_, &width)| width.min(cap).max(CHIP_INACTIVE_MIN_WIDTH))
            .sum();
        if used <= inactive_budget {
            low = cap;
        } else {
            high = cap;
        }
    }
    let widths = natural_widths
        .iter()
        .enumerate()
        .map(|(index, &width)| {
            if Some(index) == active_index {
                width
            } else {
                width.min(low).max(CHIP_INACTIVE_MIN_WIDTH)
            }
        })
        .collect();
    SingleRowAllocation {
        widths,
        scrolling: false,
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::{kittest::Queryable, Harness};

    use super::*;

    #[test]
    fn window_cursor_follows_consecutive_hover_targets_without_clicking() {
        for native in [false, true] {
            let context = egui::Context::default();
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
            let frame = |events: Vec<egui::Event>, show_control: bool| {
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(window),
                        focused: !events
                            .iter()
                            .any(|event| matches!(event, egui::Event::WindowFocused(false))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let root = ui.new_child(
                            UiBuilder::new()
                                .id_salt("hover-transitions")
                                .max_rect(window),
                        );
                        if !native {
                            handle_resize_border(&root);
                        }
                        if show_control {
                            root.interact(
                                Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(80.0, 40.0)),
                                root.id().with("control"),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        }
                        root.interact(
                            Rect::from_min_size(egui::pos2(300.0, 100.0), vec2(80.0, 40.0)),
                            root.id().with("text"),
                            Sense::hover(),
                        )
                        .on_hover_cursor(CursorIcon::Text);
                        set_resize_border_cursor(&root, window, native);
                    },
                );
                output.textures_delta.clear();
                output.platform_output.cursor_icon
            };
            frame(Vec::new(), true);
            for (point, expected) in [
                (egui::pos2(1.0, 1.0), CursorIcon::ResizeNorthWest),
                (egui::pos2(600.0, 300.0), CursorIcon::Default),
                (egui::pos2(120.0, 120.0), CursorIcon::PointingHand),
                (egui::pos2(320.0, 120.0), CursorIcon::Text),
                (egui::pos2(799.0, 599.0), CursorIcon::ResizeSouthEast),
                (egui::pos2(600.0, 300.0), CursorIcon::Default),
            ] {
                let output = frame(vec![egui::Event::PointerMoved(point)], true);
                assert_eq!(output, expected, "native={native}, point={point:?}");
            }
            for focused in [false, true] {
                let output = frame(vec![egui::Event::WindowFocused(focused)], true);
                assert_eq!(
                    output,
                    CursorIcon::Default,
                    "activation cannot change the desired interior cursor"
                );
            }
            let output = frame(
                vec![
                    egui::Event::PointerGone,
                    egui::Event::PointerMoved(egui::pos2(120.0, 120.0)),
                ],
                true,
            );
            assert_eq!(output, CursorIcon::PointingHand);
            let output = frame(Vec::new(), false);
            assert_eq!(
                output,
                CursorIcon::Default,
                "removed hover target cannot retain its cursor"
            );
        }
    }

    #[test]
    fn window_resize_border_keeps_undecorated_drag_and_native_gesture_ownership_separate() {
        for native in [false, true] {
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 600.0))
                .build_ui_state(
                    move |ui, _: &mut ()| {
                        let window = ui.ctx().content_rect();
                        let mut root = ui.new_child(
                            UiBuilder::new().id_salt("owned-drag-root").max_rect(window),
                        );
                        root.set_clip_rect(window);
                        if !native {
                            handle_resize_border(&root);
                        }
                        set_resize_border_cursor(&root, window, native);
                    },
                    (),
                );
            harness.run();
            let began = |harness: &Harness<'_, ()>| {
                harness.output().viewport_output.values().any(|viewport| {
                    viewport.commands.iter().any(|command| {
                        matches!(
                            command,
                            egui::ViewportCommand::BeginResize(ResizeDirection::West)
                        )
                    })
                })
            };
            let from = egui::pos2(1.0, 300.0);
            harness.event(egui::Event::PointerMoved(from));
            harness.step();
            harness.event(egui::Event::PointerButton {
                pos: from,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
            let mut seen = began(&harness);
            let to = from + vec2(12.0, 0.0);
            harness.event(egui::Event::PointerMoved(to));
            harness.step();
            seen |= began(&harness);
            harness.event(egui::Event::PointerButton {
                pos: to,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
            seen |= began(&harness);
            assert_eq!(
                seen, !native,
                "native decorations keep OS gesture ownership"
            );
        }
    }

    #[test]
    fn window_resize_cursor_native_decorations_preserve_interiors_and_small_geometry() {
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
        let cases = [
            (
                window,
                Some(egui::pos2(1.0, 1.0)),
                CursorIcon::ResizeNorthWest,
            ),
            (
                window,
                Some(egui::pos2(12.0, 12.0)),
                CursorIcon::PointingHand,
            ),
            (
                window,
                Some(egui::pos2(12.0, 22.0)),
                CursorIcon::PointingHand,
            ),
            (
                window,
                Some(egui::pos2(40.0, 22.0)),
                CursorIcon::PointingHand,
            ),
            (
                window,
                Some(egui::pos2(65.0, 22.0)),
                CursorIcon::PointingHand,
            ),
            (
                window,
                Some(egui::pos2(400.0, 300.0)),
                CursorIcon::PointingHand,
            ),
            (window, None, CursorIcon::PointingHand),
            (
                Rect::from_min_size(egui::Pos2::ZERO, vec2(16.0, 16.0)),
                Some(egui::pos2(1.0, 1.0)),
                CursorIcon::PointingHand,
            ),
            (
                Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ZERO),
                Some(egui::Pos2::ZERO),
                CursorIcon::PointingHand,
            ),
            (
                Rect::from_min_size(egui::pos2(20.0, 30.0), vec2(300.0, 200.0)),
                Some(egui::pos2(319.0, 130.0)),
                CursorIcon::ResizeEast,
            ),
        ];
        for (window, pointer, expected) in cases {
            let context = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                events: pointer.map(egui::Event::PointerMoved).into_iter().collect(),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                set_resize_border_cursor(ui, window, true);
            });
            assert_eq!(
                output.platform_output.cursor_icon, expected,
                "window={window:?} pointer={pointer:?}"
            );
            assert!(!output.viewport_output.values().any(|viewport| viewport
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::BeginResize(_)))));
            output.textures_delta.clear();
        }
    }

    #[test]
    fn window_resize_cursor_keeps_owned_edges_over_background_and_disabled_controls() {
        #[derive(Default)]
        struct State {
            resize_owned_before_cursor: bool,
        }
        for disabled_close in [false, true] {
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 600.0))
                .build_ui_state(
                    move |ui, state: &mut State| {
                        let window = ui.ctx().content_rect();
                        let mut root = ui.new_child(
                            UiBuilder::new()
                                .id_salt("owned-edge-with-background")
                                .max_rect(window),
                        );
                        root.set_clip_rect(window);
                        // The resize interaction is above a genuine click+drag background.
                        root.interact(
                            window,
                            root.id().with("window-background"),
                            Sense::click_and_drag(),
                        );
                        handle_resize_border(&root);
                        if disabled_close {
                            let controls_rect = Rect::from_min_size(
                                window.min + vec2(0.0, CHROME_TOP_INSET),
                                vec2(window.width(), CHIP_HEIGHT_FULL),
                            );
                            root.scope_builder(
                                UiBuilder::new()
                                    .max_rect(controls_rect)
                                    .layout(Layout::right_to_left(Align::Center)),
                                |ui| {
                                    ui.disable();
                                    ui.add_space(CHROME_SIDE_INSET);
                                    controls::paint_close_icon(ui);
                                },
                            );
                        }
                        state.resize_owned_before_cursor = root
                            .ctx()
                            .read_response(root.id().with("chrome_resize_ne"))
                            .is_some_and(|response| response.hovered() || response.dragged());
                        set_resize_border_cursor(&root, window, false);
                    },
                    State::default(),
                );
            harness.run();
            let point = egui::pos2(788.0, 15.0);
            if disabled_close {
                assert!(harness.get_by_label("Close window").rect().contains(point));
            }
            harness.event(egui::Event::PointerMoved(point));
            harness.run();
            assert!(harness.state().resize_owned_before_cursor, "fixture must prove actual resize ownership before cursor feedback; disabled={disabled_close}");
            assert_eq!(harness.output().platform_output.cursor_icon, CursorIcon::ResizeNorthEast, "background/disabled control cannot suppress an otherwise-owned resize; disabled={disabled_close}");
        }
    }

    #[test]
    fn window_resize_cursor_preserves_overlapping_real_close_control_ownership() {
        #[derive(Default)]
        struct State {
            control_cursor: CursorIcon,
        }
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 600.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    let window = ui.ctx().content_rect();
                    let mut root =
                        ui.new_child(UiBuilder::new().id_salt("owned-edge-root").max_rect(window));
                    root.set_clip_rect(window);
                    handle_resize_border(&root);
                    let controls_rect = Rect::from_min_size(
                        window.min + vec2(0.0, CHROME_TOP_INSET),
                        vec2(window.width(), CHIP_HEIGHT_FULL),
                    );
                    root.scope_builder(
                        UiBuilder::new()
                            .max_rect(controls_rect)
                            .layout(Layout::right_to_left(Align::Center)),
                        |ui| {
                            ui.add_space(CHROME_SIDE_INSET);
                            controls::paint_close_icon(ui);
                        },
                    );
                    state.control_cursor = root.ctx().output(|output| output.cursor_icon);
                    set_resize_border_cursor(&root, window, false);
                },
                State::default(),
            );
        harness.run();
        let close = harness.get_by_label("Close window").rect();
        let corner = Rect::from_min_max(egui::pos2(784.0, 0.0), egui::pos2(800.0, 16.0));
        let overlap = close.intersect(corner);
        assert!(
            overlap.is_positive(),
            "production close layout must overlap the old corner square: {close:?}"
        );
        let point = overlap.center();
        harness.event(egui::Event::PointerMoved(point));
        harness.run();
        assert_eq!(
            harness.output().platform_output.cursor_icon,
            harness.state().control_cursor,
            "a topmost Close control keeps its own cursor, not a resize promise"
        );
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: point,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            // Viewport commands are one-shot output; inspect the event frame.
            harness.step();
        }
        assert!(harness
            .output()
            .viewport_output
            .values()
            .any(|output| output
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::Close))));
        assert!(!harness
            .output()
            .viewport_output
            .values()
            .any(|output| output
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::BeginResize(_)))));
    }

    #[test]
    fn a_document_state_is_three_different_shapes_not_three_colors() {
        // ADR 0034 §8: with the colour taken away, saved, edited, and
        // conflicted have to remain three visibly different chips.
        let markers = [
            ChipStatus::DocumentSaved.marker(),
            ChipStatus::DocumentUnsaved.marker(),
            ChipStatus::DocumentConflict.marker(),
        ];
        for (index, marker) in markers.iter().enumerate() {
            assert!(
                !markers[index + 1..].contains(marker),
                "{marker:?} is used for more than one document state"
            );
        }
    }

    #[test]
    fn only_a_document_puts_its_state_into_the_chip_name() {
        for status in [
            ChipStatus::DocumentSaved,
            ChipStatus::DocumentUnsaved,
            ChipStatus::DocumentConflict,
        ] {
            assert!(status.document_state().is_some());
        }
        for status in [
            ChipStatus::Connected,
            ChipStatus::Failed,
            ChipStatus::Exited,
            ChipStatus::Neutral,
        ] {
            assert!(status.document_state().is_none());
        }
    }

    #[test]
    fn accessible_labels_never_rely_on_color_alone() {
        for status in [
            ChipStatus::Connected,
            ChipStatus::Starting,
            ChipStatus::Reconnecting,
            ChipStatus::Disconnected,
            ChipStatus::AuthRequired,
            ChipStatus::Failed,
            ChipStatus::Exited,
        ] {
            assert!(!status.accessible_label().is_empty());
        }
        assert!(ChipStatus::Neutral.accessible_label().is_empty());
    }

    fn chip(id: u64, primary: &str) -> ChipViewModel {
        ChipViewModel {
            id: ChipId(id),
            panes: Vec::new(),
            primary: primary.to_owned(),
            recording: false,
            secondary: None,
            status: ChipStatus::Connected,
            closable: true,
            renamable: true,
            has_explicit_alias: false,
            movable_across_windows: true,
            quick_switch_number: None,
            has_unread_output: false,
        }
    }

    /// Drives one real pass with a window at `window`, a chip drag already in
    /// flight, and the pointer released at `released` in screen coordinates,
    /// returning whatever cross-window outcome the chrome resolved.
    fn release_drag_outside_window(chip: &ChipViewModel, released: Pos2) -> Option<ChromeAction> {
        let source = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
        let context = egui::Context::default();
        let mut footprints = tab_drag::WindowFootprints::default();
        footprints.insert(
            context.viewport_id(),
            tab_drag::WindowFootprint::for_test(
                source,
                Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 40.0)),
                &[(
                    chip.id,
                    Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 40.0)),
                )],
            ),
        );
        footprints.insert(
            egui::ViewportId::from_hash_of("other-window"),
            tab_drag::WindowFootprint::for_test(
                Rect::from_min_size(Pos2::new(500.0, 0.0), egui::vec2(400.0, 300.0)),
                Rect::from_min_size(Pos2::new(500.0, 0.0), egui::vec2(400.0, 40.0)),
                &[],
            ),
        );
        tab_drag::publish_footprints(&context, footprints);

        let mut input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(released),
                egui::Event::PointerButton {
                    pos: released,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..Default::default()
        };
        input.viewports.insert(
            context.viewport_id(),
            egui::ViewportInfo {
                inner_rect: Some(source),
                ..Default::default()
            },
        );

        let chips = std::slice::from_ref(chip);
        let mut action = None;
        let mut output = context.run_ui(input, |ui| {
            DragAndDrop::set_payload(ui.ctx(), chip.id);
            action = released_cross_window_drag(ui, chips);
        });
        // `TexturesDelta` panics if dropped with unapplied deltas, and this
        // test has no painter to apply them.
        output.textures_delta.clear();
        action
    }

    /// The control for the test below: an ordinary session chip released
    /// outside its window does detach into a window of its own (ADR 0033).
    #[test]
    fn a_movable_chip_released_outside_its_window_moves() {
        let action = release_drag_outside_window(&chip(1, "one"), Pos2::new(450.0, 500.0));

        assert!(
            matches!(
                action,
                Some(ChromeAction::MoveToWindow {
                    moved: ChipId(1),
                    target: None,
                    ..
                })
            ),
            "resolved: {action:?}"
        );
    }

    /// Launcher, Settings, and Profiles are per-window singletons, so they
    /// stay where they are no matter where they are released (ADR 0033).
    #[test]
    fn a_chip_that_cannot_leave_its_window_resolves_no_cross_window_move() {
        let singleton = ChipViewModel {
            movable_across_windows: false,
            ..chip(1, "Settings")
        };

        let action = release_drag_outside_window(&singleton, Pos2::new(450.0, 500.0));

        assert_eq!(action, None);
    }

    /// Harness state for headless UI-level coverage of `show()`: the chip
    /// row plus every `ChromeAction` observed across frames, so a test can
    /// drive real pointer/keyboard events and assert on the resulting
    /// gestures rather than reimplementing chrome logic.
    struct ChromeHarnessState {
        chips: Vec<ChipViewModel>,
        active: ChipId,
        layout: ChipLayout,
        observed: Vec<ChromeAction>,
        available_update: Option<&'static str>,
    }

    fn harness(state: ChromeHarnessState) -> Harness<'static, ChromeHarnessState> {
        Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            // A small step_dt keeps synthetic per-frame time increments (see
            // `Harness::step`, which advances the simulated clock once per
            // queued input event) from accidentally exceeding egui's
            // real-time-based double-click window in tests that simulate a
            // double click across several separate events/frames.
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        state.available_update,
                    );
                    state.observed.extend(actions);
                },
                state,
            )
    }

    #[test]
    fn clicking_a_chip_label_emits_an_activate_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label("two").click();
        harness.run();

        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::Activate(ChipId(2))));
    }

    #[test]
    fn chip_context_menu_targets_inactive_chip_without_activating_it() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two"), chip(3, "three")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        harness.get_by_label("two chip").click_secondary();
        harness.run();
        assert!(harness.query_by_label("Rename session").is_some());
        assert!(harness.query_by_label("Move left").is_some());
        assert!(harness.query_by_label("Move right").is_some());
        assert!(harness.query_by_label("Close session").is_some());
        assert!(!harness
            .state()
            .observed
            .contains(&ChromeAction::Activate(ChipId(2))));

        harness.get_by_label("Move right").click();
        harness.run();
        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::MoveRight(ChipId(2))));
        assert!(!harness
            .state()
            .observed
            .contains(&ChromeAction::Activate(ChipId(2))));
    }

    #[test]
    fn session_alias_context_menu_reset_targets_only_an_explicit_inactive_override() {
        let mut renamed = chip(2, "Custom");
        renamed.has_explicit_alias = true;
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "Default"), renamed],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        harness.get_by_label("Default chip").click_secondary();
        harness.run();
        assert!(harness.query_by_label("Use default name").is_none());
        harness.key_press(Key::Escape);
        harness.run();
        harness.get_by_label("Custom chip").click_secondary();
        harness.run();
        harness.get_by_label("Use default name").click();
        harness.run();
        assert!(harness
            .state()
            .observed
            .iter()
            .any(|action| matches!(action, ChromeAction::UseDefaultName { id: ChipId(2), .. })));
        assert!(!harness
            .state()
            .observed
            .contains(&ChromeAction::Activate(ChipId(2))));
        assert!(!harness
            .state()
            .observed
            .iter()
            .any(|action| matches!(action, ChromeAction::Rename { .. })));
    }

    #[test]
    fn chip_context_menu_omits_moves_at_edges() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        harness.get_by_label("one chip").click_secondary();
        harness.run();
        assert!(harness.query_by_label("Move left").is_none());
        assert!(harness.query_by_label("Move right").is_some());
    }

    #[test]
    fn chip_context_menu_escape_closes_without_emitting_an_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        harness.get_by_label("two chip").click_secondary();
        harness.run();
        assert!(harness.query_by_label("Rename session").is_some());

        harness.key_press(Key::Escape);
        harness.run();

        assert!(harness.query_by_label("Rename session").is_none());
        assert!(harness.state().observed.is_empty());
    }

    #[test]
    fn chip_context_menu_item_is_keyboard_activatable() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        harness.get_by_label("two chip").click_secondary();
        harness.run();
        harness.get_by_label("Move left").focus();
        harness.run();

        harness.key_press(Key::Enter);
        harness.run();

        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::MoveLeft(ChipId(2))));
    }

    #[test]
    fn chrome_row_stays_a_compact_band_even_with_a_tall_available_area() {
        // Regression test: the chrome row's top-level layout previously
        // switched from plain `ui.horizontal` (`Align::Center`) to an
        // `Align::Min` layout (via `with_layout`/`horizontal_top`) directly
        // on the incoming `ui`, to top-align the "+ Launcher" control with
        // the chip row. That fixed their alignment but, empirically, an
        // `Align::Min` top-level layout here hands the *entire* remaining
        // panel height down through to the trailing icon controls' nested
        // `Align::Center` sub-layout (instead of just this row's compact
        // content height) — landing the icons roughly mid-window instead of
        // near the top, and (in the real app, where `ui.separator()` and
        // the terminal view are added to the same `ui` right after
        // `chrome::show` returns) leaving no vertical room for them. Only
        // plain `Align::Center` at the very top level avoids this; the
        // launcher/chip alignment fix is instead scoped to a narrower
        // `Align::Min` sub-layout around just those two elements.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 900.0))
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                    // Mirrors `app.rs`'s `ui_content`, which adds
                    // `ui.separator()` immediately after `chrome::show`.
                    ui.separator();
                },
                ChromeHarnessState {
                    chips: vec![chip(1, "one"), chip(2, "two")],
                    active: ChipId(1),
                    layout: ChipLayout::Wrap,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        let chip_rect = harness.get_by_label("one chip").rect();
        assert!(
            chip_rect.top() < 20.0,
            "expected the chip row to sit at the top of a tall panel, got {chip_rect:?}"
        );

        let search_rect = harness.get_by_label_contains("Command palette").rect();
        assert!(
            search_rect.bottom() < 100.0,
            "expected the trailing icon controls to stay within the compact chip-row band \
             rather than centering within the full panel height, got {search_rect:?}"
        );
    }

    #[test]
    fn chip_row_never_overlaps_the_trailing_icon_controls_on_a_narrow_window() {
        // Regression test: on a narrow window, the wrapped chip row
        // previously computed its wrap width from the *full* remaining row
        // width (unaware the trailing icon controls still needed to be
        // painted as its sibling), so its bounding box could extend under -
        // rather than stop clear of - the search/panel/overflow icons.
        // `ChipLayout::SingleRowScroll` is not covered here: a horizontally
        // scrolled chip can legitimately report an off-screen logical rect
        // past the visible viewport (that's the scrolling mechanism doing
        // its job, not an overlap bug), so per-chip rect assertions don't
        // apply there the same way.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 300.0))
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                },
                ChromeHarnessState {
                    chips: vec![
                        chip(1, "one"),
                        chip(2, "two"),
                        chip(3, "three"),
                        chip(4, "four"),
                    ],
                    active: ChipId(1),
                    layout: ChipLayout::Wrap,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        let search_rect = harness.get_by_label_contains("Command palette").rect();
        for label in ["one chip", "two chip", "three chip", "four chip"] {
            let chip_rect = harness.get_by_label(label).rect();
            assert!(
                chip_rect.right() <= search_rect.left() + 1.0,
                "expected {label}'s rect ({chip_rect:?}) to stay clear of the search icon \
                 ({search_rect:?})"
            );
        }
    }

    #[test]
    fn single_row_layout_shrinks_chips_before_falling_back_to_a_scrollbar() {
        let chips: Vec<ChipViewModel> = (1..=4)
            .map(|id| {
                chip(
                    id,
                    &format!("workspace-session-number-{id}-long-descriptive-name"),
                )
            })
            .collect();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                },
                ChromeHarnessState {
                    chips,
                    active: ChipId(1),
                    layout: ChipLayout::SingleRowScroll,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        let focused_rect = harness
            .get_by_label("workspace-session-number-1-long-descriptive-name chip")
            .rect();
        assert!(
            (focused_rect.width() - CHIP_MAX_WIDTH).abs() < 0.01,
            "focused chip must retain its normal width, got {focused_rect:?}"
        );
        assert!(harness.query_by_label("Scroll chips left").is_none());
        assert!(harness.query_by_label("Scroll chips right").is_none());

        let window_right = 900.0;
        for id in 2..=4 {
            let label = format!("workspace-session-number-{id}-long-descriptive-name chip");
            let chip_rect = harness.get_by_label(&label).rect();
            assert!(
                chip_rect.right() <= window_right,
                "expected {label}'s rect ({chip_rect:?}) to stay within the \
                 {window_right}-wide window instead of overflowing into a \
                 scrolled-away area"
            );
            assert!(
                (CHIP_INACTIVE_MIN_WIDTH..CHIP_MAX_WIDTH).contains(&chip_rect.width()),
                "expected inactive {label} to absorb the shortage without \
                 reaching overflow, got {chip_rect:?}"
            );
        }
    }

    #[test]
    fn non_scrolling_single_row_places_new_session_next_to_last_chip() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(752.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[chip(1, "one"), chip(2, "two"), chip(3, "three")],
                    ChipId(3),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    true,
                    false,
                    None,
                );
            });
        harness.run();

        assert!(harness.query_by_label("Scroll chips left").is_none());
        let last_chip = harness.get_by_label("three chip").rect();
        let new_session = harness.get_by_label("New tab").rect();
        assert_eq!(new_session.left() - last_chip.right(), 8.0);
    }

    #[test]
    fn activating_an_offscreen_chip_scrolls_it_into_view_in_single_row_layout() {
        let chips: Vec<ChipViewModel> = (1..=12)
            .map(|id| chip(id, &format!("session-{id}-with-a-long-descriptive-name")))
            .collect();
        let window_width = 360.0;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(window_width, 200.0))
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                },
                ChromeHarnessState {
                    chips,
                    active: ChipId(1),
                    layout: ChipLayout::SingleRowScroll,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        // Sanity check this test actually exercises the scroll fallback:
        // the last chip must start out beyond the window, unreachable
        // without scrolling.
        let last_label = "session-12-with-a-long-descriptive-name chip";
        let before = harness.get_by_label(last_label).rect();
        assert!(
            before.left() >= window_width,
            "expected the last chip to start out past the fold ({before:?}) so this test \
             actually exercises the scroll-into-view behavior"
        );
        assert!(harness.query_by_label("Scroll chips left").is_some());
        assert!(harness.query_by_label("Scroll chips right").is_some());
        let first_label = "session-1-with-a-long-descriptive-name chip";
        let first_before = harness.get_by_label(first_label).rect();
        harness.get_by_label("Scroll chips right").click();
        harness.run();
        harness.run();
        let first_after = harness.get_by_label(first_label).rect();
        assert!(
            first_after.left() < first_before.left(),
            "right scroll affordance must move chip content left, got \
             before={first_before:?}, after={first_after:?}"
        );

        harness.state_mut().active = ChipId(12);
        // `scroll_to_me` schedules an animated scroll rather than jumping
        // instantly; a handful of frames lets it settle.
        for _ in 0..30 {
            harness.run();
        }

        let after = harness.get_by_label(last_label).rect();
        let visible_left = harness.get_by_label("Scroll chips left").rect().right();
        let visible_right = harness.get_by_label("Scroll chips right").rect().left();
        assert!(
            after.left() >= visible_left - 1.0 && after.right() <= visible_right + 1.0,
            "expected activating {last_label} to scroll it back into the \
             visible chip viewport {visible_left}..{visible_right}, got {after:?}"
        );
        let expected_active_width = CHIP_MAX_WIDTH.min(visible_right - visible_left);
        assert!(
            (after.width() - expected_active_width).abs() < 0.01,
            "newly focused chip must expand to the largest fully visible \
             width, got {after:?}"
        );
        let old_focused = harness
            .get_by_label("session-1-with-a-long-descriptive-name chip")
            .rect();
        assert!(
            (old_focused.width() - CHIP_INACTIVE_MIN_WIDTH).abs() < 0.01,
            "scroll fallback must retain the old chip's compacted inactive \
             width, got {old_focused:?}"
        );
    }

    #[test]
    fn scrolling_compact_chips_keep_the_non_scrolling_row_baseline() {
        let chips: Vec<ChipViewModel> = (1..=8)
            .map(|id| chip(id, &format!("session-{id}-with-a-long-descriptive-name")))
            .collect();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 200.0))
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        false,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                },
                ChromeHarnessState {
                    chips,
                    active: ChipId(1),
                    layout: ChipLayout::SingleRowScroll,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        assert!(harness.query_by_label("Scroll chips left").is_some());
        let chip_rect = harness
            .get_by_label("session-1-with-a-long-descriptive-name chip")
            .rect();
        let scroll_control_rect = harness.get_by_label("Scroll chips left").rect();
        assert_eq!(chip_rect.height(), CHIP_HEIGHT_COMPACT);
        assert_eq!(chip_rect.top(), scroll_control_rect.top());
        assert_eq!(chip_rect.bottom(), scroll_control_rect.bottom());
    }

    #[test]
    fn inactive_chips_can_use_the_approved_narrow_natural_width() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::SingleRowScroll,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        let focused = harness.get_by_label("one chip").rect();
        let inactive = harness.get_by_label("two chip").rect();
        assert_eq!(focused.width(), CHIP_FOCUSED_MIN_WIDTH);
        assert_eq!(inactive.width(), CHIP_INACTIVE_MIN_WIDTH);
    }

    #[test]
    fn narrow_single_row_collapses_optional_controls_into_overflow() {
        let chips = (1..=6)
            .map(|id| chip(id, &format!("long-session-name-{id}")))
            .collect();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 200.0))
            .with_step_dt(0.01)
            .build_ui_state(
                |ui, state: &mut ChromeHarnessState| {
                    let actions = show(
                        ui,
                        &state.chips,
                        state.active,
                        false,
                        true,
                        state.layout,
                        true,
                        false,
                        None,
                    );
                    state.observed.extend(actions);
                },
                ChromeHarnessState {
                    chips,
                    active: ChipId(1),
                    layout: ChipLayout::SingleRowScroll,
                    observed: Vec::new(),
                    available_update: None,
                },
            );
        harness.run();

        assert!(harness
            .query_by_label_contains("Command palette (")
            .is_none());
        assert!(harness.query_by_label("Toggle session inspector").is_none());
        let new_session = harness.get_by_label("New tab").rect();
        let overflow = harness.get_by_label("More actions").rect();
        assert!(
            new_session.left() >= 0.0 && new_session.right() <= overflow.left(),
            "New Session must remain fixed and visible before Overflow, got \
             new={new_session:?}, overflow={overflow:?}"
        );
        harness.get_by_label("More actions").click();
        harness.run();
        assert!(harness.query_by_label("Command palette").is_some());
        assert!(harness.query_by_label("Session inspector").is_some());
    }

    #[test]
    fn a_single_wide_chip_renders_at_its_natural_width_not_stuck_at_the_minimum() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(
                1,
                "a-very-long-session-label-that-should-need-more-than-min-width",
            )],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        let chip_rect = harness
            .get_by_label("a-very-long-session-label-that-should-need-more-than-min-width chip")
            .rect();
        assert!(
            chip_rect.width() > CHIP_FOCUSED_MIN_WIDTH,
            "expected the chip's natural width ({chip_rect:?}) to exceed \
             its focused minimum ({CHIP_FOCUSED_MIN_WIDTH})"
        );
    }

    fn allocation_for_chip_budget(
        natural: &[f32],
        active_index: usize,
        chip_budget: f32,
    ) -> SingleRowAllocation {
        let spacing = 8.0;
        let available = chip_budget + chip_row_end_target_width() + spacing * natural.len() as f32;
        allocate_single_row_widths(natural, Some(active_index), available, spacing)
    }

    #[test]
    fn single_row_keeps_natural_widths_when_they_fit() {
        let natural = vec![184.0, 136.0, 136.0, 80.0];
        let allocation = allocation_for_chip_budget(&natural, 0, natural.iter().sum());
        assert_eq!(allocation.widths, natural);
        assert!(!allocation.scrolling);
    }

    #[test]
    fn focused_chip_priority_is_identical_at_both_vertical_densities() {
        fn widths(show_session_details: bool) -> Vec<f32> {
            let chips: Vec<_> = (1..=4)
                .map(|id| {
                    chip(
                        id,
                        &format!("workspace-session-number-{id}-long-descriptive-name"),
                    )
                })
                .collect();
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 200.0))
                .build_ui(move |ui| {
                    show(
                        ui,
                        &chips,
                        ChipId(1),
                        false,
                        true,
                        ChipLayout::SingleRowScroll,
                        show_session_details,
                        false,
                        None,
                    );
                });
            harness.run();
            (1..=4)
                .map(|id| {
                    harness
                        .get_by_label(&format!(
                            "workspace-session-number-{id}-long-descriptive-name chip"
                        ))
                        .rect()
                        .width()
                })
                .collect()
        }

        for measured in [widths(true), widths(false)] {
            assert!((measured[0] - CHIP_MAX_WIDTH).abs() < 0.01);
            assert!(measured[1..].iter().all(|width| *width < CHIP_MAX_WIDTH));
        }
    }

    #[test]
    fn single_row_compacts_only_inactive_chips_with_water_filling() {
        let natural = vec![184.0, 136.0, 136.0, 80.0, 80.0];
        let allocation = allocation_for_chip_budget(&natural, 0, 184.0 + 84.0 + 84.0 + 80.0 + 80.0);

        assert!(!allocation.scrolling);
        assert_eq!(allocation.widths[0], 184.0);
        assert!((allocation.widths[1] - 84.0).abs() < 0.01);
        assert!((allocation.widths[2] - 84.0).abs() < 0.01);
        assert_eq!(allocation.widths[3], 80.0);
        assert_eq!(allocation.widths[4], 80.0);
    }

    #[test]
    fn single_row_scrolls_only_after_every_inactive_chip_reaches_minimum() {
        let natural = vec![184.0, 136.0, 136.0, 80.0, 80.0];
        let threshold = 184.0 + CHIP_INACTIVE_MIN_WIDTH * 4.0;

        let at_threshold = allocation_for_chip_budget(&natural, 0, threshold);
        assert!(!at_threshold.scrolling);
        assert_eq!(at_threshold.widths[0], 184.0);
        assert!(at_threshold.widths[1..]
            .iter()
            .all(|width| (*width - CHIP_INACTIVE_MIN_WIDTH).abs() < 0.01));

        let below_threshold = allocation_for_chip_budget(&natural, 0, threshold - 1.0);
        assert!(below_threshold.scrolling);
        assert_eq!(below_threshold.widths[0], 184.0);
        assert!(below_threshold.widths[1..]
            .iter()
            .all(|width| (*width - CHIP_INACTIVE_MIN_WIDTH).abs() < 0.01));
    }

    #[test]
    fn changing_focus_protects_the_new_focused_chip_not_the_old_one() {
        let natural = vec![184.0, 160.0, 136.0, 136.0];
        let budget = 184.0 + 100.0 * 3.0;
        let first = allocation_for_chip_budget(&natural, 0, budget);
        let second = allocation_for_chip_budget(&natural, 1, budget);

        assert_eq!(first.widths[0], 184.0);
        assert!(first.widths[1] < 160.0);
        assert_eq!(second.widths[1], 160.0);
        assert!(second.widths[0] < 184.0);
    }

    #[test]
    fn removing_chips_allows_remaining_chips_to_grow_back_to_natural_width() {
        let crowded = vec![184.0, 160.0, 150.0, 140.0];
        let budget = 184.0 + 100.0 * 3.0;
        let before = allocation_for_chip_budget(&crowded, 0, budget);
        assert!(before.widths[1] < crowded[1]);

        let fewer = vec![184.0, 160.0];
        let after = allocation_for_chip_budget(&fewer, 0, budget);
        assert_eq!(after.widths, fewer);
        assert!(!after.scrolling);
    }

    #[test]
    fn clicking_a_chip_close_button_emits_a_close_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            // Only the active chip ever shows a close button
            // (`docs/gui-design.md`): inactive chips have no close
            // affordance, even on hover.
            active: ChipId(2),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        // The chip's own background footprint is always present, so its
        // rect can be queried directly. The close button is laid out flush
        // with the chip's top-right corner (`paint_chip`/
        // `paint_chip_primary`'s right-to-left first line).
        let bg_rect = harness.get_by_label("two chip").rect();
        let target = bg_rect.right_top() + egui::vec2(-11.0, 11.0);
        harness.event(egui::Event::PointerMoved(target));
        harness.event(egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        harness.event(egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });
        harness.run();

        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::Close(ChipId(2))));
    }

    #[test]
    fn hiding_session_details_suppresses_every_chip_secondary_line() {
        // Regression test for `docs/gui-design.md` "Show session details in
        // chips": turning the preference off must hide the secondary detail
        // line on every chip (not just the active one), even though the
        // caller's own `ChipViewModel`s still carry `secondary` values.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[
                        ChipViewModel {
                            secondary: Some("Launcher".to_owned()),
                            ..chip(1, "one")
                        },
                        ChipViewModel {
                            secondary: Some("Local · macOS".to_owned()),
                            ..chip(2, "two")
                        },
                    ],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::Wrap,
                    false,
                    false,
                    None,
                );
            });
        harness.run();

        assert!(harness.query_by_label("Launcher").is_none());
        assert!(harness.query_by_label("Local · macOS").is_none());
        assert!(harness.query_by_label("one").is_some());
        assert!(harness.query_by_label("two").is_some());
    }

    #[test]
    fn showing_session_details_still_paints_every_chip_secondary_line() {
        // Companion to the test above: the default (on) preference must
        // keep painting secondary text exactly as before this preference
        // existed.
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[ChipViewModel {
                        secondary: Some("Launcher".to_owned()),
                        ..chip(1, "one")
                    }],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::Wrap,
                    true,
                    false,
                    None,
                );
            });
        harness.run();

        assert!(harness.query_by_label("Launcher").is_some());
    }

    #[test]
    fn hiding_session_details_shrinks_chip_height_and_the_chrome_band() {
        // Regression test: turning "Show session details in chips" off is
        // meant to yield a narrower top chrome band (a single-line chip
        // row), not just hide the secondary text while chips keep their
        // old two-line footprint.
        fn chip_height_with(show_session_details: bool) -> f32 {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 200.0))
                .build_ui(|ui| {
                    show(
                        ui,
                        &[chip(1, "one")],
                        ChipId(1),
                        false,
                        true,
                        ChipLayout::Wrap,
                        show_session_details,
                        false,
                        None,
                    );
                });
            harness.run();
            harness.get_by_label("one chip").rect().height()
        }

        let full = chip_height_with(true);
        let compact = chip_height_with(false);
        assert!(
            compact < full,
            "compact chip height ({compact}) must be shorter than the \
             two-line height ({full})"
        );
        assert_eq!(full, CHIP_HEIGHT_FULL);
        assert_eq!(compact, CHIP_HEIGHT_COMPACT);
        assert!(
            chrome_band_center_from_top(false) < chrome_band_center_from_top(true),
            "the chrome band's own vertical center must follow the shorter \
             compact chip row too"
        );
    }

    #[test]
    fn compact_chip_primary_line_is_vertically_centered() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[chip(1, "one")],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    false,
                    false,
                    None,
                );
            });
        harness.run();

        let chip_rect = harness.get_by_label("one chip").rect();
        let label_rect = harness.get_by_label("one").rect();
        assert!(
            (label_rect.center().y - chip_rect.center().y).abs() <= 1.0,
            "compact title must be vertically centered, got label={label_rect:?}, \
             chip={chip_rect:?}"
        );
    }

    #[test]
    fn close_button_stays_vertically_centered_in_both_full_and_compact_chip_heights() {
        // Regression test: the close ("X") button used to be positioned
        // with a fixed inset from the chip's *top* edge, so it stayed
        // pinned near the top of the taller two-line chip height even
        // after the chip shrank to `CHIP_HEIGHT_COMPACT` in single-line
        // mode - visibly off-center rather than tracking the shorter box.
        fn close_and_chip_rects(show_session_details: bool) -> (egui::Rect, egui::Rect) {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(900.0, 200.0))
                .build_ui(|ui| {
                    show(
                        ui,
                        &[chip(1, "one")],
                        ChipId(1),
                        false,
                        true,
                        ChipLayout::Wrap,
                        show_session_details,
                        false,
                        None,
                    );
                });
            harness.run();
            (
                harness.get_by_label("Close").rect(),
                harness.get_by_label("one chip").rect(),
            )
        }

        for show_session_details in [true, false] {
            let (close_rect, chip_rect) = close_and_chip_rects(show_session_details);
            let close_center = close_rect.center().y;
            let chip_center = chip_rect.center().y;
            assert!(
                (close_center - chip_center).abs() <= 1.0,
                "close button center ({close_center}) must track the chip's \
                 own vertical center ({chip_center}) when \
                 show_session_details={show_session_details}"
            );
        }
    }

    #[test]
    fn chip_secondary_line_stays_clear_of_the_close_button() {
        // Regression test: the secondary line (e.g. "Awaiting SSH
        // password") used to lay out at the chip's full width, unaware
        // that the primary line above it was reserving space for the
        // close button, so a long secondary string could visually run
        // under/behind the close button instead of truncating before it.
        let mut harness = harness(ChromeHarnessState {
            chips: vec![ChipViewModel {
                secondary: Some("Awaiting SSH password authentication".to_owned()),
                ..chip(1, "one")
            }],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        let close_rect = harness.get_by_label("Close").rect();
        let secondary_rect = harness
            .get_by_label_contains("Awaiting SSH password")
            .rect();
        assert!(
            secondary_rect.right() <= close_rect.left() + 1.0,
            "expected the secondary line ({secondary_rect:?}) to stay clear of the close \
             button ({close_rect:?})"
        );
    }

    #[test]
    fn inline_new_chip_button_emits_a_new_tab_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label("New tab").click();
        harness.run();

        assert!(harness.state().observed.contains(&ChromeAction::NewTab));
    }

    #[test]
    fn search_icon_emits_a_toggle_palette_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label_contains("Command palette").click();
        harness.run();

        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::TogglePalette));
    }

    #[test]
    fn overflow_menu_settings_entry_emits_an_open_settings_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label("More actions").click();
        harness.run();
        harness.get_by_label("Open Settings").click();
        harness.run();

        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::OpenSettings));
    }

    #[test]
    fn an_available_update_names_itself_on_the_overflow_control() {
        // The badge dot is the eye-catcher, but the news also has to reach a
        // screen reader, so the control's own label carries it.
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: Some("0.3.0"),
        });
        harness.run();

        let label = "More actions (fesTerm 0.3.0 available)";
        assert!(harness.query_by_label("More actions").is_none());
        harness.get_by_label(label).click();
        harness.run();
        harness.get_by_label("Update to fesTerm 0.3.0…").click();
        harness.run();

        assert!(harness.state().observed.contains(&ChromeAction::OpenAbout));
    }

    #[test]
    fn without_an_available_update_the_overflow_menu_offers_no_update_entry() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label("More actions").click();
        harness.run();

        assert!(harness.query_by_label("Update to fesTerm 0.3.0…").is_none());
    }

    #[test]
    fn inspector_toggle_emits_a_toggle_inspector_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });

        harness.get_by_label("More actions").click();
        harness.run();
        harness.get_by_label("Session inspector").click();
        harness.run();

        assert!(
            harness
                .state()
                .observed
                .contains(&ChromeAction::ToggleInspector),
            "{:?}",
            harness.state().observed
        );
    }

    #[test]
    fn dragging_one_chip_onto_another_emits_a_reorder_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two"), chip(3, "three")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        // Whole-chip press-and-hold drag: no separate handle. Press just
        // inside the chip's left padding strip, clear of the status dot,
        // label, and close button sub-widgets, so the press unambiguously
        // starts a drag on the chip's own background rather than
        // activating or closing it.
        let one_rect = harness.get_by_label("one chip").rect();
        let from = one_rect.left_center() + egui::vec2(3.0, 0.0);
        let to_rect = harness.get_by_label("three chip").rect();
        let to = to_rect.left_center() + egui::vec2(3.0, 0.0);

        // Drag "one" onto "three": press, move past the drag threshold over
        // several frames, then release on the target chip.
        harness.drag_at(from);
        harness.run();
        let steps = 8;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            harness.hover_at(from + (to - from) * t);
            harness.run();
        }
        harness.drop_at(to);
        harness.run();

        assert!(
            harness.state().observed.iter().any(|action| matches!(
                action,
                ChromeAction::Reorder {
                    moved: ChipId(1),
                    before: Some(ChipId(3)),
                }
            )),
            "observed actions: {:?}",
            harness.state().observed
        );
    }

    /// The screen position a platform would report for the harness window,
    /// and a sibling window sitting directly below it. Drag tests need both
    /// because a cross-window drop is resolved in screen coordinates
    /// (ADR 0033), which only exist once a window knows where it is.
    const HARNESS_WINDOW: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(900.0, 200.0));
    const SIBLING_WINDOW: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(0.0, 300.0), egui::pos2(900.0, 500.0));

    fn sibling_viewport() -> egui::ViewportId {
        egui::ViewportId::from_hash_of("sibling-window")
    }

    /// Tells the harness where its window is, and publishes a sibling window
    /// below it with two chips of its own, exactly as the composition root
    /// does once per pass.
    fn with_sibling_window(harness: &mut Harness<'static, ChromeHarnessState>) {
        harness.input_mut().viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                inner_rect: Some(HARNESS_WINDOW),
                ..Default::default()
            },
        );
        let mut footprints = tab_drag::WindowFootprints::default();
        footprints.insert(
            egui::ViewportId::ROOT,
            tab_drag::WindowFootprint::for_test(
                HARNESS_WINDOW,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(900.0, 40.0)),
                &[],
            ),
        );
        footprints.insert(
            sibling_viewport(),
            tab_drag::WindowFootprint::for_test(
                SIBLING_WINDOW,
                egui::Rect::from_min_max(egui::pos2(0.0, 300.0), egui::pos2(900.0, 340.0)),
                &[
                    (
                        ChipId(90),
                        egui::Rect::from_min_max(egui::pos2(0.0, 300.0), egui::pos2(100.0, 340.0)),
                    ),
                    (
                        ChipId(91),
                        egui::Rect::from_min_max(
                            egui::pos2(100.0, 300.0),
                            egui::pos2(200.0, 340.0),
                        ),
                    ),
                ],
            ),
        );
        tab_drag::publish_footprints(&harness.ctx, footprints);
    }

    /// Presses inside a chip's left padding strip - clear of its status dot,
    /// label, and close button - then moves in steps past the drag threshold
    /// and releases at `to`, the same real gesture
    /// `dragging_one_chip_onto_another_emits_a_reorder_action` performs.
    fn drag_chip(harness: &mut Harness<'static, ChromeHarnessState>, label: &str, to: egui::Pos2) {
        let from = harness.get_by_label(label).rect().left_center() + egui::vec2(3.0, 0.0);
        harness.drag_at(from);
        harness.run();
        let steps = 8;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            harness.hover_at(from + (to - from) * t);
            harness.run();
        }
        harness.drop_at(to);
        harness.run();
    }

    /// A drag that ends over another window's chip is a move into that
    /// window, inserted where it was dropped - not a reorder, and not a
    /// detach (ADR 0033).
    #[test]
    fn dragging_a_chip_onto_another_windows_chip_row_emits_a_move_to_that_window() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two"), chip(3, "three")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        with_sibling_window(&mut harness);

        // Over the sibling window's *second* chip.
        drag_chip(&mut harness, "one chip", egui::pos2(150.0, 320.0));

        assert!(
            harness.state().observed.iter().any(|action| action
                == &ChromeAction::MoveToWindow {
                    moved: ChipId(1),
                    target: Some(sibling_viewport()),
                    before: Some(ChipId(91)),
                    screen_position: egui::pos2(150.0, 320.0),
                }),
            "observed actions: {:?}",
            harness.state().observed
        );
    }

    /// Released past every window, the same gesture asks for a window of its
    /// own instead.
    #[test]
    fn dragging_a_chip_clear_of_every_window_emits_a_detach() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        with_sibling_window(&mut harness);

        // Between the two windows: over neither.
        drag_chip(&mut harness, "one chip", egui::pos2(400.0, 250.0));

        assert!(
            harness.state().observed.iter().any(|action| action
                == &ChromeAction::MoveToWindow {
                    moved: ChipId(1),
                    target: None,
                    before: None,
                    screen_position: egui::pos2(400.0, 250.0),
                }),
            "observed actions: {:?}",
            harness.state().observed
        );
    }

    /// A drag that stays inside its own window remains a reorder, and must
    /// not also be reported as a move out of the window.
    #[test]
    fn dragging_a_chip_within_its_own_window_never_emits_a_move_to_another_window() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two"), chip(3, "three")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        with_sibling_window(&mut harness);

        let target = harness.get_by_label("three chip").rect().left_center() + egui::vec2(3.0, 0.0);
        drag_chip(&mut harness, "one chip", target);

        assert!(
            harness
                .state()
                .observed
                .iter()
                .any(|action| matches!(action, ChromeAction::Reorder { .. })),
            "observed actions: {:?}",
            harness.state().observed
        );
        assert!(
            !harness
                .state()
                .observed
                .iter()
                .any(|action| matches!(action, ChromeAction::MoveToWindow { .. })),
            "observed actions: {:?}",
            harness.state().observed
        );
    }

    #[test]
    fn dragging_from_the_title_label_reorders_instead_of_moving_the_window() {
        // Regression test: pressing on the chip's *title* text used to be
        // able to fall through the label's own `Sense::click()` widget to
        // the chrome row's native-window-drag region instead of the chip's
        // own reorder-drag, unlike starting the same drag from the
        // secondary line or the chip's padding, which always worked
        // (`dragging_one_chip_onto_another_emits_a_reorder_action`). The
        // title label now senses only hover, so `bg_response` uncontested
        // owns both click and drag over its pixels too.
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one"), chip(2, "two"), chip(3, "three")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        let from = harness.get_by_label("one").rect().center();
        let to_rect = harness.get_by_label("three chip").rect();
        let to = to_rect.left_center() + egui::vec2(3.0, 0.0);

        harness.drag_at(from);
        harness.run();
        let mut start_drag_sent = harness.output().viewport_output.values().any(|vp| {
            vp.commands
                .iter()
                .any(|cmd| matches!(cmd, egui::ViewportCommand::StartDrag))
        });
        let steps = 8;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            harness.hover_at(from + (to - from) * t);
            harness.run();
            start_drag_sent |= harness.output().viewport_output.values().any(|vp| {
                vp.commands
                    .iter()
                    .any(|cmd| matches!(cmd, egui::ViewportCommand::StartDrag))
            });
        }
        harness.drop_at(to);
        harness.run();

        assert!(
            !start_drag_sent,
            "dragging from the title label should never move the native window"
        );
        assert!(
            harness.state().observed.iter().any(|action| matches!(
                action,
                ChromeAction::Reorder {
                    moved: ChipId(1),
                    before: Some(ChipId(3)),
                }
            )),
            "observed actions: {:?}",
            harness.state().observed
        );
    }

    #[test]
    fn double_clicking_a_renamable_chip_and_committing_emits_a_rename_action() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![chip(1, "one")],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        // Two clicks queued before a single `run()` land within one
        // frame's input batch, which egui's own double-click-timing check
        // (based on the frame's shared `now`) treats as a double click.
        let label_rect = harness.get_by_label("one").rect();
        let center = label_rect.center();
        let click = |harness: &Harness<'_, ChromeHarnessState>| {
            harness.event(egui::Event::PointerMoved(center));
            harness.event(egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            });
            harness.event(egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            });
        };
        click(&harness);
        harness.run();
        click(&harness);
        harness.run();

        harness.event(egui::Event::Text("renamed".to_owned()));
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        // Losing focus (Enter doesn't itself blur a single-line TextEdit in
        // every backend) is what actually commits; force it in case Enter
        // alone didn't yield `lost_focus()` this run.
        harness.run();

        assert!(
            harness.state().observed.iter().any(|action| matches!(
                action,
                ChromeAction::Rename { id: ChipId(1), name } if !name.is_empty()
            )),
            "observed actions: {:?}",
            harness.state().observed
        );
        assert!(harness
            .state()
            .observed
            .iter()
            .any(|action| matches!(action, ChromeAction::RenameStarted { .. })));
        assert!(harness
            .state()
            .observed
            .contains(&ChromeAction::RenameFinished));
    }

    #[test]
    fn recording_marker_does_not_become_part_of_the_renamed_session() {
        let mut recording = chip(1, "one");
        recording.recording = true;
        let mut harness = harness(ChromeHarnessState {
            chips: vec![recording],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();
        let center = harness.get_by_label("[REC] one").rect().center();
        for _ in 0..2 {
            harness.event(egui::Event::PointerMoved(center));
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                });
            }
            harness.run();
        }
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(harness.state().observed.iter().any(|action| {
            matches!(action, ChromeAction::Rename { id: ChipId(1), name } if name == "one")
        }));
    }

    #[test]
    fn non_renamable_chip_double_click_does_not_enter_edit_mode() {
        let mut harness = harness(ChromeHarnessState {
            chips: vec![ChipViewModel {
                id: ChipId(1),
                panes: Vec::new(),
                primary: "Launcher".to_owned(),
                recording: false,
                secondary: None,
                status: ChipStatus::Neutral,
                closable: false,
                renamable: false,
                has_explicit_alias: false,
                movable_across_windows: false,
                quick_switch_number: None,
                has_unread_output: false,
            }],
            active: ChipId(1),
            layout: ChipLayout::Wrap,
            observed: Vec::new(),
            available_update: None,
        });
        harness.run();

        let label = harness.get_by_label("Launcher");
        label.click();
        label.click();
        harness.run();

        // No rename should ever be observed for a non-renamable chip.
        assert!(harness
            .state()
            .observed
            .iter()
            .all(|action| !matches!(action, ChromeAction::Rename { .. })));
    }

    #[test]
    fn quick_switch_overlay_shows_number_only_while_active_and_hides_the_status_dot() {
        // Feature request #69: while the overlay is active, an eligible
        // chip's quick-switch number takes the status dot's slot; while
        // inactive, the ordinary status dot (identified by its accessible
        // hover label) is present instead and no number is shown.
        fn eligible_chip() -> ChipViewModel {
            let mut chip = chip(1, "one");
            chip.quick_switch_number = Some(1);
            chip
        }

        let mut inactive_harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[eligible_chip()],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    false,
                    false,
                    None,
                );
            });
        inactive_harness.run();
        assert!(inactive_harness.query_by_label("Quick switch: 1").is_none());
        inactive_harness.get_by_label("one");

        let mut active_harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[eligible_chip()],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    false,
                    true,
                    None,
                );
            });
        active_harness.run();
        active_harness.get_by_label("Quick switch: 1");
    }

    #[test]
    fn quick_switch_overlay_reserves_a_number_slot_on_neutral_chips_with_no_status_dot() {
        // `Neutral` chips (Launcher/Settings/etc.) never paint a status dot
        // at all, so the overlay must still be able to show their number.
        let neutral_chip = ChipViewModel {
            id: ChipId(1),
            panes: Vec::new(),
            primary: "Launcher".to_owned(),
            recording: false,
            secondary: None,
            status: ChipStatus::Neutral,
            closable: false,
            renamable: false,
            has_explicit_alias: false,
            movable_across_windows: false,
            quick_switch_number: Some(1),
            has_unread_output: false,
        };

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(move |ui| {
                let chip = ChipViewModel {
                    id: neutral_chip.id,
                    panes: neutral_chip.panes.clone(),
                    primary: neutral_chip.primary.clone(),
                    recording: neutral_chip.recording,
                    secondary: neutral_chip.secondary.clone(),
                    status: neutral_chip.status,
                    closable: neutral_chip.closable,
                    renamable: neutral_chip.renamable,
                    has_explicit_alias: neutral_chip.has_explicit_alias,
                    movable_across_windows: neutral_chip.movable_across_windows,
                    quick_switch_number: neutral_chip.quick_switch_number,
                    has_unread_output: neutral_chip.has_unread_output,
                };
                show(
                    ui,
                    &[chip],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    false,
                    true,
                    None,
                );
            });
        harness.run();
        harness.get_by_label("Quick switch: 1");
    }

    #[test]
    fn unread_status_dot_renders_without_altering_the_chip_label() {
        fn unread_chip() -> ChipViewModel {
            let mut chip = chip(1, "one");
            chip.has_unread_output = true;
            chip
        }

        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui(|ui| {
                show(
                    ui,
                    &[unread_chip()],
                    ChipId(1),
                    false,
                    true,
                    ChipLayout::SingleRowScroll,
                    false,
                    false,
                    None,
                );
            });
        harness.run_steps(2);

        harness.get_by_label("one");
    }
}
