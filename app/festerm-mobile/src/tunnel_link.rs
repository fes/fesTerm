//! Dev Tunnel flows (ADR 0061): blocking `festerm-mobile-tunnels` calls run on
//! short-lived worker threads and report back through channels, so the UI
//! thread never waits on GitHub or the tunnel service.

use std::sync::{mpsc, Arc};

use eframe::egui::{self, Rect};
use festerm_mobile_tunnels::{
    Attachment, CancelToken, SignIn, SignInPrompt, TunnelClient, TunnelDescription, TunnelError,
    TunnelInfo,
};

use super::profiles::TunnelSpec;
use super::theme::{color, space, type_scale};
use super::widgets::{
    bottom_sheet, button, caption_label, card, footnote, sheet_title, ButtonKind,
};

/// Only closed, value-free lifecycle/UI labels may enter native process logs.
pub(super) enum SignInProgress {
    NativeInactive,
    NativeLocked,
    NativeSuspended,
    NativeResumed,
    UiAdoptDone,
}

pub(super) fn sign_in_progress(event: SignInProgress) {
    use std::io::Write as _;
    let label = match event {
        SignInProgress::NativeInactive => "native-content-inactive",
        SignInProgress::NativeLocked => "native-content-locked",
        SignInProgress::NativeSuspended => "native-suspended",
        SignInProgress::NativeResumed => "native-resumed",
        SignInProgress::UiAdoptDone => "ui-adopt-done",
    };
    let _ = writeln!(std::io::stderr(), "festerm-sign-in event={label}");
}

pub(super) enum Poll<T> {
    Pending,
    Done(T),
    /// The worker vanished without a result; treated as a failed attempt.
    Lost,
}

/// One blocking call on its own thread. Dropping it cancels the call.
pub(super) struct Job<T> {
    rx: mpsc::Receiver<T>,
    cancel: CancelToken,
}

impl<T: Send + 'static> Job<T> {
    pub(super) fn spawn(
        ctx: &egui::Context,
        work: impl FnOnce(&CancelToken) -> T + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("festerm-tunnel-job".to_owned())
            .spawn(move || {
                let _ = tx.send(work(&token));
                ctx.request_repaint();
            });
        Self { rx, cancel }
    }

    pub(super) fn poll(&self) -> Poll<T> {
        match self.rx.try_recv() {
            Ok(value) => Poll::Done(value),
            Err(mpsc::TryRecvError::Empty) => Poll::Pending,
            Err(mpsc::TryRecvError::Disconnected) => Poll::Lost,
        }
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[cfg(test)]
impl<T: Send + 'static> Job<T> {
    /// An in-flight request that never reaches a service; dropping it ends the
    /// worker with `cancelled`.
    pub(super) fn parked(ctx: &egui::Context, cancelled: T) -> Self {
        Self::spawn(ctx, move |cancel| {
            while !cancel.is_cancelled() {
                std::thread::park_timeout(std::time::Duration::from_millis(10));
            }
            cancelled
        })
    }
}

/// What to do once a sign-in finishes.
pub(super) enum Resume {
    Nothing,
    /// Retry connecting this profile (in this tab when it is a re-attach).
    Connect {
        profile: String,
        tab: Option<u64>,
    },
}

pub(super) struct SignInFlow {
    pub(super) start: Option<Job<Result<SignIn, TunnelError>>>,
    /// The finished start job; its token governs the whole sign-in, so it
    /// must outlive the call that returned the code.
    pub(super) started: Option<Job<Result<SignIn, TunnelError>>>,
    pub(super) active: Option<SignIn>,
    pub(super) error: Option<String>,
    pub(super) resume: Resume,
    pub(super) expected: Option<String>,
    pub(super) effects: SignInEffects,
}

const VERIFICATION_URI: &str = "https://github.com/login/device";

#[derive(Default)]
pub(super) struct SignInEffects {
    attempted: bool,
    copied: Option<bool>,
    opened: Option<bool>,
    browser: Option<mpsc::Receiver<bool>>,
}

impl SignInEffects {
    /// Outcomes a preview shows without touching the clipboard or a browser.
    #[cfg(test)]
    pub(super) fn preview(copied: bool, opened: bool) -> Self {
        Self {
            attempted: true,
            copied: Some(copied),
            opened: Some(opened),
            browser: None,
        }
    }

    fn initial_with(
        &mut self,
        copy: impl FnOnce() -> bool,
        open: impl FnOnce() -> mpsc::Receiver<bool>,
    ) {
        if self.attempted {
            return;
        }
        self.attempted = true;
        self.copied = Some(copy());
        self.browser = Some(open());
    }

    fn initial_for(
        &mut self,
        sign_in: &SignIn,
        copy: impl FnOnce() -> bool,
        open: impl FnOnce() -> mpsc::Receiver<bool>,
    ) -> Result<(), TunnelError> {
        if let festerm_mobile_tunnels::SignInState::Failed(error) = sign_in.state() {
            return Err(error);
        }
        self.initial_with(copy, open);
        Ok(())
    }

    pub(super) fn initial(
        &mut self,
        sign_in: &SignIn,
        ctx: &egui::Context,
    ) -> Result<(), TunnelError> {
        self.initial_for(
            sign_in,
            || festerm_ios_window::set_clipboard_text(&sign_in.prompt().user_code),
            || Self::open(ctx),
        )
    }

    fn open(ctx: &egui::Context) -> mpsc::Receiver<bool> {
        let (sender, receiver) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        festerm_ios_window::open_url_with_completion(VERIFICATION_URI, move |opened| {
            let _ = sender.try_send(opened);
            ctx.request_repaint();
        });
        receiver
    }

    pub(super) fn poll(&mut self) {
        if let Some(receiver) = &self.browser {
            match receiver.try_recv() {
                Ok(opened) => {
                    self.opened = Some(opened);
                    self.browser = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.opened = Some(false);
                    self.browser = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    pub(super) fn handle(&mut self, action: SignInAction, code: &str, ctx: &egui::Context) {
        match action {
            SignInAction::CopyCode => {
                self.copied = Some(festerm_ios_window::set_clipboard_text(code));
            }
            SignInAction::OpenBrowser if self.browser.is_none() => {
                self.opened = None;
                self.browser = Some(Self::open(ctx));
            }
            _ => {}
        }
    }
}

pub(super) enum ConnectStage {
    Describing(Job<Result<TunnelDescription, TunnelError>>),
    /// The host is new or changed and waits for the person's decision.
    Verify(TunnelDescription),
    Attaching(Job<Result<Attachment, TunnelError>>),
}

pub(super) struct ConnectFlow {
    pub(super) spec: TunnelSpec,
    /// Set for an explicit re-attach of an existing tab.
    pub(super) tab: Option<u64>,
    /// Identifies the tab to the host so it can reclaim its own attachment.
    pub(super) client: festerm_mobile_tunnels::ClientId,
    /// A background reconnect: never prompts and never takes over.
    pub(super) automatic: bool,
    pub(super) stage: ConnectStage,
}

pub(super) struct TunnelList {
    pub(super) account: String,
    pub(super) job: Option<Job<Result<Vec<TunnelInfo>, TunnelError>>>,
    pub(super) items: Vec<TunnelInfo>,
    pub(super) error: Option<String>,
}

#[derive(Default)]
pub(super) struct TunnelUi {
    pub(super) client: Option<Arc<TunnelClient>>,
    pub(super) sign_in: Option<SignInFlow>,
    pub(super) connect: Option<ConnectFlow>,
    pub(super) list: Option<TunnelList>,
    /// Why the last re-attach of a tab failed, shown on its banner.
    pub(super) attach_error: Option<String>,
    /// A fixed prompt for deterministic previews.
    #[cfg(test)]
    pub(super) preview_prompt: Option<SignInPrompt>,
    /// The copy/browser outcomes a preview prompt reports.
    #[cfg(test)]
    pub(super) preview_effects: Option<SignInEffects>,
    /// Renders connect-flow sheets without accepting their decisions.
    #[cfg(test)]
    pub(super) preview_inert: bool,
    /// Keeps a fixture's editor choices instead of the live backend's.
    #[cfg(test)]
    pub(super) preview_editor: bool,
}

/// Who held a session, in words for a notice.
pub(super) fn holder_label(by: Option<festerm_mobile_tunnels::Displacer>) -> &'static str {
    use festerm_mobile_tunnels::Displacer;
    match by {
        Some(Displacer::Local) => "the host computer",
        Some(Displacer::Remote) => "another device",
        _ => "another client",
    }
}

/// A message that is safe to show and tells the person what to do next.
pub(super) fn describe_error(error: &TunnelError) -> String {
    match error {
        TunnelError::SessionInUse { by } => format!(
            "The session is in use on {}. Turn on \u{201c}Take over if attached\u{201d} in this \
             profile to attach anyway.",
            holder_label(*by)
        ),
        other => other.to_string(),
    }
}

pub(super) struct SignInView<'a> {
    pub(super) prompt: Option<&'a SignInPrompt>,
    pub(super) error: Option<&'a str>,
    pub(super) effects: Option<&'a SignInEffects>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SignInAction {
    None,
    CopyCode,
    OpenBrowser,
    Retry,
    Cancel,
}

/// GitHub device-code sign-in (mock-up 13).
pub(super) fn sign_in_sheet(
    ctx: &egui::Context,
    bounds: Rect,
    view: &SignInView<'_>,
) -> SignInAction {
    let mut action = SignInAction::None;
    let outcome = bottom_sheet(ctx, "tunnel-sign-in", bounds, |ui| {
        if sheet_title(ui, "Sign in with GitHub", None) {
            action = SignInAction::Cancel;
        }
        match (view.prompt, view.error) {
            (_, Some(error)) => {
                ui.label(egui::RichText::new(error).color(color::DANGER));
                if button(ui, ButtonKind::Primary, "Sign in again", true).clicked() {
                    action = SignInAction::Retry;
                }
            }
            (Some(prompt), None) => {
                ui.label(
                    egui::RichText::new("Authorize Microsoft Dev Tunnels on GitHub.")
                        .size(type_scale::CAPTION + 0.5)
                        .color(color::TEXT_MUTED),
                );
                card(ui, |ui| {
                    ui.add_space(space::LG);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(&prompt.user_code)
                                .monospace()
                                .size(32.0)
                                .strong()
                                .color(color::TEXT),
                        );
                        ui.label(
                            egui::RichText::new(VERIFICATION_URI)
                                .size(type_scale::CAPTION)
                                .color(color::ACCENT_TEXT),
                        );
                    });
                    ui.add_space(space::LG);
                });
                match view.effects.and_then(|effects| effects.copied) {
                    Some(true) => footnote(ui, "Code copied. Paste it into GitHub."),
                    Some(false) => footnote(ui, "Could not copy. Enter the code above."),
                    None => footnote(ui, "Enter this code on GitHub."),
                }
                match view.effects.and_then(|effects| effects.opened) {
                    Some(true) => footnote(ui, "Browser opened."),
                    Some(false) => footnote(ui, "Could not open browser. Try again."),
                    None => footnote(ui, "Waiting for browser…"),
                }
                let browser_pending = view
                    .effects
                    .is_some_and(|effects| effects.browser.is_some());
                if button(ui, ButtonKind::Primary, "Open browser", !browser_pending).clicked() {
                    action = SignInAction::OpenBrowser;
                }
                if button(ui, ButtonKind::Secondary, "Copy again", true).clicked() {
                    action = SignInAction::CopyCode;
                }
                footnote(ui, "Waiting for sign-in…");
            }
            (None, None) => {
                ui.label(
                    egui::RichText::new("Contacting GitHub\u{2026}")
                        .size(type_scale::BODY)
                        .color(color::TEXT_MUTED),
                );
            }
        }
        if button(ui, ButtonKind::Secondary, "Cancel", true).clicked() {
            action = SignInAction::Cancel;
        }
    });
    if outcome.dismissed {
        action = SignInAction::Cancel;
    }
    action
}

/// A non-dismissable status sheet with a Cancel button; returns whether it
/// was chosen.
pub(super) fn progress_sheet(ctx: &egui::Context, bounds: Rect, title: &str, detail: &str) -> bool {
    let mut cancel = false;
    bottom_sheet(ctx, "tunnel-progress", bounds, |ui| {
        if sheet_title(ui, title, None) {
            cancel = true;
        }
        caption_label(ui, detail);
        if button(ui, ButtonKind::Secondary, "Cancel", true).clicked() {
            cancel = true;
        }
    });
    cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_attempts_once_and_keeps_copy_and_browser_results_independent() {
        for (copied, opened) in [(true, true), (true, false), (false, true), (false, false)] {
            let mut effects = SignInEffects::default();
            let (sender, receiver) = mpsc::sync_channel(1);
            effects.initial_with(|| copied, || receiver);
            effects.initial_with(
                || panic!("duplicate clipboard attempt"),
                || panic!("duplicate browser attempt"),
            );
            effects.poll();
            assert_eq!(effects.copied, Some(copied));
            assert_eq!(effects.opened, None, "dispatch is not completion");
            sender.try_send(opened).unwrap();
            effects.poll();
            assert_eq!(effects.opened, Some(opened));
        }
    }

    #[test]
    fn sign_in_finishes_native_copy_before_browser_handoff() {
        use std::cell::RefCell;
        let calls = RefCell::new(Vec::new());
        let clipboard = RefCell::new(String::from("stale fixture"));
        let mut effects = SignInEffects::default();
        let (_sender, receiver) = mpsc::sync_channel(1);
        effects.initial_with(
            || {
                *clipboard.borrow_mut() = "fresh fixture".into();
                calls.borrow_mut().push("copy completed");
                true
            },
            || {
                assert_eq!(*clipboard.borrow(), "fresh fixture");
                calls.borrow_mut().push("browser handoff");
                receiver
            },
        );
        assert_eq!(*calls.borrow(), ["copy completed", "browser handoff"]);
        assert_eq!(effects.copied, Some(true));
        assert_eq!(effects.opened, None, "browser dispatch is not completion");
    }

    #[test]
    fn canceled_sign_in_cannot_deliver_browser_result_to_its_replacement() {
        let mut original = SignInEffects::default();
        let (old_sender, old_receiver) = mpsc::sync_channel(1);
        original.initial_with(|| true, || old_receiver);
        drop(original);
        let mut replacement = SignInEffects::default();
        let (sender, receiver) = mpsc::sync_channel(1);
        replacement.initial_with(|| false, || receiver);
        assert!(old_sender.try_send(true).is_err());
        replacement.poll();
        assert_eq!(replacement.copied, Some(false));
        assert_eq!(replacement.opened, None);
        sender.try_send(false).unwrap();
        replacement.poll();
        assert_eq!(replacement.opened, Some(false));
    }
    #[test]
    fn cancelled_ready_sign_in_refuses_initial_clipboard_and_browser_effects() {
        let activity = festerm_mobile_tunnels::SignInActivity::default();
        let ready = festerm_mobile_tunnels::testing::pending_sign_in_fixture(activity.capture());
        activity.cancel(); // Native content lock after worker completion, before adoption.
        let mut effects = SignInEffects::default();
        let result = effects.initial_for(
            &ready,
            || panic!("stale clipboard effect"),
            || panic!("stale browser effect"),
        );
        assert_eq!(result, Err(TunnelError::Cancelled));
        assert!(!effects.attempted);
        assert!(effects.browser.is_none());
    }
}
