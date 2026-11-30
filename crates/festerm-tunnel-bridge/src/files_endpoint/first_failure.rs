//! One content-free failure fact for the existing Files tab error path.
use super::{file_client, rpc};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    },
};

#[derive(Clone, Copy, Debug)]
pub enum Channel {
    Browsing,
    Transfer,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_transfer_cleanup_retains_a_content_free_uncertainty_notice() {
        let first = FirstFailure::default();
        let error = file_client::Error::CleanupFailed {
            operation: Box::new(file_client::Error::LocalIo(io::ErrorKind::Interrupted)),
            cleanup: Box::new(file_client::Error::Remote {
                code: rpc::ErrorCode::Denied,
                recovery_path: Some("private-path-must-not-appear".into()),
            }),
        };
        first.record(Channel::Transfer, "upload", &error);
        let notice = first.details_or("missing".into());
        assert_eq!(
            notice,
            "Couldn’t confirm transfer cleanup. Check the files before trying again."
        );
        assert!(!notice.contains("private-path") && !notice.contains("completed"));
        first.record(
            Channel::Browsing,
            "keepalive",
            &file_client::Error::Cancelled,
        );
        assert_eq!(first.details_or("secondary".into()), notice);
    }
    #[test]
    fn earlier_browsing_fact_does_not_mask_later_typed_safety_notices() {
        use file_client::Error;
        fn denied() -> Error {
            Error::Remote {
                code: rpc::ErrorCode::Denied,
                recovery_path: Some("private-selector-payload".into()),
            }
        }
        fn cleanup() -> Error {
            Error::CleanupFailed {
                operation: Box::new(Error::LocalIo(io::ErrorKind::Interrupted)),
                cleanup: Box::new(denied()),
            }
        }
        let result_notice = "Couldn’t confirm whether the file operation completed. Check the files before trying again.";
        let cleanup_notice =
            "Couldn’t confirm transfer cleanup. Check the files before trying again.";
        let combined = "Couldn’t confirm whether the file operation completed or transfer cleanup finished. Check the files before trying again.";
        for (errors, expected) in [
            (
                vec![Error::UncertainFinish(Box::new(denied()))],
                result_notice,
            ),
            (
                vec![Error::UncertainDelete(Box::new(denied()))],
                result_notice,
            ),
            (
                vec![Error::Remote {
                    code: rpc::ErrorCode::RecoveryRequired,
                    recovery_path: Some("private-selector-payload".into()),
                }],
                result_notice,
            ),
            (vec![cleanup()], cleanup_notice),
            (
                vec![cleanup(), Error::UncertainFinish(Box::new(denied()))],
                combined,
            ),
            (
                vec![Error::UncertainDelete(Box::new(denied())), cleanup()],
                combined,
            ),
            (
                vec![Error::CleanupFailed {
                    operation: Box::new(Error::UncertainFinish(Box::new(denied()))),
                    cleanup: Box::new(denied()),
                }],
                combined,
            ),
        ] {
            let first = FirstFailure::default();
            first.record(Channel::Browsing, "stat", &denied());
            let fact = first.diagnostic_for_test();
            assert!(
                fact.contains("Browsing") && fact.contains("remote") && fact.contains("Denied")
            );
            for error in errors {
                first.record(Channel::Transfer, "upload", &error);
            }
            first.record(Channel::Browsing, "authority", &Error::Cancelled);
            assert_eq!(first.diagnostic_for_test(), fact);
            let notice = first.details_or("private-selector-payload fallback".into());
            assert_eq!(notice, expected);
            assert!(!notice.contains("private") && !fact.contains("private"));
            assert!(!notice.contains("Reconnect"));
        }
    }
}

impl Channel {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Browsing => "browsing",
            Self::Transfer => "transfer",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Fact {
    channel: Channel,
    stage: &'static str,
    class: &'static str,
    io_kind: Option<io::ErrorKind>,
    remote: Option<rpc::ErrorCode>,
}

#[derive(Default)]
struct FailureState {
    first: OnceLock<Fact>,
    result_uncertain: AtomicBool,
    cleanup_uncertain: AtomicBool,
}

#[derive(Clone, Default)]
pub struct FirstFailure(Arc<FailureState>);

impl FirstFailure {
    #[cfg(test)]
    pub(super) fn diagnostic_for_test(&self) -> String {
        format!("{:?}", self.0.first.get())
    }

    fn retain_notices(&self, error: &file_client::Error) {
        use file_client::Error;
        match error {
            Error::CleanupFailed { operation, cleanup } => {
                self.0.cleanup_uncertain.store(true, Ordering::Release);
                self.retain_notices(operation);
                self.retain_notices(cleanup);
            }
            Error::UncertainFinish(cause) | Error::UncertainDelete(cause) => {
                self.0.result_uncertain.store(true, Ordering::Release);
                self.retain_notices(cause);
            }
            Error::Remote {
                code: rpc::ErrorCode::RecoveryRequired,
                ..
            } => {
                self.0.result_uncertain.store(true, Ordering::Release);
            }
            _ => {}
        }
    }

    pub(super) fn record(&self, channel: Channel, stage: &'static str, error: &file_client::Error) {
        // A later typed safety notice must survive an earlier browsing fact.
        // Keep that earliest diagnostic immutable and latch notices separately.
        self.retain_notices(error);
        use file_client::Error;
        let (class, io_kind, remote) = match error {
            Error::Closed => ("closed", None, None),
            Error::Cancelled => ("cancelled", None, None),
            Error::Deadline => ("deadline", None, None),
            Error::Invalid => ("invalid", None, None),
            Error::Protocol => ("protocol", None, None),
            Error::Transport(kind) | Error::OpeningTransport { kind, .. } => {
                ("transport", Some(*kind), None)
            }
            Error::LocalIo(kind) => ("local_io", Some(*kind), None),
            Error::UploadCheckpoint(_) => ("checkpoint", None, None),
            Error::CleanupFailed { .. } => ("cleanup_unconfirmed", None, None),
            Error::Remote {
                code: rpc::ErrorCode::RecoveryRequired,
                ..
            } => (
                "recovery_required",
                None,
                Some(rpc::ErrorCode::RecoveryRequired),
            ),
            Error::Remote { code, .. } => ("remote", None, Some(*code)),
            Error::UncertainFinish(_) => ("uncertain_finish", None, None),
            Error::UncertainDelete(_) => ("uncertain_delete", None, None),
        };
        let fact = Fact {
            channel,
            stage,
            class,
            io_kind,
            remote,
        };
        if self.0.first.set(fact).is_ok() {
            tracing::warn!(target: "festerm::sftp", channel = fact.channel.label(), stage = fact.stage,
                class = fact.class, io_kind = ?fact.io_kind, remote_code = ?fact.remote,
                "First Files failure retained before tab retirement");
        }
    }

    pub fn details_or(&self, fallback: String) -> String {
        let first = self.0.first.get();
        let result_uncertain = self.0.result_uncertain.load(Ordering::Acquire);
        let cleanup_uncertain = self.0.cleanup_uncertain.load(Ordering::Acquire);
        match (result_uncertain, cleanup_uncertain) {
            (true, true) => return "Couldn’t confirm whether the file operation completed or transfer cleanup finished. Check the files before trying again.".into(),
            (true, false) => return "Couldn’t confirm whether the file operation completed. Check the files before trying again.".into(),
            (false, true) => return "Couldn’t confirm transfer cleanup. Check the files before trying again.".into(),
            (false, false) => {}
        }
        let Some(fact) = first else {
            return fallback;
        };
        let reason = match fact.class {
            "deadline" => "timed out",
            "closed" => "was closed",
            "cancelled" => "was interrupted",
            "transport" => "was interrupted",
            "remote" => "was refused by the host",
            _ => "could not continue",
        };
        format!(
            "The file {} connection {reason}. Reconnect.",
            fact.channel.label()
        )
    }
}
