//! Bounded automatic retry for the opening handshake of a restored HOST view.

use festerm_host_protocol::Refusal;
use festerm_tunnel_bridge::{
    file_client::{Error as FilesProtocolError, OpeningPhase},
    file_protocol::ErrorCode,
    host_client::{
        ordinary::{FilesError, OrdinaryAccountGuard},
        Failure,
    },
};
use festerm_tunnel_client::host_control::Error as ControlError;
use std::{future::Future, io::ErrorKind, time::Duration};
use tokio::time::{sleep, sleep_until, Instant};
use tokio_util::sync::CancellationToken;

const OPEN_BUDGET: Duration = Duration::from_secs(8);
const BACKOFF: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(1500)];

#[derive(Debug)]
pub(super) enum OpenFailure {
    Cancelled,
    Deadline,
    Files(FilesError),
}

impl OpenFailure {
    pub(super) fn message(self) -> String {
        match self {
            Self::Cancelled => "Files reconnect was cancelled".into(),
            Self::Deadline => "Files reconnect timed out. Reconnect to try again.".into(),
            Self::Files(error) => super::files_open_error("Could not connect to files", error),
        }
    }
}

fn retryable(error: &FilesError) -> bool {
    matches!(
        error,
        FilesError::Files(FilesProtocolError::OpeningTransport {
            phase: OpeningPhase::Ready,
            kind: ErrorKind::UnexpectedEof,
        }) | FilesError::Files(FilesProtocolError::Remote {
            code: ErrorCode::Busy,
            ..
        }) | FilesError::Host(Failure::Control(ControlError::Refused(Refusal::Busy)))
    )
}

fn check_current(
    cancel: &CancellationToken,
    guard: &OrdinaryAccountGuard,
    deadline: Instant,
) -> Result<(), OpenFailure> {
    if cancel.is_cancelled() {
        return Err(OpenFailure::Cancelled);
    }
    guard.check().map_err(|_| OpenFailure::Cancelled)?;
    if cancel.is_cancelled() {
        return Err(OpenFailure::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(OpenFailure::Deadline);
    }
    Ok(())
}

/// The opener is invoked once per fresh channel with the caller's pinned
/// inputs. It returns at READY, before metadata or pane operations.
pub(super) async fn open<T, F: Future<Output = Result<T, FilesError>>>(
    cancel: &CancellationToken,
    guard: &OrdinaryAccountGuard,
    mut attempt: impl FnMut() -> F,
) -> Result<T, OpenFailure> {
    let deadline = Instant::now() + OPEN_BUDGET;
    let attempts = async {
        let mut delays = BACKOFF.into_iter();
        loop {
            check_current(cancel, guard, deadline)?;
            let result = attempt().await;
            check_current(cancel, guard, deadline)?;
            match result {
                Ok(files) => return Ok(files),
                Err(error) if retryable(&error) => match delays.next() {
                    Some(delay) => sleep(delay).await,
                    None => return Err(OpenFailure::Files(error)),
                },
                Err(error) => return Err(OpenFailure::Files(error)),
            }
        }
    };
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(OpenFailure::Cancelled),
        _ = sleep_until(deadline) => Err(OpenFailure::Deadline),
        result = attempts => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_host_protocol::ContractError;
    use std::{
        cell::Cell,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
    };

    fn guard(cancel: &CancellationToken) -> OrdinaryAccountGuard {
        OrdinaryAccountGuard::new(cancel.clone(), Arc::new(|| Ok(())))
    }

    fn ready_eof() -> FilesError {
        FilesError::Files(FilesProtocolError::OpeningTransport {
            phase: OpeningPhase::Ready,
            kind: ErrorKind::UnexpectedEof,
        })
    }

    #[tokio::test(start_paused = true)]
    async fn retries_only_three_fresh_openers_with_backoff() {
        let cancel = CancellationToken::new();
        let attempts = Cell::new(0);
        let start = Instant::now();
        let result = open(&cancel, &guard(&cancel), || async {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            assert_eq!(
                start.elapsed(),
                [Duration::ZERO, BACKOFF[0], BACKOFF[0] + BACKOFF[1]][attempt]
            );
            Err::<(), _>(match attempt {
                0 => ready_eof(),
                1 => FilesError::Files(FilesProtocolError::Remote {
                    code: ErrorCode::Busy,
                    recovery_path: None,
                }),
                _ => FilesError::Host(Failure::Control(ControlError::Refused(Refusal::Busy))),
            })
        })
        .await;
        assert_eq!(attempts.get(), 3);
        assert!(matches!(
            result,
            Err(OpenFailure::Files(FilesError::Host(Failure::Control(
                ControlError::Refused(Refusal::Busy)
            ))))
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn ready_channel_after_a_transient_eof_is_returned_without_another_open() {
        let cancel = CancellationToken::new();
        let mut script = [Err(ready_eof()), Ok(42)].into_iter();
        let result = open(&cancel, &guard(&cancel), || {
            std::future::ready(script.next().expect("opened again after READY"))
        })
        .await;
        assert_eq!(result.unwrap(), 42);
    }

    #[tokio::test(start_paused = true)]
    async fn all_openers_and_backoff_share_one_absolute_deadline() {
        let cancel = CancellationToken::new();
        let attempts = Cell::new(0);
        let start = Instant::now();
        let result = open(&cancel, &guard(&cancel), || async {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            sleep(Duration::from_secs(5)).await;
            if attempt == 0 {
                Err(ready_eof())
            } else {
                Ok(())
            }
        })
        .await;
        assert!(matches!(result, Err(OpenFailure::Deadline)));
        assert_eq!(attempts.get(), 2);
        assert_eq!(start.elapsed(), OPEN_BUDGET);
    }

    #[tokio::test(start_paused = true)]
    async fn cancellation_during_backoff_prevents_another_open() {
        let cancel = CancellationToken::new();
        let guard = guard(&cancel);
        let attempts = Cell::new(0);
        let start = Instant::now();
        let (result, ()) = tokio::join!(
            open(&cancel, &guard, || async {
                attempts.set(attempts.get() + 1);
                Err::<(), _>(ready_eof())
            }),
            async {
                sleep(BACKOFF[0] / 2).await;
                cancel.cancel();
            },
        );
        assert!(matches!(result, Err(OpenFailure::Cancelled)));
        assert_eq!(attempts.get(), 1);
        assert_eq!(start.elapsed(), BACKOFF[0] / 2);
    }

    #[tokio::test(start_paused = true)]
    async fn account_guard_is_checked_again_before_reopening() {
        let cancel = CancellationToken::new();
        let current = Arc::new(AtomicBool::new(true));
        let shared = current.clone();
        let guard = OrdinaryAccountGuard::new(
            cancel.clone(),
            Arc::new(move || {
                shared
                    .load(Ordering::SeqCst)
                    .then_some(())
                    .ok_or(ContractError::Stale)
            }),
        );
        let attempts = Cell::new(0);
        let (result, ()) = tokio::join!(
            open(&cancel, &guard, || async {
                attempts.set(attempts.get() + 1);
                Err::<(), _>(ready_eof())
            }),
            async {
                sleep(BACKOFF[0] / 2).await;
                current.store(false, Ordering::SeqCst);
            },
        );
        assert!(matches!(result, Err(OpenFailure::Cancelled)));
        assert_eq!(attempts.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn nonretryable_open_failures_do_not_wait_or_launch_again() {
        let cancel = CancellationToken::new();
        let guard = guard(&cancel);
        let start = Instant::now();
        for error in [
            FilesError::Host(Failure::BindingMismatch),
            FilesError::Host(Failure::MissingApproval),
            FilesError::Host(Failure::Control(ControlError::Contract(
                ContractError::Busy,
            ))),
            FilesError::Files(FilesProtocolError::Protocol),
            FilesError::Files(FilesProtocolError::Remote {
                code: ErrorCode::Denied,
                recovery_path: None,
            }),
            FilesError::Files(FilesProtocolError::OpeningTransport {
                phase: OpeningPhase::HostDescription,
                kind: ErrorKind::UnexpectedEof,
            }),
            FilesError::Files(FilesProtocolError::Transport(ErrorKind::UnexpectedEof)),
        ] {
            let mut script = Some(error);
            let result = open(&cancel, &guard, || {
                let error = script.take().expect("only one attempt");
                async move {
                    tokio::task::yield_now().await;
                    Err::<(), _>(error)
                }
            })
            .await;
            assert!(matches!(result, Err(OpenFailure::Files(_))));
        }
        assert_eq!(start.elapsed(), Duration::ZERO);
    }
}
