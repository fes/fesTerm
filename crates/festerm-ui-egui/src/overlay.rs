//! Viewport-level connection overlay.
//!
//! Implements `docs/gui-design.md` "Reconnect presentation": a restrained,
//! restorable overlay for non-nominal connection states that "does not
//! destroy prior terminal content unnecessarily." This is painted as a
//! floating [`egui::Area`] above the terminal viewport rather than replacing
//! it, so the underlying grid remains intact and visible beneath the
//! overlay.
//!
//! This module is pure presentation: it owns no session or tab state and
//! performs no protocol or backend work. Callers translate the returned
//! [`OverlayAction`] into application commands per
//! `docs/application-command-model.md`.

use egui::{Align2, Area, Context, Frame, Order, RichText};

use crate::chrome::ChipStatus;

/// Actions a user can take from the connection overlay. There is no
/// close-tab action here: the established pattern for dismissing a tab is
/// the chip's own close ("×") button, not a redundant control duplicated
/// into every overlay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverlayAction {
    /// Starts a stopped saved local profile only after explicit user action.
    Connect,
    /// Requests recovery through the owning application's session command.
    Reconnect,
    /// Opens (or focuses) the session inspector for lifecycle/error detail.
    OpenDiagnostics,
}

/// Returns `true` if `status` warrants a viewport overlay. Nominal states
/// (connected, starting, and non-session surfaces) never show one.
const fn overlay_status(status: ChipStatus) -> bool {
    matches!(
        status,
        ChipStatus::Reconnecting
            | ChipStatus::AuthRequired
            | ChipStatus::Failed
            | ChipStatus::Disconnected
            | ChipStatus::Exited
    )
}

/// Shows a restrained, centered overlay describing `status` if it is
/// non-nominal, returning the user's chosen action (if any) for this frame.
/// Draws nothing and returns `None` for connected/starting/neutral states.
/// The caller supplies only content-free primary guidance, not raw diagnostics.
pub fn show(
    ctx: &Context,
    status: ChipStatus,
    reconnect_available: bool,
    disconnected_message: Option<&str>,
    local_connect_required: bool,
) -> Option<OverlayAction> {
    if !overlay_status(status) {
        return None;
    }

    let mut action = None;
    Area::new("festerm_connection_overlay".into())
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
        .interactable(true)
        .show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(260.0);
                ui.vertical_centered(|ui| {
                    let label = if local_connect_required {
                        "Stopped"
                    } else {
                        status.accessible_label()
                    };
                    ui.label(RichText::new(label).strong().small());
                    if status == ChipStatus::Disconnected {
                        if let Some(message) = disconnected_message {
                            ui.label(RichText::new(message).small());
                        }
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if local_connect_required
                            && crate::controls::action_button(
                                ui,
                                crate::controls::ActionButtonRole::Accent,
                                "Connect",
                            )
                            .clicked()
                        {
                            action = Some(OverlayAction::Connect);
                        }
                        if reconnect_available
                            && matches!(status, ChipStatus::Disconnected | ChipStatus::Failed)
                            && crate::controls::action_button(
                                ui,
                                crate::controls::ActionButtonRole::Accent,
                                "Reconnect",
                            )
                            .clicked()
                        {
                            action = Some(OverlayAction::Reconnect);
                        }
                        if crate::controls::action_button(
                            ui,
                            crate::controls::ActionButtonRole::Secondary,
                            "Open Diagnostics",
                        )
                        .clicked()
                        {
                            action = Some(OverlayAction::OpenDiagnostics);
                        }
                    });
                });
            });
        });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    fn harness(
        status: ChipStatus,
        reconnect_available: bool,
    ) -> Harness<'static, Option<OverlayAction>> {
        Harness::builder()
            .with_size(egui::vec2(400.0, 300.0))
            .build_ui_state(
                move |ui, action: &mut Option<OverlayAction>| {
                    if let Some(clicked) = show(ui.ctx(), status, reconnect_available, None, false)
                    {
                        *action = Some(clicked);
                    }
                },
                None,
            )
    }

    #[test]
    fn no_overlay_is_drawn_for_nominal_states() {
        for status in [
            ChipStatus::Connected,
            ChipStatus::Starting,
            ChipStatus::Neutral,
        ] {
            let mut harness = harness(status, true);
            harness.run();
            assert!(
                harness.query_by_label("Open Diagnostics").is_none(),
                "unexpected overlay for {status:?}"
            );
        }
    }

    #[test]
    fn failed_state_shows_an_overlay_with_the_diagnostics_action() {
        let mut harness = harness(ChipStatus::Failed, false);
        harness.run();

        assert!(harness.get_by_label_contains("Failed").rect().width() > 0.0);
        harness.get_by_label("Open Diagnostics").click();
        harness.run();
        assert_eq!(*harness.state(), Some(OverlayAction::OpenDiagnostics));
    }

    #[test]
    fn reconnecting_and_auth_required_each_show_an_overlay() {
        for status in [
            ChipStatus::Reconnecting,
            ChipStatus::AuthRequired,
            ChipStatus::Exited,
        ] {
            let mut harness = harness(status, true);
            harness.run();
            assert!(
                harness.query_by_label("Open Diagnostics").is_some(),
                "expected overlay for {status:?}"
            );
        }
    }

    #[test]
    fn disconnected_overlay_offers_reconnect_beside_diagnostics() {
        let mut harness = harness(ChipStatus::Disconnected, true);
        harness.run();
        let reconnect = harness.get_by_label("Reconnect").rect();
        let diagnostics = harness.get_by_label("Open Diagnostics").rect();
        assert!(reconnect.right() <= diagnostics.left());
        assert!((reconnect.center().y - diagnostics.center().y).abs() < 1.0);
        harness.get_by_label("Reconnect").click();
        harness.run();
        assert_eq!(*harness.state(), Some(OverlayAction::Reconnect));
    }

    #[test]
    fn stopped_saved_profile_overlay_offers_explicit_connect_not_reconnect() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(500.0, 300.0))
            .build_ui_state(
                |ui, action: &mut Option<OverlayAction>| {
                    if let Some(clicked) = show(
                        ui.ctx(),
                        ChipStatus::Disconnected,
                        false,
                        Some("This saved session is stopped. Connect to start it."),
                        true,
                    ) {
                        *action = Some(clicked);
                    }
                },
                None,
            );
        harness.run();
        harness.get_by_label("Stopped");
        harness.get_by_label("This saved session is stopped. Connect to start it.");
        assert!(harness.query_by_label("Reconnect").is_none());
        assert!(harness.query_by_label("Failed").is_none());
        harness.get_by_label("Connect").click();
        harness.run();
        assert_eq!(*harness.state(), Some(OverlayAction::Connect));
    }

    #[test]
    fn overlay_hides_reconnect_when_unavailable_or_already_reconnecting() {
        for (status, available) in [
            (ChipStatus::Disconnected, false),
            (ChipStatus::Failed, false),
            (ChipStatus::Reconnecting, true),
            (ChipStatus::AuthRequired, true),
            (ChipStatus::Exited, true),
        ] {
            let mut harness = harness(status, available);
            harness.run();
            assert!(harness.query_by_label("Reconnect").is_none());
            harness.get_by_label("Open Diagnostics");
        }
    }
}
