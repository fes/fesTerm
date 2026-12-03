//! UIKit resources stay on main; the independent deadline needs no UI frames.

use super::{
    ownership::Owner, remaining_grace, ShellBackgroundFailure, ShellBackgroundStop, StopCallback,
};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueGlobalPriority, DispatchTime, GlobalQueueIdentifier};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSObjectProtocol, NSString,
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
        Arc, Weak,
    },
    time::Instant,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct NativeTask {
    assertion: UIBackgroundTaskIdentifier,
    lock_observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

thread_local! {
    static TASKS: RefCell<HashMap<u64, NativeTask>> = RefCell::default();
}

pub(super) struct ShellBackgroundTask {
    id: u64,
    owner: Arc<Owner>,
}

impl ShellBackgroundTask {
    pub(super) fn start_until(
        deadline: Instant,
        stop: StopCallback,
    ) -> Result<Self, ShellBackgroundFailure> {
        let main = MainThreadMarker::new().ok_or(ShellBackgroundFailure::MainThread)?;
        let application = UIApplication::sharedApplication(main);
        // SAFETY: All UIKit state is accessed on the main thread.
        unsafe {
            let state = application.applicationState();
            if state != UIApplicationState::Active && state != UIApplicationState::Inactive {
                return Err(ShellBackgroundFailure::AppState);
            }
            if !application.isProtectedDataAvailable() {
                return Err(ShellBackgroundFailure::ProtectedData);
            }
            let id = NEXT_ID
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(|_| ShellBackgroundFailure::IdentifiersExhausted)?;
            let owner = Arc::new(Owner::new(stop));
            let remaining = remaining_grace(deadline, Instant::now())?;
            let dispatch_deadline =
                DispatchTime::try_from(remaining).expect("bounded shell grace deadline");
            // Schedule before entering UIKit so even a slow grant cannot extend
            // the original episode's callback deadline.
            let weak = Arc::downgrade(&owner);
            DispatchQueue::global_queue(GlobalQueueIdentifier::Priority(
                DispatchQueueGlobalPriority::Default,
            ))
            .after(dispatch_deadline, move || {
                stop_owner(id, &weak, ShellBackgroundStop::LocalDeadline)
            })
            .map_err(|_| ShellBackgroundFailure::Schedule)?;
            let weak = Arc::downgrade(&owner);
            let expiration =
                RcBlock::new(move || stop_owner(id, &weak, ShellBackgroundStop::OsExpiration));
            let name = NSString::from_str("Shell background grace");
            let assertion = application
                .beginBackgroundTaskWithName_expirationHandler(Some(&name), Some(&expiration));
            if assertion == UIBackgroundTaskInvalid {
                return Err(ShellBackgroundFailure::OsRefused);
            }
            if !owner.is_live() {
                application.endBackgroundTask(assertion);
                return Err(ShellBackgroundFailure::ExpiredDuringAdmission);
            }
            let weak = Arc::downgrade(&owner);
            let locked = RcBlock::new(move |_: NonNull<NSNotification>| {
                stop_owner(id, &weak, ShellBackgroundStop::ProtectedDataLoss)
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
                        assertion,
                        lock_observer,
                    },
                )
            });
            let task = Self { id, owner };
            // A reentrant native callback may retire the owner between the
            // first liveness check and insertion. Never leave that assertion
            // behind waiting for an already-consumed callback.
            if !task.owner.is_live() {
                task.finish();
                return Err(ShellBackgroundFailure::ExpiredDuringAdmission);
            }
            Ok(task)
        }
    }

    pub(super) fn finish(&self) {
        drop(self.owner.take());
        release_native(self.id);
    }
}

impl Drop for ShellBackgroundTask {
    fn drop(&mut self) {
        self.finish();
    }
}

fn stop_owner(id: u64, owner: &Weak<Owner>, reason: ShellBackgroundStop) {
    let Some(owner) = owner.upgrade() else { return };
    if let Some(stop) = owner.take() {
        release_native(id);
        stop(reason);
    }
}

fn release_native(id: u64) {
    if let Some(main) = MainThreadMarker::new() {
        end_native(id, main);
    } else {
        DispatchQueue::main().exec_async(move || {
            end_native(id, MainThreadMarker::new().expect("main dispatch queue"));
        });
    }
}

fn end_native(id: u64, main: MainThreadMarker) {
    let Some(task) = TASKS.with_borrow_mut(|tasks| tasks.remove(&id)) else {
        return;
    };
    // SAFETY: Main owns exactly this task's assertion and notification observer.
    unsafe {
        NSNotificationCenter::defaultCenter().removeObserver(task.lock_observer.as_ref());
        UIApplication::sharedApplication(main).endBackgroundTask(task.assertion);
    }
}
