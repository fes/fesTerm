use crate::widgets::{inline_button, ButtonKind};
use eframe::egui;
use festerm_host_protocol::{IssuedOperation, LogicalSessionId, OperationId, Target};
use festerm_tunnel_bridge::host_client::originals::OriginalId;

pub(super) fn creation_original(
    ui: &mut egui::Ui,
    name: &str,
    logical: &LogicalSessionId,
    issued: Option<IssuedOperation>,
    can_forget: bool,
) -> (bool, bool) {
    ui.strong(format!("Start “{name}”"));
    ui.label(if issued.is_some() {
        "Result unknown"
    } else {
        "Ready for review"
    });
    egui::CollapsingHeader::new("Technical details")
        .id_salt((
            "saved-start-details",
            logical,
            issued.as_ref().map(|issued| &issued.id),
        ))
        .show(ui, |ui| {
            ui.label(format!("Session ID: {logical}"));
            if let Some(issued) = &issued {
                ui.label(format!(
                    "Request ID: {} · epoch {}",
                    issued.id,
                    issued.epoch.get()
                ));
            }
        });
    let review = inline_button(
        ui,
        ButtonKind::Secondary,
        &format!("Review start request for {name}"),
        true,
    )
    .clicked();
    let forget = inline_button(
        ui,
        ButtonKind::Destructive,
        "Clear saved start retry…",
        can_forget,
    )
    .clicked();
    (review, forget)
}

pub(super) fn end_original(
    ui: &mut egui::Ui,
    name: Option<&str>,
    target: &Target,
    operation: &OperationId,
    issued: bool,
    resolved: bool,
    can_forget: bool,
) -> (bool, bool) {
    if let Some(name) = name {
        ui.strong(format!("End “{name}”"));
    } else {
        ui.strong("End session");
    }
    ui.label(if resolved {
        "Session ended"
    } else if issued {
        "Result unknown"
    } else {
        "Ready for review"
    });
    egui::CollapsingHeader::new("Technical details")
        .id_salt(("saved-end-details", operation))
        .show(ui, |ui| {
            ui.label(format!(
                "Session ID: {} · generation {}",
                target.logical,
                target.generation.get()
            ));
            ui.label(format!("Request ID: {operation}"));
        });
    let review =
        inline_button(ui, ButtonKind::Secondary, "Review end request", !resolved).clicked();
    let forget = inline_button(
        ui,
        ButtonKind::Destructive,
        "Clear saved end retry…",
        can_forget,
    )
    .clicked();
    (review, forget)
}

pub(super) struct ForgetDisplay<'a> {
    pub account: u64,
    pub id: &'a OriginalId,
    pub logical: Option<&'a LogicalSessionId>,
    pub target: Option<&'a Target>,
    pub epoch: u64,
    pub generation: u64,
}

pub(super) struct EndDisplay<'a> {
    pub name: &'a str,
    pub host: &'a str,
}

pub(super) fn forget_review(
    ui: &mut egui::Ui,
    display: ForgetDisplay<'_>,
    confirmed: &mut bool,
) -> (bool, bool) {
    ui.separator();
    ui.heading("Clear saved retry?");
    ui.label("This clears the saved retry on this device. The original request may still finish on the host.");
    ui.label("Clearing leaves running sessions, other devices, and other saved requests alone. Check the host before starting another request.");
    egui::CollapsingHeader::new("Technical details")
        .id_salt("clear-retry-details")
        .show(ui, |ui| {
            ui.label(format!(
                "Account github:{} · original {:?}",
                display.account, display.id
            ));
            if let Some(logical) = display.logical {
                ui.label(format!("Session ID: {logical}"));
            }
            if let Some(target) = display.target {
                ui.label(format!("Session generation: {}", target.generation.get()));
            }
            ui.label(format!(
                "Privacy epoch {} · request generation {}",
                display.epoch, display.generation
            ));
        });
    ui.checkbox(confirmed, "Clear this saved retry from this device");
    let confirm =
        inline_button(ui, ButtonKind::Destructive, "Clear saved retry", *confirmed).clicked();
    let cancel = inline_button(ui, ButtonKind::Secondary, "Cancel", true).clicked();
    (confirm, cancel)
}

pub(super) fn end_review(
    ui: &mut egui::Ui,
    display: EndDisplay<'_>,
    confirmed: &mut bool,
    cancel_focused: &mut bool,
) -> (bool, bool) {
    use crate::widgets::{focusable_button, ButtonKind};
    ui.set_style(crate::theme::apply(ui.style()));
    ui.set_max_width((ui.ctx().content_rect().width() - 48.0).clamp(160.0, 400.0));
    ui.spacing_mut().item_spacing.y = 12.0;
    ui.heading(format!("Terminate {} on {}?", display.name, display.host));
    ui.label("This ends the shell and stops programs running in it.");
    let cancel_response = focusable_button(ui, ButtonKind::Secondary, "Cancel", true);
    if !*cancel_focused {
        cancel_response.request_focus();
        *cancel_focused = true;
    }
    let confirm_response = focusable_button(ui, ButtonKind::Destructive, "Terminate", true);
    let cancel = cancel_response.clicked()
        || (cancel_response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
        || ui.input(|input| input.key_pressed(egui::Key::Escape));
    let confirm = confirm_response.clicked()
        || (confirm_response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
    *confirmed = confirm && !cancel;
    (confirm && !cancel, cancel)
}
