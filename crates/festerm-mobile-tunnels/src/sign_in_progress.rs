//! Closed progress labels only: authentication values and errors never enter this sink.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    ForegroundOn,
    ForegroundOff,
    PollPaused,
    PollAdmitted,
    PollIssued,
    PollReturnedOk,
    PollReturnedErr,
    IdentityReady,
    PersistEnter,
    StoreAcquired,
    VaultStored,
    AccountStored,
    PersistExit,
    StateDone,
    StateFailed,
}

impl Event {
    fn label(self) -> &'static str {
        match self {
            Self::ForegroundOn => "foreground-on",
            Self::ForegroundOff => "foreground-off",
            Self::PollPaused => "poll-paused",
            Self::PollAdmitted => "poll-admitted",
            Self::PollIssued => "poll-issued",
            Self::PollReturnedOk => "poll-returned-ok",
            Self::PollReturnedErr => "poll-returned-err",
            Self::IdentityReady => "identity-ready",
            Self::PersistEnter => "persist-enter",
            Self::StoreAcquired => "store-acquired",
            Self::VaultStored => "vault-stored",
            Self::AccountStored => "account-stored",
            Self::PersistExit => "persist-exit",
            Self::StateDone => "state-done",
            Self::StateFailed => "state-failed",
        }
    }
}

pub(crate) fn emit(event: Event) {
    emit_to(event, &mut std::io::stderr());
    #[cfg(test)]
    EVENTS.with(|events| events.borrow_mut().push(event));
}

fn emit_to(event: Event, output: &mut impl std::io::Write) {
    // Logging failure must not turn an authentication result into a panic.
    let _ = writeln!(output, "festerm-sign-in event={}", event.label());
}

#[cfg(test)]
thread_local! {
    static EVENTS: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn take() -> Vec<Event> {
    EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_closed_and_output_failure_is_ignored() {
        let events = [
            Event::ForegroundOn,
            Event::ForegroundOff,
            Event::PollPaused,
            Event::PollAdmitted,
            Event::PollIssued,
            Event::PollReturnedOk,
            Event::PollReturnedErr,
            Event::IdentityReady,
            Event::PersistEnter,
            Event::StoreAcquired,
            Event::VaultStored,
            Event::AccountStored,
            Event::PersistExit,
            Event::StateDone,
            Event::StateFailed,
        ];
        let mut output = Vec::new();
        for event in events {
            emit_to(event, &mut output);
        }
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.lines().count(), events.len());
        assert!(text.lines().all(|line| line
            .strip_prefix("festerm-sign-in event=")
            .unwrap()
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'-')));
        struct Failed;
        impl std::io::Write for Failed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        emit_to(Event::StateDone, &mut Failed);
    }
}
