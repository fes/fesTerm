//! UIKit owns the finite assertion. BackgroundTasks owns the stronger iOS 26+
//! assertion when it grants one. All retained UIKit state stays on the main queue.

use super::{
    construction,
    lease::{Completion, Lease, Progress},
    BackgroundTransferCapability, BackgroundTransferStop, StopCallback,
};
use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchQueueGlobalPriority, DispatchTime, GlobalQueueIdentifier};
use objc2::{
    msg_send,
    rc::{autoreleasepool, Allocated, Retained},
    runtime::{AnyClass, AnyObject, Bool, ProtocolObject},
    sel,
};
use objc2_foundation::{
    MainThreadMarker, NSBundle, NSError, NSNotification, NSNotificationCenter, NSObjectProtocol,
    NSProgress, NSString, NSUUID,
};
use objc2_ui_kit::{
    UIApplication, UIApplicationProtectedDataWillBecomeUnavailable, UIApplicationState,
    UIBackgroundTaskIdentifier, UIBackgroundTaskInvalid,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::NonNull,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Weak,
    },
    time::{Duration, Instant},
};

#[link(name = "BackgroundTasks", kind = "framework")]
unsafe extern "C" {}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
const START_TIMEOUT: Duration = Duration::from_secs(2);
const FOREGROUND_REQUEST_BUDGET: Duration = Duration::from_millis(100);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

struct NativeTask {
    finite: Option<UIBackgroundTaskIdentifier>,
    continued: Option<Retained<AnyObject>>,
    request: Option<String>,
    lock_observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

thread_local! {
    static TASKS: RefCell<HashMap<u64, NativeTask>> = RefCell::default();
}

pub(super) struct BackgroundTransferTask {
    id: u64,
    lease: Arc<Lease>,
}

impl BackgroundTransferTask {
    pub(super) fn start(stop: StopCallback, want_continued: bool) -> Result<Self, &'static str> {
        let id = NEXT_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| "Background transfer identifiers are exhausted")?;
        let task = Self {
            id,
            lease: Arc::new(Lease::new(stop)),
        };
        if let Some(main) = MainThreadMarker::new() {
            start_native(id, &task.lease, main, want_continued)?;
        } else {
            let (send, receive) = mpsc::sync_channel(1);
            let lease = Arc::downgrade(&task.lease);
            DispatchQueue::main().exec_async(move || {
                let result = lease
                    .upgrade()
                    .ok_or("Background transfer was retired")
                    .and_then(|lease| {
                        let main = MainThreadMarker::new().expect("main dispatch queue");
                        start_native(id, &lease, main, want_continued)
                    });
                let _ = send.send(result);
            });
            receive
                .recv_timeout(START_TIMEOUT)
                .map_err(|_| "Background transfer runtime did not start in time")??;
        }
        Ok(task)
    }

    pub(super) fn update_progress(&self, completed: u64, total: Option<u64>) {
        if self.lease.queue_progress(completed, total) {
            let id = self.id;
            let lease = Arc::downgrade(&self.lease);
            let when = DispatchTime::try_from(PROGRESS_INTERVAL).expect("fixed progress interval");
            DispatchQueue::main()
                .after(when, move || {
                    if let Some(progress) = lease.upgrade().and_then(|lease| lease.take_progress())
                    {
                        report_progress(id, progress);
                    }
                })
                .expect("finite progress interval");
        }
    }

    pub(super) fn finish(&self, success: bool) {
        if self.lease.end(success).is_some() {
            release_native(self.id, success, self.lease.progress());
        }
    }
}

impl Drop for BackgroundTransferTask {
    fn drop(&mut self) {
        self.finish(false);
    }
}

pub(super) fn capability() -> BackgroundTransferCapability {
    if cfg!(target_abi = "sim") || request_class().is_none() {
        BackgroundTransferCapability::Finite
    } else {
        BackgroundTransferCapability::Continued
    }
}

fn start_native(
    id: u64,
    lease: &Arc<Lease>,
    main: MainThreadMarker,
    want_continued: bool,
) -> Result<(), &'static str> {
    let application = UIApplication::sharedApplication(main);
    // SAFETY: UIApplication and notification registration are confined to main.
    unsafe {
        if !lease.is_live() || application.applicationState() != UIApplicationState::Active {
            return Err("Start the transfer while the app is active");
        }
        if !application.isProtectedDataAvailable() {
            return Err("Unlock the device before starting the transfer");
        }
        let weak = Arc::downgrade(lease);
        let expiration = RcBlock::new(move || {
            let should_stop =
                TASKS.with_borrow(|tasks| tasks.get(&id).is_none_or(|task| task.finite.is_some()));
            if should_stop {
                system_stop(
                    id,
                    &weak,
                    BackgroundTransferStop::FiniteTimeExpired,
                    "finite-expired",
                );
            }
        });
        let name = NSString::from_str("File transfer");
        let finite = application
            .beginBackgroundTaskWithName_expirationHandler(Some(&name), Some(&expiration));
        if finite == UIBackgroundTaskInvalid {
            return Err("iOS could not grant background transfer runtime");
        }
        if !lease.is_live() {
            application.endBackgroundTask(finite);
            return Err("Background transfer was retired");
        }

        let weak = Arc::downgrade(lease);
        let locked = RcBlock::new(move |_: NonNull<NSNotification>| {
            system_stop(
                id,
                &weak,
                BackgroundTransferStop::DeviceLocked,
                "protected-data-locked",
            );
        });
        let lock_observer = NSNotificationCenter::defaultCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(UIApplicationProtectedDataWillBecomeUnavailable),
                None,
                None,
                &locked,
            );
        TASKS.with_borrow_mut(|tasks| {
            tasks.insert(
                id,
                NativeTask {
                    finite: Some(finite),
                    continued: None,
                    request: None,
                    lock_observer,
                },
            )
        });
    }
    if want_continued && capability() == BackgroundTransferCapability::Continued {
        request_continued(id, lease);
    }
    Ok(())
}

fn request_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"BGContinuedProcessingTaskRequest")
}

fn scheduler() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"BGTaskScheduler")?;
    // SAFETY: The runtime class was found and the selector is public since iOS 13.
    unsafe { msg_send![class, sharedScheduler] }
}

fn request_continued(id: u64, lease: &Arc<Lease>) {
    let Some(bundle_id) = NSBundle::mainBundle().bundleIdentifier() else {
        return;
    };
    let Some(scheduler) = scheduler() else { return };
    let identifier = format!("{bundle_id}.file-transfer.{}", NSUUID::UUID().UUIDString());
    let identifier_string = NSString::from_str(&identifier);
    let weak = Arc::downgrade(lease);
    let completion = lease.completion();
    let launch = RcBlock::new(move |task: NonNull<AnyObject>| {
        // SAFETY: BackgroundTasks supplies a live task on the registered main queue.
        let task = unsafe { Retained::retain(task.as_ptr()) }.expect("non-null background task");
        continued_started(id, &weak, &completion, task);
    });
    // SAFETY: The documented scheduler selector takes the permitted identifier,
    // an OS dispatch queue, and a copied block. Each identifier is unique.
    let registered: Bool = unsafe {
        msg_send![&*scheduler, registerForTaskWithIdentifier: &*identifier_string,
            usingQueue: DispatchQueue::main(), launchHandler: &*launch]
    };
    if !registered.as_bool() {
        eprintln!("festerm-ios-transfer event=registration-refused attempt={id}");
        return;
    }
    TASKS.with_borrow_mut(|tasks| {
        if let Some(task) = tasks.get_mut(&id) {
            task.request = Some(identifier.clone());
        }
    });
    let weak = Arc::downgrade(lease);
    let deadline = Instant::now() + FOREGROUND_REQUEST_BUDGET;
    let (ready, issued) = mpsc::sync_channel(1);
    // Keep the foreground action open briefly for the off-main invocation.
    // Neither the OS completion callback nor the grant gates this action.
    DispatchQueue::global_queue(GlobalQueueIdentifier::Priority(
        DispatchQueueGlobalPriority::Default,
    ))
    .exec_async(move || {
        autoreleasepool(|_| {
            construction::issue_and_acknowledge(
                deadline,
                ready,
                || weak.upgrade().is_some_and(|lease| lease.is_live()),
                || construct_continued(&identifier),
                |request, current| submit_continued(id, &identifier, &weak, request, current),
            );
        });
    });
    if issued
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .is_err()
    {
        eprintln!("festerm-ios-transfer event=foreground-request-unacknowledged attempt={id}");
    }
}

fn construct_continued(identifier: &str) -> Option<Retained<AnyObject>> {
    let class = request_class()?;
    let task_id = NSString::from_str(identifier);
    let title = NSString::from_str("File transfer");
    let subtitle = NSString::from_str("Preparing transfer");
    // SAFETY: The iOS 26 request class is checked at runtime. The worker owns
    // the request throughout construction and submission.
    unsafe {
        let request: Allocated<AnyObject> = msg_send![class, alloc];
        let request: Option<Retained<AnyObject>> = msg_send![request,
            initWithIdentifier: &*task_id, title: &*title, subtitle: &*subtitle];
        let request = request?;
        // BGContinuedProcessingTaskRequestSubmissionStrategyFail = 0.
        let (): () = msg_send![&*request, setStrategy: 0isize];
        Some(request)
    }
}

fn submit_continued(
    id: u64,
    identifier: &str,
    lease: &Weak<Lease>,
    request: Retained<AnyObject>,
    current: &dyn Fn() -> bool,
) -> bool {
    let Some(scheduler) = scheduler() else {
        return false;
    };
    // SAFETY: The iOS 27 selector is checked before using it. Submission and
    // request ownership remain on the construction worker, off the main queue.
    unsafe {
        let asynchronous: Bool = msg_send![&*scheduler, respondsToSelector:
            sel!(submitTaskRequest:completionHandler:)];
        if asynchronous.as_bool() {
            let weak = lease.clone();
            let identifier = identifier.to_owned();
            let completed = RcBlock::new(move |error: *mut NSError| {
                if let Some(error) = error.as_ref() {
                    // The numeric status identifies scheduler refusals without
                    // disclosing request identifiers, paths, or error detail.
                    eprintln!(
                        "festerm-ios-transfer event=submission-refused attempt={id} code={}",
                        error.code()
                    );
                } else if !weak.upgrade().is_some_and(|lease| lease.is_live()) {
                    cancel_request(&identifier);
                }
            });
            if !current() {
                return false;
            }
            let (): () = msg_send![&*scheduler, submitTaskRequest: &*request, completionHandler: &*completed];
        } else {
            let mut error: *mut NSError = std::ptr::null_mut();
            let error_out: *mut *mut NSError = &mut error;
            if !current() {
                return false;
            }
            let submitted: Bool = msg_send![&*scheduler, submitTaskRequest: &*request,
                error: error_out];
            if !submitted.as_bool() {
                let code = error.as_ref().map_or(0, NSError::code);
                eprintln!("festerm-ios-transfer event=submission-refused attempt={id} code={code}");
            } else if !lease.upgrade().is_some_and(|lease| lease.is_live()) {
                cancel_request(identifier);
            }
        }
    }
    true
}

fn cancel_request(identifier: &str) {
    if let Some(scheduler) = scheduler() {
        let identifier = NSString::from_str(identifier);
        // SAFETY: This is a scheduler request identifier created by this bridge.
        unsafe {
            let (): () = msg_send![&*scheduler, cancelTaskRequestWithIdentifier: &*identifier];
        }
    }
}

fn continued_started(
    id: u64,
    weak: &Weak<Lease>,
    completion: &Completion,
    task: Retained<AnyObject>,
) {
    let main = MainThreadMarker::new().expect("registered main launch queue");
    let Some(lease) = weak.upgrade().filter(|lease| lease.is_live()) else {
        complete_continued(&task, completion.outcome().unwrap_or(false));
        return;
    };
    let weak = Arc::downgrade(&lease);
    let expiration = RcBlock::new(move || {
        system_stop(
            id,
            &weak,
            BackgroundTransferStop::ContinuedProcessingExpired,
            "continued-expired",
        )
    });
    // SAFETY: The scheduler supplies a BGContinuedProcessingTask for this request.
    unsafe {
        let (): () = msg_send![&*task, setExpirationHandler: &*expiration];
    }
    let installed = TASKS.with_borrow_mut(|tasks| {
        let current = tasks
            .get_mut(&id)
            .filter(|current| current.continued.is_none())?;
        current.continued = Some(task.clone());
        Some(current.finite.take())
    });
    match installed {
        Some(finite) => {
            if let Some(finite) = finite {
                UIApplication::sharedApplication(main).endBackgroundTask(finite);
            }
            eprintln!("festerm-ios-transfer event=continued-granted attempt={id}");
            report_progress(id, lease.progress());
        }
        None => complete_continued(&task, completion.outcome().unwrap_or(false)),
    }
}

fn report_progress(id: u64, progress: Progress) {
    let task = TASKS.with_borrow(|tasks| tasks.get(&id).and_then(|task| task.continued.clone()));
    if let Some(task) = task {
        set_progress(&task, progress);
    }
}

fn set_progress(task: &AnyObject, (completed, total): Progress) {
    let units = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
    let count = total.filter(|total| *total > 0 && *total >= completed);
    // SAFETY: A continued task conforms to NSProgressReporting. UIKit's
    // processing indicator treats negative total count as indeterminate.
    unsafe {
        let progress: Retained<NSProgress> = msg_send![task, progress];
        let total_units = count.map_or(-1, units);
        if progress.totalUnitCount() != total_units {
            progress.setTotalUnitCount(total_units);
        }
        let completed_units = units(completed);
        let previously_completed = progress.completedUnitCount();
        if previously_completed != completed_units {
            if previously_completed == 0 && completed_units > 0 {
                let title = NSString::from_str("File transfer");
                let subtitle = NSString::from_str("Transferring files");
                let (): () = msg_send![task, updateTitle: &*title, subtitle: &*subtitle];
            }
            progress.setCompletedUnitCount(completed_units);
        }
    }
}

fn system_stop(id: u64, lease: &Weak<Lease>, reason: BackgroundTransferStop, event: &'static str) {
    let Some(lease) = lease.upgrade() else { return };
    if let Some(stop) = lease.end(false) {
        eprintln!("festerm-ios-transfer event={event} attempt={id}");
        stop(reason);
    }
    release_native(
        id,
        lease.completion().outcome().unwrap_or(false),
        lease.progress(),
    );
}

fn release_native(id: u64, success: bool, progress: Progress) {
    if let Some(main) = MainThreadMarker::new() {
        end_native(id, success, progress, main);
    } else {
        // BackgroundTasks documents the launch queue, but does not promise
        // which thread invokes the expiration handler.
        DispatchQueue::main().exec_async(move || {
            end_native(
                id,
                success,
                progress,
                MainThreadMarker::new().expect("main dispatch queue"),
            );
        });
    }
}

fn end_native(id: u64, success: bool, progress: Progress, main: MainThreadMarker) {
    let Some(task) = TASKS.with_borrow_mut(|tasks| tasks.remove(&id)) else {
        return;
    };
    // SAFETY: These are the observer and finite assertion owned by this lease.
    unsafe {
        NSNotificationCenter::defaultCenter().removeObserver(task.lock_observer.as_ref());
        if let Some(finite) = task.finite {
            UIApplication::sharedApplication(main).endBackgroundTask(finite);
        }
    }
    if let Some(continued) = task.continued {
        set_progress(&continued, progress);
        complete_continued(&continued, success);
    } else if let Some(identifier) = task.request {
        DispatchQueue::global_queue(GlobalQueueIdentifier::Priority(
            DispatchQueueGlobalPriority::Default,
        ))
        .exec_async(move || autoreleasepool(|_| cancel_request(&identifier)));
    }
}

fn complete_continued(task: &AnyObject, success: bool) {
    // SAFETY: Both selectors belong to the scheduler-owned BGContinuedProcessingTask.
    unsafe {
        let (): () = msg_send![task, setExpirationHandler: None::<&DynBlock<dyn Fn()>>];
        let (): () = msg_send![task, setTaskCompletedWithSuccess: Bool::new(success)];
    }
}
