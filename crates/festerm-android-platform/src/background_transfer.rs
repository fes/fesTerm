//! A user-started dataSync service owns the Android execution window. The
//! transfer, its authority, and its recovery state belong to the Rust caller.

use crate::native::{background_transfer_available, start_background_transfer};
use jni_legacy::{
    objects::{GlobalRef, JObject, JValue},
    sys::{jboolean, jint, jlong, JNI_FALSE, JNI_TRUE},
    JNIEnv, JavaVM,
};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicI64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundTransferStop {
    SystemStopped,
    UserCancelled,
    DeviceLocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundTransferCapability {
    Unsupported,
    Finite,
    Continued,
}

pub fn capability() -> BackgroundTransferCapability {
    if background_transfer_available().unwrap_or(false) {
        BackgroundTransferCapability::Continued
    } else {
        BackgroundTransferCapability::Unsupported
    }
}

type Stop = Arc<dyn Fn(BackgroundTransferStop) + Send + Sync>;

struct Attempt {
    started: Option<mpsc::SyncSender<Instant>>,
    stop: Stop,
}

static NEXT_TOKEN: AtomicI64 = AtomicI64::new(1);
static ATTEMPTS: Mutex<BTreeMap<jlong, Attempt>> = Mutex::new(BTreeMap::new());
const START_TIMEOUT: Duration = Duration::from_secs(2);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// One service attempt. Its Java dispatcher owns only the application context.
/// Dropping the handle retires the attempt and dismisses its native work.
pub struct BackgroundTransferTask {
    token: jlong,
    vm: JavaVM,
    dispatcher: GlobalRef,
    last_progress: Mutex<Option<Instant>>,
}

/// A foreground service request issued by the visible action. Waiting for
/// promotion happens on the transfer worker, never on the rendering thread.
pub struct PendingBackgroundTransferTask {
    task: BackgroundTransferTask,
    ready: mpsc::Receiver<Instant>,
    requested_at: Instant,
}

impl PendingBackgroundTransferTask {
    pub fn wait(self) -> Result<BackgroundTransferTask, &'static str> {
        wait_for_promotion(&self.ready, self.requested_at)?;
        Ok(self.task)
    }
}

fn wait_for_promotion(
    ready: &mpsc::Receiver<Instant>,
    requested_at: Instant,
) -> Result<(), &'static str> {
    const UNAVAILABLE: &str = "Android background transfer service did not become ready in time";
    let acknowledged_at = ready
        .recv_timeout(START_TIMEOUT.saturating_sub(requested_at.elapsed()))
        .map_err(|_| UNAVAILABLE)?;
    // The worker can arrive after the deadline and still find a buffered
    // reply. Only the time of the native acknowledgement grants admission.
    if acknowledged_at
        .checked_duration_since(requested_at)
        .is_some_and(|elapsed| elapsed <= START_TIMEOUT)
    {
        Ok(())
    } else {
        Err(UNAVAILABLE)
    }
}

impl BackgroundTransferTask {
    /// Call on a worker immediately after foreground user admission. Success
    /// means Android has already promoted the service and acknowledged this attempt.
    /// The stop callback runs on the Android main thread and must return promptly.
    pub fn start(stop: Stop) -> Result<Self, &'static str> {
        Self::request(stop)?.wait()
    }

    /// Submits the existing service request while Android still sees the app
    /// as resumed. This only issues the request. Wait for promotion before I/O.
    pub fn request(stop: Stop) -> Result<PendingBackgroundTransferTask, &'static str> {
        let requested_at = Instant::now();
        let token = NEXT_TOKEN
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |token| {
                token.checked_add(1)
            })
            .map_err(|_| "Android background transfer identifiers exhausted")?;
        let (started, ready) = mpsc::sync_channel(1);
        ATTEMPTS
            .lock()
            .map_err(|_| "Android background transfer state is unavailable")?
            .insert(
                token,
                Attempt {
                    started: Some(started),
                    stop,
                },
            );
        let (vm, dispatcher) = start_background_transfer(token).inspect_err(|_| {
            remove_attempt(token);
        })?;
        let task = Self {
            token,
            vm,
            dispatcher,
            last_progress: Mutex::new(None),
        };
        Ok(PendingBackgroundTransferTask {
            task,
            ready,
            requested_at,
        })
    }

    pub fn update_progress(&self, completed: u64, total: Option<u64>) {
        let Ok(mut previous) = self.last_progress.lock() else {
            return;
        };
        let now = Instant::now();
        if previous.is_some_and(|last| now.duration_since(last) < PROGRESS_INTERVAL) {
            return;
        }
        *previous = Some(now);
        let completed = i64::try_from(completed).unwrap_or(i64::MAX);
        let total = total.map_or(-1, |bytes| i64::try_from(bytes).unwrap_or(i64::MAX));
        self.call(
            "updateProgress",
            "(JJJ)V",
            &[
                JValue::Long(self.token),
                JValue::Long(completed),
                JValue::Long(total),
            ],
        );
    }

    pub fn finish(&self, _success: bool) {
        if remove_attempt(self.token).is_some() {
            self.call("finish", "(J)V", &[JValue::Long(self.token)]);
        }
    }

    fn call(&self, method: &str, signature: &str, args: &[JValue<'_, '_>]) {
        if let Ok(mut env) = self.vm.attach_current_thread() {
            let result = env.with_local_frame(4, |env| {
                env.call_method(self.dispatcher.as_obj(), method, signature, args)?;
                Ok::<_, jni_legacy::errors::Error>(())
            });
            if result.is_err() {
                let _ = env.exception_clear();
            }
        }
    }
}

impl Drop for BackgroundTransferTask {
    fn drop(&mut self) {
        self.finish(false);
    }
}

fn remove_attempt(token: jlong) -> Option<Attempt> {
    ATTEMPTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&token)
}

// The service calls this after promotion on the Android main thread. The
// waiting worker may already have left, in which case Java retires this start.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_BackgroundTransferService_nativeStarted(
    _env: JNIEnv,
    _class: JObject,
    token: jlong,
) -> jboolean {
    let mut attempts = ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());
    let Some(started) = attempts
        .get_mut(&token)
        .and_then(|attempt| attempt.started.take())
    else {
        return JNI_FALSE;
    };
    if started.send(Instant::now()).is_ok() {
        JNI_TRUE
    } else {
        attempts.remove(&token);
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_BackgroundTransferService_nativeStopped(
    _env: JNIEnv,
    _class: JObject,
    token: jlong,
    reason: jint,
) {
    if let Some(attempt) = remove_attempt(token) {
        let reason = match reason {
            1 => BackgroundTransferStop::UserCancelled,
            2 => BackgroundTransferStop::DeviceLocked,
            _ => BackgroundTransferStop::SystemStopped,
        };
        (attempt.stop)(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::{mpsc, wait_for_promotion, Duration, Instant, START_TIMEOUT};

    #[test]
    fn late_buffered_promotion_is_refused_even_when_the_worker_starts_late() {
        let requested_at = Instant::now() - START_TIMEOUT - Duration::from_millis(20);
        let deadline = requested_at + START_TIMEOUT;
        for (acknowledged_at, accepted) in [
            (deadline, true),
            (deadline + Duration::from_millis(1), false),
        ] {
            let (started, ready) = mpsc::sync_channel(1);
            started.send(acknowledged_at).unwrap();
            assert_eq!(wait_for_promotion(&ready, requested_at).is_ok(), accepted);
        }
    }
}
