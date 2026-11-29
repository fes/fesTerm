use std::sync::atomic::{AtomicBool, Ordering};

/// A process slot for one live Android Activity event loop.
pub(super) struct Registration<'a>(&'a AtomicBool);

impl<'a> Registration<'a> {
    pub(super) fn claim(active: &'a AtomicBool) -> Option<Self> {
        active
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Self(active))
    }
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replacement_claims_the_slot_only_after_the_old_loop_drops() {
        let active = AtomicBool::new(false);
        let first = Registration::claim(&active).unwrap();
        std::thread::scope(|scope| {
            scope
                .spawn(|| assert!(Registration::claim(&active).is_none()))
                .join()
                .unwrap();
        });
        drop(first);
        let replacement = Registration::claim(&active).unwrap();
        assert!(Registration::claim(&active).is_none());
        drop(replacement);
        assert!(!active.load(Ordering::Relaxed));
    }
}
