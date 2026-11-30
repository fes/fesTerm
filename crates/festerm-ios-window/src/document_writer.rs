//! Admission only, not filesystem authority. Native saves exclude app-owned
//! local mutations, including transfer workers that outlive their Files view.

use crate::DocumentFileError;
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc, LazyLock,
};

const SAVING: usize = usize::MAX;
static WRITERS: LazyLock<Arc<Writers>> = LazyLock::new(|| Arc::new(Writers::default()));

#[derive(Default)]
struct Writers {
    admitted: AtomicUsize,
    epoch: AtomicU64,
}

/// Keeps admission until actual I/O completion, not until the UI closes.
pub struct DocumentWritePermit {
    writers: Arc<Writers>,
    exclusive: bool,
    changed: bool,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl Writers {
    fn acquire_cleanup(
        self: &Arc<Self>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<DocumentWritePermit, DocumentFileError> {
        self.admitted
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| DocumentFileError::Busy)?;
        Ok(DocumentWritePermit {
            writers: self.clone(),
            exclusive: false,
            changed: false,
            repaint,
        })
    }
    fn acquire(
        self: &Arc<Self>,
        exclusive: bool,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<DocumentWritePermit, DocumentFileError> {
        loop {
            let count = self.admitted.load(Ordering::Acquire);
            let next = if exclusive {
                (count == 0).then_some(SAVING)
            } else {
                count.checked_add(1).filter(|next| *next < SAVING)
            }
            .ok_or(DocumentFileError::Busy)?;
            if self
                .admitted
                .compare_exchange(count, next, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                break;
            }
        }
        Ok(DocumentWritePermit {
            writers: self.clone(),
            exclusive,
            changed: true,
            repaint,
        })
    }
}

/// Admits an app-owned local mutation; does not grant access to any path.
pub fn try_local_file_mutation(
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> Result<DocumentWritePermit, DocumentFileError> {
    WRITERS.acquire(false, repaint)
}

/// Starts local housekeeping only after previously admitted I/O has drained.
/// New independent mutations may join; native Save remains excluded.
pub fn try_local_file_cleanup(
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> Result<DocumentWritePermit, DocumentFileError> {
    WRITERS.acquire_cleanup(repaint)
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(crate) fn try_document_save(
    repaint: Arc<dyn Fn() + Send + Sync>,
) -> Result<DocumentWritePermit, DocumentFileError> {
    WRITERS.acquire(true, repaint)
}

/// Changes after admitted I/O settles. Existing authorized sources can refresh
/// after transfer/rename/delete, including when their Files view was closed.
pub fn local_file_mutation_epoch() -> u64 {
    WRITERS.epoch.load(Ordering::Acquire)
}

/// Advisory only: cleanup must still atomically acquire its own permit.
pub fn local_file_io_active() -> bool {
    WRITERS.admitted.load(Ordering::Acquire) != 0
}

impl Drop for DocumentWritePermit {
    fn drop(&mut self) {
        if self.changed {
            self.writers.epoch.fetch_add(1, Ordering::AcqRel);
        }
        if self.exclusive {
            self.writers.admitted.store(0, Ordering::Release);
        } else {
            self.writers.admitted.fetch_sub(1, Ordering::AcqRel);
        }
        (self.repaint)();
    }
}

impl DocumentWritePermit {
    /// Housekeeping marks only an actual namespace mutation, so a failed
    /// cleanup proof cannot retrigger itself indefinitely.
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_waits_for_old_io_and_only_real_mutation_advances_epoch() {
        let writers = Arc::new(Writers::default());
        let old = writers.acquire(false, Arc::new(|| {})).unwrap();
        assert!(writers.acquire_cleanup(Arc::new(|| {})).is_err());
        drop(old);
        let first_epoch = writers.epoch.load(Ordering::Acquire);
        let cleanup = writers.acquire_cleanup(Arc::new(|| {})).unwrap();
        assert!(writers.acquire(true, Arc::new(|| {})).is_err());
        drop(cleanup);
        assert_eq!(writers.epoch.load(Ordering::Acquire), first_epoch);
        let mut cleanup = writers.acquire_cleanup(Arc::new(|| {})).unwrap();
        cleanup.mark_changed();
        let new = writers.acquire(false, Arc::new(|| {})).unwrap();
        drop(new);
        drop(cleanup);
        assert_eq!(writers.epoch.load(Ordering::Acquire), first_epoch + 2);
    }

    #[test]
    fn native_save_excludes_mutations_until_completion() {
        let writers = Arc::new(Writers::default());
        let save = writers.acquire(true, Arc::new(|| {})).unwrap();
        assert!(matches!(
            writers.acquire(false, Arc::new(|| {})),
            Err(DocumentFileError::Busy)
        ));
        assert!(writers.acquire(true, Arc::new(|| {})).is_err());
        drop(save);
        assert_eq!(writers.epoch.load(Ordering::Acquire), 1);
        assert!(writers.acquire(false, Arc::new(|| {})).is_ok());
    }

    #[test]
    fn all_detached_transfer_leases_must_finish_before_save() {
        let writers = Arc::new(Writers::default());
        let first = writers.acquire(false, Arc::new(|| {})).unwrap();
        let second = writers.acquire(false, Arc::new(|| {})).unwrap();
        drop(first);
        assert!(writers.acquire(true, Arc::new(|| {})).is_err());
        std::thread::spawn(move || drop(second)).join().unwrap();
        assert!(writers.acquire(true, Arc::new(|| {})).is_ok());
    }
}
