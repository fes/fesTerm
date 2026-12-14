//! Session Inspector overlay presentation.
//!
//! The inspector is deliberately an [`egui::Area`], not a side panel: opening
//! it must not change the terminal viewport or generate a PTY resize.

use festerm_ui_egui::controls::{action_button, ActionButtonRole};

use eframe::egui::{
    self, vec2, Area, Color32, Frame, Label, Margin, Order, Rect, RichText, ScrollArea, Sense,
    Stroke,
};
use festerm_ui_egui::theme;

const DESKTOP_WIDTH: f32 = 320.0;
const DESKTOP_INSET: f32 = 8.0;
const NARROW_THRESHOLD: f32 = 480.0;
const NARROW_HORIZONTAL_MARGIN: f32 = 16.0;

#[derive(Clone)]
pub enum TransportFacts<'a> {
    DevTunnel {
        host: &'a str,
        port: u16,
        account: Option<(u64, &'a str)>,
    },
    Local,
    #[cfg(feature = "javascript-program-dev")]
    JavaScript {
        name: &'a str,
    },
    Ssh {
        username: &'a str,
        host: &'a str,
        port: u16,
    },
    Sftp {
        username: &'a str,
        host: &'a str,
        port: u16,
    },
    Serial {
        device: &'a str,
        baud_rate: u32,
        data_bits: &'a str,
        parity: &'a str,
        stop_bits: &'a str,
        flow_control: &'a str,
    },
}

#[derive(Clone)]
pub struct InspectorContent<'a> {
    pub subject_id: u64,
    pub identity: &'a str,
    pub type_label: &'a str,
    pub state: &'a str,
    pub state_message: Option<&'a str>,
    pub state_color: Color32,
    pub grid: Option<&'a str>,
    pub terminal_title: Option<&'a str>,
    pub profile: Option<&'a str>,
    pub transport: TransportFacts<'a>,
    pub trust_fingerprint: Option<&'a str>,
    pub diagnostics: &'a str,
    pub startup_attempt: Option<u64>,
    pub startup_diagnostics_available: bool,
    pub input_recording: bool,
    pub input_report: &'a str,
    pub reconnect_available: bool,
    pub open_sftp_available: bool,
    /// The durable provider and name this connection attaches to, if any
    /// (ADRs 0018/0025). `None` for nonpersistent local and plain SSH shells; drives the
    /// Reconnect-vs-Resume language distinction below.
    pub persistent_session: Option<PersistentSessionFacts<'a>>,
}

/// Non-secret durable-session facts surfaced in the Session Inspector.
#[derive(Clone, Copy)]
pub struct PersistentSessionFacts<'a> {
    pub provider_label: &'a str,
    pub session_name: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectorAction {
    Close,
    Reconnect,
    OpenSftp,
    ToggleInputRecording,
    ClearInputRecording,
    CopyInputRecording,
    CopyStartupDiagnostics,
}

/// Computes the overlay bounds within the content viewport. Kept pure so
/// responsive geometry can be checked without a renderer.
pub fn overlay_rect(content: Rect) -> Rect {
    let (left, right) = if content.width() <= NARROW_THRESHOLD {
        (
            content.left() + NARROW_HORIZONTAL_MARGIN,
            content.right() - NARROW_HORIZONTAL_MARGIN,
        )
    } else {
        (
            content.right() - DESKTOP_INSET - DESKTOP_WIDTH,
            content.right() - DESKTOP_INSET,
        )
    };
    Rect::from_min_max(
        egui::pos2(left, content.top() + DESKTOP_INSET),
        egui::pos2(right, content.bottom() - DESKTOP_INSET),
    )
}

pub fn show(
    ctx: &egui::Context,
    content_rect: Rect,
    content: InspectorContent<'_>,
    close_requested: bool,
) -> Option<InspectorAction> {
    let mut action = close_requested.then_some(InspectorAction::Close);

    // This transparent foreground surface ensures the first click on the
    // uncovered terminal dismisses the inspector without reaching terminal
    // mouse handling. A subsequent click occurs after the surface is gone.
    Area::new("session_inspector_click_catcher".into())
        .order(Order::Foreground)
        .fixed_pos(content_rect.min)
        .show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(content_rect.size(), Sense::click());
            if response.clicked() {
                action = Some(InspectorAction::Close);
            }
        });

    let panel_rect = overlay_rect(content_rect);
    Area::new("session_inspector".into())
        .order(Order::Foreground)
        .fixed_pos(panel_rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(panel_rect.size());
            ui.set_max_size(panel_rect.size());
            crate::software_background::show_frame(
                ui,
                Frame::new()
                .fill(theme::SURFACE_OVERLAY)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(20)),
                |ui| {
                    ui.set_min_size(panel_rect.size() - vec2(40.0, 40.0));
                    ui.set_max_size(panel_rect.size() - vec2(40.0, 40.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Session Inspector")
                                    .size(20.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    content.type_label, content.state
                                ))
                                .size(13.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            let close = action_button(ui, ActionButtonRole::Secondary, "Close").on_hover_text("Close Session Inspector");
                            close.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    "Close Session Inspector",
                                )
                            });
                            let focus_id = egui::Id::new("session_inspector_focus_subject");
                            let frame = ui.ctx().cumulative_frame_nr();
                            let prior = ui.data(|data| data.get_temp::<(u64, u64)>(focus_id));
                            let stayed_open = prior.is_some_and(|(subject, prior_frame)| {
                                subject == content.subject_id && prior_frame + 1 == frame
                            });
                            if !stayed_open {
                                close.request_focus();
                            }
                            ui.data_mut(|data| {
                                data.insert_temp(focus_id, (content.subject_id, frame))
                            });
                            if close.clicked() {
                                action = Some(InspectorAction::Close);
                            }
                        });
                    });
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);

                    let body_height = ui.available_height();
                    ScrollArea::vertical()
                        .id_salt(("session_inspector_body", content.subject_id))
                        .max_height(body_height)
                        .show(ui, |ui| {
                            if let Some(message) = content.state_message {
                                ui.colored_label(content.state_color, message);
                                ui.add_space(12.0);
                            }

                            section_heading(ui, "Session");
                            fact(ui, "Name", content.identity, true);
                            fact(ui, "State", content.state, false);
                            if let Some(profile) = content.profile {
                                fact(ui, "Profile", profile, true);
                            }
                            if let Some(grid) = content.grid {
                                fact(ui, "Grid", grid, false);
                            }
                            if let Some(title) = content.terminal_title {
                                fact(ui, "Terminal title", title, true);
                            }

                            match content.transport {
                                TransportFacts::DevTunnel { host, port, account } => {
                                    section_heading(ui, "Dev Tunnel");
                                    fact(ui, "Destination", &format!("{host}:{port}"), true);
                                    if let Some((id,login)) = account {
                                        fact(ui, "GitHub", &format!("{login} · #{id}"), true);
                                    }
                                    fact(ui, "Operations", "Attach / detach only", false);
                                }
                                TransportFacts::Local => {
                                    section_heading(ui, "Process");
                                    fact(ui, "Type", "Local shell", false);
                                }
                                #[cfg(feature = "javascript-program-dev")]
                                TransportFacts::JavaScript { name } => {
                                    section_heading(ui, "Program");
                                    fact(ui, "Type", "JavaScript terminal program", false);
                                    fact(ui, "Identity", name, true);
                                }
                                TransportFacts::Ssh {
                                    username,
                                    host,
                                    port,
                                } => {
                                    section_heading(ui, "Connection");
                                    fact(ui, "Destination", &format!("{host}:{port}"), true);
                                    fact(ui, "Username", username, true);
                                    fact(ui, "Type", "SSH", false);
                                }
                                TransportFacts::Sftp {
                                    username,
                                    host,
                                    port,
                                } => {
                                    section_heading(ui, "Connection");
                                    fact(ui, "Destination", &format!("{host}:{port}"), true);
                                    fact(ui, "Username", username, true);
                                    fact(ui, "Type", "SFTP", false);
                                }
                                TransportFacts::Serial {
                                    device,
                                    baud_rate,
                                    data_bits,
                                    parity,
                                    stop_bits,
                                    flow_control,
                                } => {
                                    section_heading(ui, "Serial Port");
                                    fact(ui, "Device", device, true);
                                    fact(ui, "Baud rate", &baud_rate.to_string(), false);
                                    fact(ui, "Data bits", data_bits, false);
                                    fact(ui, "Parity", parity, false);
                                    fact(ui, "Stop bits", stop_bits, false);
                                    fact(ui, "Flow control", flow_control, false);
                                }
                            }

                            if let Some(fingerprint) = content.trust_fingerprint {
                                section_heading(ui, "Trust");
                                fact(ui, "Scope", "Verification pending", false);
                                fact(ui, "SHA-256 fingerprint", fingerprint, true);
                            }

                            if let Some(persistence) = content.persistent_session {
                                section_heading(ui, "Durable session");
                                fact(ui, "Provider", persistence.provider_label, false);
                                fact(ui, "Session name", persistence.session_name, true);
                            }

                            if content.reconnect_available || content.open_sftp_available {
                                section_heading(ui, "Actions");
                                // ADR 0018: a plain shell only gets a fresh
                                // transport ("Reconnect"); a durable-session
                                // profile reattaches to remote state that
                                // outlives the transport ("Resume").
                                let label = if content.persistent_session.is_some() {
                                    "Resume"
                                } else {
                                    "Reconnect"
                                };
                                if content.reconnect_available && action_button(ui, ActionButtonRole::Accent, label).clicked() {
                                    action = Some(InspectorAction::Reconnect);
                                }
                                if content.open_sftp_available && action_button(ui, ActionButtonRole::Secondary, "Open SFTP").clicked() {
                                    action = Some(InspectorAction::OpenSftp);
                                }
                            }

                            ui.add_space(14.0);
                            egui::CollapsingHeader::new("Diagnostics")
                                .id_salt(("session_inspector_diagnostics", content.subject_id, content.startup_attempt))
                                .default_open(content.startup_attempt.is_some())
                                .show(ui, |ui| {
                                    ui.label("Input routing: bounded RAM only; no text, clipboard contents, or authentication data.");
                                    if action_button(ui, ActionButtonRole::Secondary, if content.input_recording { "Stop input recording" } else { "Record input routing" }).clicked() {
                                        action = Some(InspectorAction::ToggleInputRecording);
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if action_button(ui, ActionButtonRole::Secondary, "Clear input recording").clicked() {
                                            action = Some(InspectorAction::ClearInputRecording);
                                        }
                                        if action_button(ui, ActionButtonRole::Secondary, "Copy redacted routing report").clicked() {
                                            action = Some(InspectorAction::CopyInputRecording);
                                        }
                                    });
                                    if content.startup_diagnostics_available {
                                        let copy = action_button(ui, ActionButtonRole::Secondary, "Copy startup diagnostics");
                                        if copy.gained_focus() {
                                            copy.scroll_to_me(None);
                                        }
                                        if copy.clicked() {
                                            action = Some(InspectorAction::CopyStartupDiagnostics);
                                        }
                                    }
                                    ui.add(Label::new(RichText::new(content.input_report).monospace().size(10.0)).wrap());
                                    ui.add(
                                        Label::new(
                                            RichText::new(content.diagnostics)
                                                .monospace()
                                                .size(10.0)
                                                .color(theme::TEXT_SECONDARY),
                                        )
                                        .selectable(true)
                                        .wrap(),
                                    );
                                });
                        });
                },
            );
        });
    action
}

fn section_heading(ui: &mut egui::Ui, heading: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(heading.to_uppercase())
            .size(10.0)
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(4.0);
}

fn fact(ui: &mut egui::Ui, label: &str, value: &str, selectable: bool) {
    ui.label(RichText::new(label).size(10.0).color(theme::TEXT_MUTED));
    let value = Label::new(RichText::new(value).size(13.0).color(theme::TEXT_PRIMARY));
    ui.add(if selectable {
        value.selectable(true)
    } else {
        value
    });
    ui.add_space(6.0);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    #[test]
    fn desktop_overlay_is_exactly_320_points_with_eight_point_insets() {
        let content = Rect::from_min_size(egui::pos2(0.0, 42.0), vec2(752.0, 450.0));
        let overlay = overlay_rect(content);
        assert_eq!(overlay.width(), 320.0);
        assert_eq!(content.right() - overlay.right(), 8.0);
        assert_eq!(overlay.top() - content.top(), 8.0);
        assert_eq!(content.bottom() - overlay.bottom(), 8.0);
    }

    #[test]
    fn narrow_overlay_keeps_sixteen_point_horizontal_margins() {
        let content = Rect::from_min_size(egui::pos2(4.0, 42.0), vec2(480.0, 300.0));
        let overlay = overlay_rect(content);
        assert_eq!(overlay.left() - content.left(), 16.0);
        assert_eq!(content.right() - overlay.right(), 16.0);
    }

    pub(crate) fn base_content(subject_id: u64) -> InspectorContent<'static> {
        InspectorContent {
            subject_id,
            identity: "test-user@example.invalid",
            type_label: "SSH",
            state: "Connected",
            state_message: None,
            state_color: Color32::WHITE,
            grid: None,
            terminal_title: None,
            profile: None,
            transport: TransportFacts::Ssh {
                username: "test-user",
                host: "example.invalid",
                port: 22,
            },
            trust_fingerprint: None,
            diagnostics: "",
            startup_attempt: None,
            startup_diagnostics_available: false,
            input_recording: false,
            input_report: "",
            reconnect_available: true,
            open_sftp_available: true,
            persistent_session: None,
        }
    }

    fn harness_for(content: InspectorContent<'static>) -> Harness<'static, ()> {
        Harness::builder()
            .with_size(egui::vec2(760.0, 480.0))
            .build_ui(move |ui| {
                let content_rect = ui.max_rect();
                show(ui.ctx(), content_rect, content.clone(), false);
            })
    }

    #[test]
    fn tab_reveals_startup_diagnostics_copy_in_short_inspector() {
        let failure = festerm_sessiond::PersistentSessionError::startup_diagnostics_fixture();
        let diagnostics = failure.startup_diagnostics().unwrap().to_string();
        let mut harness = Harness::builder()
            .with_size(vec2(375.0, 378.0))
            .build_ui_state(
                move |ui, actions: &mut Vec<InspectorAction>| {
                    ui.style_mut().animation_time = 0.0;
                    let mut content = base_content(1);
                    content.type_label = "Local";
                    content.transport = TransportFacts::Local;
                    content.state = "Failed";
                    content.state_message = Some("Persistent local shell startup failed.");
                    content.startup_attempt = Some(1);
                    content.startup_diagnostics_available = true;
                    content.diagnostics = &diagnostics;
                    content.reconnect_available = false;
                    content.open_sftp_available = false;
                    if let Some(action) = show(ui.ctx(), ui.max_rect(), content, false) {
                        actions.push(action);
                    }
                },
                Vec::new(),
            );
        harness.run();
        assert!(harness.get_by_label("Close Session Inspector").is_focused());
        for _ in 0..32 {
            harness.key_press(egui::Key::Tab);
            harness.run();
            if harness
                .get_by_label("Copy startup diagnostics")
                .is_focused()
            {
                let button = harness.get_by_label("Copy startup diagnostics").rect();
                let viewport =
                    overlay_rect(Rect::from_min_size(egui::Pos2::ZERO, vec2(375.0, 378.0)))
                        .shrink(20.0);
                assert!(
                    viewport.contains_rect(button),
                    "keyboard-focused Copy must be visible: {button:?} in {viewport:?}"
                );
                harness.key_press(egui::Key::Enter);
                harness.run();
                assert_eq!(harness.state(), &[InspectorAction::CopyStartupDiagnostics]);
                // Keeping keyboard focus must not trap ordinary pointer scrolling.
                harness.event(egui::Event::PointerMoved(egui::pos2(180.0, 140.0)));
                harness.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, 300.0),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                });
                harness.run();
                let copy = harness.get_by_label("Copy startup diagnostics");
                assert!(copy.is_focused());
                assert!(copy.rect().bottom() > viewport.bottom());
                assert_eq!(harness.state(), &[InspectorAction::CopyStartupDiagnostics]);
                return;
            }
        }
        panic!("ordinary Tab navigation must reach Copy startup diagnostics");
    }

    #[test]
    fn textureless_inspector_preserves_pixels_focus_and_click_catcher() {
        use crate::software_background::PanelTestProbe;
        use egui_kittest::wgpu::{create_render_state, default_wgpu_setup, WgpuTestRenderer};

        for scale in [1.0, 1.25, 2.0] {
            for width in [760.3, 460.3] {
                let render = |native| {
                    let state = create_render_state(default_wgpu_setup(), Default::default());
                    let probe = std::cell::OnceCell::new();
                    let mut content = base_content(1);
                    content.diagnostics = "Synthetic renderer facts\nqueue=bounded\nframe=complete";
                    content.input_report =
                        "Redacted input-routing fixture: no commands or secrets.";
                    let mut harness = Harness::builder()
                        .with_size(vec2(width, 960.7))
                        .with_pixels_per_point(scale)
                        .renderer(WgpuTestRenderer::from_render_state(state.clone()))
                        .build_ui_state(
                            |ui,
                             (open, actions, underlying): &mut (
                                bool,
                                Vec<InspectorAction>,
                                usize,
                            )| {
                                ui.ctx().set_theme(egui::ThemePreference::Dark);
                                ui.ctx().set_visuals(theme::default_visuals());
                                ui.style_mut().animation_time = 0.0;
                                if native {
                                    probe.get_or_init(|| PanelTestProbe::install(ui.ctx(), &state));
                                }
                                let (_, underlying_control) =
                                    ui.allocate_exact_size(vec2(12.0, 24.0), Sense::click());
                                underlying_control.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        "Underlying control",
                                    )
                                });
                                if underlying_control.clicked() {
                                    *underlying += 1;
                                }
                                if *open {
                                    if let Some(action) =
                                        show(ui.ctx(), ui.max_rect(), content.clone(), false)
                                    {
                                        actions.push(action);
                                        if action == InspectorAction::Close {
                                            *open = false;
                                        }
                                    }
                                }
                            },
                            (true, Vec::new(), 0),
                        );
                    harness.run();
                    assert!(harness.get_by_label("Close Session Inspector").is_focused());
                    let geometry = [
                        harness.get_by_label("Close Session Inspector").rect(),
                        harness.get_by_label("Reconnect").rect(),
                        harness.get_by_label(content.identity).rect(),
                    ];
                    let collapsed = harness.render().expect("collapsed Inspector framebuffer");
                    if native {
                        assert_eq!(
                            probe.get().unwrap().paints(),
                            1,
                            "only the Inspector frame is routed"
                        );
                    }
                    assert!(
                        collapsed
                            .pixels()
                            .filter(|pixel| pixel.0 == theme::SURFACE_OVERLAY.to_array())
                            .count()
                            > 10_000
                    );
                    assert!(
                        collapsed
                            .pixels()
                            .filter(|pixel| pixel.0 == theme::TEXT_PRIMARY.to_array())
                            .count()
                            > 20
                    );
                    harness.get_by_label("Diagnostics").click();
                    harness.run();
                    harness.get_by_label("Copy redacted routing report");
                    let expanded = harness.render().expect("expanded Inspector framebuffer");
                    assert_ne!(
                        collapsed, expanded,
                        "the expanded fixture must draw its body"
                    );
                    if native {
                        assert_eq!(probe.get().unwrap().paints(), 2);
                    }
                    harness.get_by_label("Open SFTP").click();
                    harness.run();
                    assert_eq!(harness.state().1, [InspectorAction::OpenSftp]);
                    harness.get_by_label("Underlying control").click();
                    harness.run();
                    assert_eq!(
                        harness.state().1,
                        [InspectorAction::OpenSftp, InspectorAction::Close]
                    );
                    assert_eq!(harness.state().2, 0, "first outside click is consumed");
                    harness.get_by_label("Underlying control").click();
                    harness.run();
                    assert_eq!(
                        harness.state().2,
                        1,
                        "the subsequent click reaches the uncovered control"
                    );
                    (collapsed, expanded, geometry)
                };
                assert_eq!(render(false), render(true), "scale={scale}, width={width}");
            }
        }
    }

    #[test]
    fn startup_diagnostics_disclosure_is_once_per_controller_attempt() {
        let mut content = base_content(71);
        content.startup_attempt = Some(101);
        content.diagnostics = "Finite startup evidence";
        let mut harness = Harness::builder()
            .with_size(vec2(760.0, 960.0))
            .build_ui_state(
                |ui, content: &mut InspectorContent<'static>| {
                    ui.style_mut().animation_time = 0.0;
                    show(ui.ctx(), ui.max_rect(), content.clone(), false);
                },
                content,
            );
        harness.run();
        harness.get_by_label("Finite startup evidence");
        harness.get_by_label("Diagnostics").click();
        harness.run();
        assert!(harness.query_by_label("Finite startup evidence").is_none());
        harness.run();
        assert!(harness.query_by_label("Finite startup evidence").is_none());
        harness.state_mut().startup_attempt = Some(102);
        harness.run();
        harness.get_by_label("Finite startup evidence");
        harness.state_mut().subject_id = 72;
        harness.state_mut().startup_attempt = None;
        harness.run();
        assert!(
            harness.query_by_label("Finite startup evidence").is_none(),
            "ordinary sibling stays collapsed"
        );
    }

    #[test]
    fn a_plain_shell_offers_reconnect_and_no_durable_session_facts() {
        let mut harness = harness_for(base_content(1));
        harness.run();

        harness.get_by_label("Reconnect");
        assert!(harness.query_by_label("Resume").is_none());
        assert!(harness.query_by_label("DURABLE SESSION").is_none());
    }

    #[test]
    fn a_persistent_strategy_offers_resume_and_shows_durable_session_facts() {
        let mut content = base_content(2);
        content.persistent_session = Some(PersistentSessionFacts {
            provider_label: "tmux",
            session_name: "build",
        });
        let mut harness = harness_for(content);
        harness.run();

        harness.get_by_label("Resume");
        assert!(harness.query_by_label("Reconnect").is_none());
        harness.get_by_label("DURABLE SESSION");
        harness.get_by_label("build");
    }

    #[test]
    fn sftp_action_does_not_expose_an_unavailable_reconnect() {
        let mut content = base_content(3);
        content.reconnect_available = false;
        let mut harness = harness_for(content);
        harness.run();
        harness.get_by_label("Open SFTP");
        assert!(harness.query_by_label("Reconnect").is_none());
    }

    #[test]
    fn disconnected_native_session_offers_resume_in_the_inspector() {
        let mut content = base_content(4);
        content.type_label = "Local shell";
        content.state = "Disconnected";
        content.transport = TransportFacts::Local;
        content.open_sftp_available = false;
        content.persistent_session = Some(PersistentSessionFacts {
            provider_label: "fesTerm session daemon",
            session_name: "existing-shell",
        });
        let mut harness = harness_for(content);
        harness.run();
        harness.get_by_label("Resume");
        harness.get_by_label("existing-shell");
        assert!(harness.query_by_label("Open SFTP").is_none());
    }
}
