//! Native service boundary. No terminal, UI or secret-store policy lives here.

use std::collections::VecDeque;
use zeroize::Zeroize;

pub const MAX_INPUT_BYTES: usize = 64 * 1024;
const MAX_INPUT_EVENTS: usize = 256;
#[cfg(any(test, all(target_os = "android", debug_assertions)))]
const INPUT_DIAGNOSTIC_LIMIT: usize = 128;

/// Fixed Android input-routing boundaries used by the opt-in debug trace.
///
/// Variants carry no input content, key codes, selectors, paths or credentials.
/// Callers report only whether the current boundary accepted the operation.
#[cfg(any(test, all(target_os = "android", debug_assertions)))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputDiagnosticStage {
    JniIngress,
    QueueDrain,
    TargetFilter,
    NativeKey,
    AppGate,
    AppField,
    AppTerminal,
}

#[cfg(any(test, all(target_os = "android", debug_assertions)))]
impl InputDiagnosticStage {
    fn label(self) -> &'static str {
        match self {
            Self::JniIngress => "jni_ingress",
            Self::QueueDrain => "queue_drain",
            Self::TargetFilter => "target_filter",
            Self::NativeKey => "native_key",
            Self::AppGate => "app_gate",
            Self::AppField => "app_field",
            Self::AppTerminal => "app_terminal",
        }
    }
}

/// A bounded, metadata-only trace for one debug Activity.
#[cfg(any(test, all(target_os = "android", debug_assertions)))]
pub(crate) struct InputDiagnostics {
    enabled: bool,
    remaining: std::sync::atomic::AtomicUsize,
}

#[cfg(any(test, all(target_os = "android", debug_assertions)))]
impl InputDiagnostics {
    pub(crate) fn new(debug_build: bool, requested: bool) -> Self {
        Self {
            enabled: debug_build && requested,
            remaining: std::sync::atomic::AtomicUsize::new(INPUT_DIAGNOSTIC_LIMIT),
        }
    }

    pub(crate) fn record(
        &self,
        stage: InputDiagnosticStage,
        input_sequence: Option<u64>,
        accepted: bool,
    ) -> Option<String> {
        use std::sync::atomic::Ordering;
        if !self.enabled {
            return None;
        }
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .ok()?;
        Some(format!(
            "fesTermInput stage={} sequence={} accepted={}",
            stage.label(),
            input_sequence.map_or_else(|| "none".to_owned(), |sequence| sequence.to_string()),
            accepted
        ))
    }
}

#[cfg(test)]
mod input_diagnostic_tests {
    use super::{Input, InputDiagnosticStage, InputDiagnostics, InputQueue};

    #[test]
    fn input_diagnostics_require_debug_explicit_opt_in_and_are_bounded() {
        for (debug, requested) in [(false, false), (false, true), (true, false)] {
            assert!(InputDiagnostics::new(debug, requested)
                .record(InputDiagnosticStage::AppTerminal, Some(7), true)
                .is_none());
        }
        let trace = InputDiagnostics::new(true, true);
        for record in 1..=128 {
            let line = trace
                .record(InputDiagnosticStage::NativeKey, Some(record), false)
                .unwrap();
            assert!(line.starts_with("fesTermInput stage=native_key sequence="));
        }
        assert!(trace
            .record(InputDiagnosticStage::AppTerminal, Some(129), true)
            .is_none());
    }

    #[test]
    fn input_diagnostic_record_contains_only_finite_metadata() {
        let trace = InputDiagnostics::new(true, true);
        let canary = "PRIVATE-input-canary-秘密";
        let mut queue = InputQueue::default();
        assert!(queue.push(Input {
            text: canary.into(),
            sequence: 9,
            ..Default::default()
        }));
        let batch = queue.take().unwrap();
        let line = trace
            .record(
                InputDiagnosticStage::JniIngress,
                Some(batch[0].sequence),
                true,
            )
            .unwrap();
        assert_eq!(
            line,
            "fesTermInput stage=jni_ingress sequence=9 accepted=true"
        );
        assert!(!line.contains(canary));
        assert_eq!(
            trace
                .record(InputDiagnosticStage::NativeKey, None, false)
                .unwrap(),
            "fesTermInput stage=native_key sequence=none accepted=false"
        );
    }
}

/// Character offsets, never UTF-16 offsets. Native code converts at the seam.
#[derive(Default)]
pub struct Input {
    pub target: u64,
    pub sequence: u64,
    pub kind: i32,
    pub text: String,
    pub start: usize,
    pub end: usize,
}

impl Drop for Input {
    fn drop(&mut self) {
        self.text.zeroize();
    }
}

#[derive(Default)]
pub struct InputQueue {
    events: VecDeque<Input>,
    bytes: usize,
    overflow: bool,
}

impl InputQueue {
    pub fn has_pending(&self) -> bool {
        self.overflow || !self.events.is_empty()
    }

    pub fn reject(&mut self) {
        self.clear();
        self.overflow = true;
    }

    pub fn push(&mut self, input: Input) -> bool {
        if self.overflow {
            return false;
        }
        if self.events.len() >= MAX_INPUT_EVENTS
            || input.text.len() > MAX_INPUT_BYTES.saturating_sub(self.bytes)
        {
            self.clear();
            self.overflow = true;
            return false;
        }
        self.bytes += input.text.len();
        self.events.push_back(input);
        true
    }

    /// Overflow is an explicit failure, never a partially replayed command.
    pub fn take(&mut self) -> Result<Vec<Input>, &'static str> {
        if std::mem::take(&mut self.overflow) {
            return Err("Android input overflowed. Input was cleared; reconnect before typing.");
        }
        let mut batch = Vec::new();
        while let Some(input) = self.events.front() {
            if input.kind == 3 && !batch.is_empty() {
                break;
            }
            let input = self.events.pop_front().expect("front exists");
            self.bytes -= input.text.len();
            batch.push(input);
        }
        Ok(batch)
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.bytes = 0;
        self.overflow = false;
    }
}

/// Result codes shared with `FestermActivity`. Unknown codes are failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthResult {
    Success,
    Cancelled,
    LockedOut,
    NoCredential,
    Unavailable,
}

impl AuthResult {
    pub fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Success,
            1 => Self::Cancelled,
            2 => Self::LockedOut,
            3 => Self::NoCredential,
            _ => Self::Unavailable,
        }
    }
}

pub type AuthCallback = Box<dyn FnOnce(AuthResult) + Send>;

/// The newest native authentication request. Replies and cancellations name
/// their request, so a late reply from a retired prompt cannot complete a newer
/// one and a stale cancellation cannot dismiss it.
#[derive(Default)]
pub struct AuthRequests {
    last: u64,
    pending: Option<(u64, AuthCallback)>,
}

impl AuthRequests {
    /// Returns the new token and any superseded request. The caller cancels the
    /// superseded prompt natively and completes it outside the owning lock.
    pub fn begin(&mut self, done: AuthCallback) -> (u64, Option<(u64, AuthCallback)>) {
        self.last = self.last.saturating_add(1);
        let superseded = self.pending.replace((self.last, done));
        (self.last, superseded)
    }

    /// Removes the callback only when `token` names the pending request.
    pub fn take(&mut self, token: u64) -> Option<AuthCallback> {
        match &self.pending {
            Some((pending, _)) if *pending == token => self.pending.take().map(|(_, done)| done),
            _ => None,
        }
    }

    pub fn take_pending(&mut self) -> Option<AuthCallback> {
        self.pending.take().map(|(_, done)| done)
    }
}

/// Validates a vertical hinge reported as fractions of the window width.
/// Anything else, including the activity's "no hinge" sentinel, is `None`.
pub fn hinge_span(left: f32, right: f32) -> Option<(f32, f32)> {
    (left.is_finite() && right.is_finite() && 0.0 <= left && left <= right && right <= 1.0)
        .then_some((left, right))
}

#[cfg(target_os = "android")]
pub mod background_transfer;
#[cfg(target_os = "android")]
mod native;
#[cfg(target_os = "android")]
pub use native::*;

#[cfg(test)]
mod hinge_tests {
    use super::hinge_span;

    #[test]
    fn hinge_spans_outside_the_window_or_reversed_are_ignored() {
        assert_eq!(hinge_span(0.49, 0.51), Some((0.49, 0.51)));
        assert_eq!(hinge_span(0.5, 0.5), Some((0.5, 0.5)));
        for (left, right) in [(-1.0, -1.0), (0.6, 0.4), (0.5, 1.2), (f32::NAN, 0.5)] {
            assert_eq!(hinge_span(left, right), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authentication_replies_and_cancellations_affect_only_their_request() {
        let mut requests = AuthRequests::default();
        let (first, superseded) = requests.begin(Box::new(|_| {}));
        assert!(superseded.is_none());
        let (second, superseded) = requests.begin(Box::new(|_| {}));
        assert_eq!(superseded.map(|(token, _)| token), Some(first));
        assert!(requests.take(first).is_none());
        assert!(requests.take(0).is_none());
        assert!(requests.take(second).is_some());
        assert!(requests.take(second).is_none());
        assert!(requests.take_pending().is_none());
    }

    #[test]
    fn unknown_authentication_codes_fail_closed() {
        assert_eq!(AuthResult::from_code(0), AuthResult::Success);
        assert_eq!(AuthResult::from_code(2), AuthResult::LockedOut);
        assert_eq!(AuthResult::from_code(3), AuthResult::NoCredential);
        for code in [-1, 4, 99, i32::MAX] {
            assert_eq!(AuthResult::from_code(code), AuthResult::Unavailable);
        }
    }

    #[test]
    fn overflow_rejects_the_whole_batch_and_reports_failure() {
        let mut queue = InputQueue::default();
        assert!(queue.push(Input {
            text: "command".into(),
            ..Input::default()
        }));
        assert!(!queue.push(Input {
            text: "x".repeat(MAX_INPUT_BYTES),
            ..Input::default()
        }));
        assert!(!queue.push(Input {
            text: "\n".into(),
            ..Input::default()
        }));
        assert!(queue.take().is_err());
        assert!(queue.take().unwrap().is_empty());
    }

    #[test]
    fn selection_starts_its_own_ordered_batch() {
        let mut queue = InputQueue::default();
        queue.push(Input {
            kind: 1,
            text: "é".into(),
            ..Input::default()
        });
        queue.push(Input {
            target: 0,
            sequence: 0,
            kind: 3,
            text: String::new(),
            start: 1,
            end: 1,
        });
        queue.push(Input {
            kind: 1,
            text: "b".into(),
            ..Input::default()
        });
        assert_eq!(queue.take().unwrap().len(), 1);
        let next = queue.take().unwrap();
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].kind, 3);
        assert_eq!(next[1].text, "b");
    }
}
