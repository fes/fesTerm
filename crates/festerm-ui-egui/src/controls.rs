use egui::{Color32, Response, RichText, Sense, Stroke, TextEdit, Ui, UiBuilder, WidgetInfo};

use crate::{
    icon::{self, Icon},
    theme,
};

pub const ACTION_BUTTON_CORNER_RADIUS: f32 = 6.0;
const ACTION_BUTTON_MIN_HEIGHT: f32 = 24.0;
const ACTION_FOOTER_BUTTON_HEIGHT: f32 = 28.0;
const ACTION_FOOTER_GAP: f32 = 8.0;

/// Leaves a 16-point root gutter outside the modal's complete frame.
pub fn modal_content_size(
    available: egui::Vec2,
    frame: &egui::Frame,
    preferred: egui::Vec2,
) -> egui::Vec2 {
    (available - egui::Vec2::splat(32.0) - frame.total_margin().sum())
        .max(egui::Vec2::ZERO)
        .min(preferred)
}

#[derive(Clone, Copy)]
pub enum ActionButtonRole {
    Accent,
    Secondary,
    DangerOutline,
}

#[derive(Clone, Copy)]
pub struct ActionButtonVisuals {
    pub fill: Color32,
    pub stroke: Stroke,
    pub foreground: Color32,
}

pub fn action_button_visuals(role: ActionButtonRole, hovered: bool) -> ActionButtonVisuals {
    match role {
        ActionButtonRole::Accent => ActionButtonVisuals {
            fill: theme::ACCENT_ACTION,
            stroke: Stroke::NONE,
            foreground: theme::TEXT_ON_ACCENT,
        },
        ActionButtonRole::Secondary => ActionButtonVisuals {
            fill: if hovered {
                theme::SURFACE_OVERLAY
            } else {
                theme::SURFACE_TAB_ACTIVE
            },
            stroke: Stroke::new(1.0, theme::BORDER_SUBTLE),
            foreground: theme::TEXT_PRIMARY,
        },
        ActionButtonRole::DangerOutline => ActionButtonVisuals {
            fill: Color32::TRANSPARENT,
            stroke: Stroke::new(1.0, theme::STATUS_ERROR.gamma_multiply(0.75)),
            foreground: theme::STATUS_ERROR,
        },
    }
}

pub fn action_button(ui: &mut Ui, role: ActionButtonRole, label: &str) -> Response {
    action_button_enabled(ui, true, role, label)
}

pub fn action_button_enabled(
    ui: &mut Ui,
    enabled: bool,
    role: ActionButtonRole,
    label: &str,
) -> Response {
    scoped_action_button(ui, role, label, false, |ui, button| {
        ui.add_enabled(enabled, button)
    })
}

/// An action button whose label is a literal code, such as a device
/// authorization code, so ambiguous characters stay distinguishable.
pub fn action_button_monospace(ui: &mut Ui, role: ActionButtonRole, label: &str) -> Response {
    scoped_action_button(ui, role, label, true, |ui, button| ui.add(button))
}

pub fn action_button_sized(
    ui: &mut Ui,
    size: impl Into<egui::Vec2>,
    role: ActionButtonRole,
    label: &str,
) -> Response {
    action_button_enabled_sized(ui, size, true, role, label)
}

pub fn action_button_enabled_sized(
    ui: &mut Ui,
    size: impl Into<egui::Vec2>,
    enabled: bool,
    role: ActionButtonRole,
    label: &str,
) -> Response {
    let size = size.into();
    scoped_action_button(ui, role, label, false, |ui, button| {
        if !enabled {
            ui.disable();
        }
        ui.add_sized(size, button)
    })
}

fn scoped_action_button(
    ui: &mut Ui,
    role: ActionButtonRole,
    label: &str,
    monospace: bool,
    add: impl FnOnce(&mut Ui, egui::Button<'_>) -> Response,
) -> Response {
    let rest = action_button_visuals(role, false);
    let hover = action_button_visuals(role, true);
    let response = ui
        .scope(|ui| {
            let visuals = &mut ui.style_mut().visuals.widgets;
            for widget in [
                &mut visuals.inactive,
                &mut visuals.active,
                &mut visuals.open,
            ] {
                widget.weak_bg_fill = rest.fill;
                widget.bg_fill = rest.fill;
                widget.bg_stroke = rest.stroke;
                widget.fg_stroke = Stroke::new(1.0, rest.foreground);
            }
            visuals.hovered.weak_bg_fill = hover.fill;
            visuals.hovered.bg_fill = hover.fill;
            visuals.hovered.bg_stroke = hover.stroke;
            visuals.hovered.fg_stroke = Stroke::new(1.0, hover.foreground);
            // Disabled buttons are faded by `Ui::disable`'s opacity multiplier, so the
            // label colour is the same in both states.
            let text = RichText::new(label).color(rest.foreground);
            add(
                ui,
                egui::Button::new(if monospace { text.monospace() } else { text })
                    .corner_radius(ACTION_BUTTON_CORNER_RADIUS)
                    .min_size(egui::vec2(0.0, ACTION_BUTTON_MIN_HEIGHT)),
            )
        })
        .inner;
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            ACTION_BUTTON_CORNER_RADIUS + 2.0,
            Stroke::new(2.0, theme::BORDER_ACTIVE),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// Natural width of one action, also used where a toolbar chooses a compact layout.
pub fn action_button_width(ui: &Ui, label: &str) -> f32 {
    let label = ui.painter().layout_no_wrap(
        label.into(),
        egui::TextStyle::Button.resolve(ui.style()),
        theme::TEXT_PRIMARY,
    );
    (label.size().x + 2.0 * ui.spacing().button_padding.x).ceil()
}

#[derive(Clone, Copy)]
pub struct FooterAction<'a> {
    pub label: &'a str,
    pub role: ActionButtonRole,
    pub enabled: bool,
}

impl<'a> FooterAction<'a> {
    pub const fn new(label: &'a str, role: ActionButtonRole) -> Self {
        Self {
            label,
            role,
            enabled: true,
        }
    }

    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

fn footer_width(ui: &Ui, label: &str) -> f32 {
    // Leave room between the keyboard focus outline and adjacent buttons.
    action_button_width(ui, label).max(64.0)
}

fn footer_stacks(ui: &Ui, actions: &[FooterAction<'_>]) -> bool {
    let width = actions
        .iter()
        .map(|action| footer_width(ui, action.label))
        .sum::<f32>()
        + actions.len().saturating_sub(1) as f32 * ACTION_FOOTER_GAP;
    width > ui.available_width()
}

/// Reserve exactly the space this footer needs before laying out a scrollable body.
pub fn action_footer_height(ui: &Ui, actions: &[FooterAction<'_>]) -> f32 {
    if actions.is_empty() {
        0.0
    } else if footer_stacks(ui, actions) {
        actions.len() as f32 * ACTION_FOOTER_BUTTON_HEIGHT
            + actions.len().saturating_sub(1) as f32 * ACTION_FOOTER_GAP
    } else {
        ACTION_FOOTER_BUTTON_HEIGHT
    }
}

/// Renders actions in reading and focus order. On narrow surfaces the entire
/// group stacks rather than orphaning the first or last choice on its own row.
pub fn action_footer<const N: usize>(ui: &mut Ui, actions: [FooterAction<'_>; N]) -> [Response; N] {
    let stacked = footer_stacks(ui, &actions);
    let height = action_footer_height(ui, &actions);
    let width = ui.available_width();
    let row_width = actions
        .iter()
        .map(|action| footer_width(ui, action.label))
        .sum::<f32>()
        + N.saturating_sub(1) as f32 * ACTION_FOOTER_GAP;
    let layout = if stacked {
        egui::Layout::top_down(egui::Align::Min)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    ui.allocate_ui_with_layout(egui::vec2(width, height), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(ACTION_FOOTER_GAP);
        if !stacked && width > row_width {
            ui.add_space(width - row_width);
        }
        actions.map(|action| {
            let width = if stacked {
                width
            } else {
                footer_width(ui, action.label)
            };
            action_button_enabled_sized(
                ui,
                egui::vec2(width, ACTION_FOOTER_BUTTON_HEIGHT),
                action.enabled,
                action.role,
                action.label,
            )
        })
    })
    .inner
}

/// Renders a form input with the platform theme's control shape. The caller
/// supplies the editor so it keeps its own ID, limits, and keyboard behavior.
pub fn text_field(ui: &mut Ui, edit: TextEdit<'_>) -> Response {
    form_control(ui, |ui| ui.add(edit))
}

/// Renders a single-choice dropdown using the same surface as a text field.
pub fn select<R>(
    ui: &mut Ui,
    combo: egui::ComboBox,
    options: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    form_control(ui, |ui| {
        let visuals = ui.visuals_mut();
        let fill = visuals.text_edit_bg_color();
        visuals.widgets.inactive.bg_fill = fill;
        visuals.widgets.inactive.weak_bg_fill = fill;
        let response = combo.show_ui(ui, options);
        if response.response.has_focus() {
            ui.painter().rect_stroke(
                response.response.rect,
                ui.visuals().menu_corner_radius,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Inside,
            );
        }
        response
    })
}

fn form_control<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let radius = visuals.menu_corner_radius;
        visuals.widgets.inactive.corner_radius = radius;
        visuals.widgets.hovered.corner_radius = radius;
        visuals.widgets.active.corner_radius = radius;
        visuals.widgets.open.corner_radius = radius;
        draw(ui)
    })
    .inner
}

#[derive(Clone, Copy)]
pub struct SearchField<'a> {
    pub width: f32,
    pub height: f32,
    pub icon_inset: f32,
    pub icon_size: f32,
    pub text_size: f32,
    pub hint: &'a str,
}

impl SearchField<'_> {
    pub fn show(self, ui: &mut Ui, value: &mut String) -> Response {
        search_field(ui, self, value)
    }
}

pub fn search_field(ui: &mut Ui, field_config: SearchField<'_>, value: &mut String) -> Response {
    let (field, _) = ui.allocate_exact_size(
        egui::vec2(field_config.width, field_config.height),
        Sense::hover(),
    );
    ui.painter().rect(
        field,
        8.0,
        theme::SURFACE_FIELD,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );
    let glass = egui::Rect::from_center_size(
        egui::pos2(field.left() + field_config.icon_inset, field.center().y),
        egui::Vec2::splat(field_config.icon_size),
    );
    icon::paint(ui.painter(), Icon::Search, glass, theme::TEXT_MUTED);
    let line = ui
        .painter()
        .layout_no_wrap(
            "Ag".to_owned(),
            egui::FontId::proportional(field_config.text_size),
            theme::TEXT_PRIMARY,
        )
        .size()
        .y;
    let entry = egui::Rect::from_min_max(
        egui::pos2(glass.right() + 8.0, field.center().y - line / 2.0),
        egui::pos2(field.right() - 10.0, field.center().y + line / 2.0),
    );
    let response = ui
        .scope_builder(UiBuilder::new().max_rect(entry), |ui| {
            ui.add_sized(
                entry.size(),
                TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .background_color(Color32::TRANSPARENT)
                    .font(egui::FontId::proportional(field_config.text_size))
                    .hint_text(field_config.hint)
                    .margin(egui::Margin::ZERO),
            )
        })
        .inner;
    let value = value.clone();
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(ui.is_enabled(), &value, &value, field_config.hint);
        info.label = Some(field_config.hint.to_owned());
        info
    });
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_action_button_paints_an_outline_without_layout_shift() {
        let context = egui::Context::default();
        let mut rects = Vec::new();
        let mut draw = |ui: &mut egui::Ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let response = action_button(ui, ActionButtonRole::Secondary, "Not now");
                rects.push(response.rect);
                response.request_focus();
            });
        };
        let mut unfocused = context.run_ui(egui::RawInput::default(), &mut draw);
        let mut focused = context.run_ui(egui::RawInput::default(), &mut draw);
        unfocused.textures_delta.clear();
        focused.textures_delta.clear();
        let is_outline = |shape: &egui::epaint::ClippedShape| {
            matches!(&shape.shape, egui::Shape::Rect(shape)
                if shape.stroke == Stroke::new(2.0, theme::BORDER_ACTIVE)
                    && shape.stroke_kind == egui::StrokeKind::Outside)
        };
        assert!(!unfocused.shapes.iter().any(is_outline));
        let outline = focused
            .shapes
            .iter()
            .find(|shape| is_outline(shape))
            .unwrap();
        let egui::Shape::Rect(outline) = &outline.shape else {
            unreachable!()
        };
        assert_eq!(rects[0], rects[1]);
        assert_eq!(outline.rect, rects[1].expand(2.0));
    }

    #[test]
    fn form_fields_and_selects_share_the_theme_surface_without_changing_field_ids() {
        let context = egui::Context::default();
        let field_id = egui::Id::new("test form field");
        let fill = Color32::from_rgb(30, 40, 50);
        let radius = egui::CornerRadius::same(9);
        let mut value = String::new();

        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            ui.visuals_mut().text_edit_bg_color = Some(fill);
            ui.visuals_mut().menu_corner_radius = radius;
            let inactive = ui.visuals().widgets.inactive;
            let edit = text_field(ui, TextEdit::singleline(&mut value).id(field_id));
            assert_eq!(edit.id, field_id);
            select(
                ui,
                egui::ComboBox::from_id_salt("test select").selected_text("First option"),
                |ui| ui.label("First option"),
            );
            assert_eq!(ui.visuals().widgets.inactive, inactive);
        });
        output.textures_delta.clear();

        assert_eq!(
            output
                .shapes
                .iter()
                .filter(|shape| matches!(
                    &shape.shape,
                    egui::Shape::Rect(rectangle) if rectangle.fill == fill
                        && rectangle.corner_radius == radius
                ))
                .count(),
            2
        );
    }

    #[test]
    fn modal_size_reserves_the_entire_frame_and_root_gutter() {
        let frame = egui::Frame::new()
            .inner_margin(egui::Margin::same(14))
            .stroke(Stroke::new(1.0, Color32::WHITE));
        assert_eq!(
            modal_content_size(egui::vec2(360.0, 240.0), &frame, egui::vec2(700.0, 600.0)),
            egui::vec2(298.0, 178.0)
        );
        assert_eq!(
            modal_content_size(egui::vec2(752.0, 516.0), &frame, egui::vec2(420.0, 320.0)),
            egui::vec2(420.0, 320.0)
        );
        assert_eq!(
            modal_content_size(egui::Vec2::splat(10.0), &frame, egui::Vec2::splat(400.0)),
            egui::Vec2::ZERO
        );
    }
}

#[cfg(test)]
mod footer_tests {
    use super::*;

    #[test]
    fn action_footer_keeps_every_choice_in_its_allocated_bounds() {
        let actions = [
            FooterAction::new("Cancel", ActionButtonRole::Secondary),
            FooterAction::new("Discard changes", ActionButtonRole::DangerOutline),
            FooterAction::new("Save", ActionButtonRole::Accent).enabled(false),
        ];
        for (width, stacked) in [(500.0, false), (180.0, true)] {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 200.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let bounds = ui.available_rect_before_wrap();
                    assert_eq!(footer_stacks(ui, &actions), stacked);
                    let height = action_footer_height(ui, &actions);
                    let [cancel, discard, save] = action_footer(ui, actions);
                    for button in [&cancel, &discard, &save] {
                        assert!(bounds.contains_rect(button.rect), "{:?}", button.rect);
                        assert!(button.rect.bottom() <= bounds.top() + height + 1.0);
                    }
                    assert!(!save.enabled());
                    assert!((save.rect.right() - bounds.right()).abs() <= 8.0);
                    if stacked {
                        assert!(cancel.rect.bottom() < discard.rect.top());
                        assert!(discard.rect.bottom() < save.rect.top());
                    } else {
                        assert!(cancel.rect.right() < discard.rect.left());
                        assert!(discard.rect.right() < save.rect.left());
                    }
                },
            );
            output.textures_delta.clear();
        }
    }
}
