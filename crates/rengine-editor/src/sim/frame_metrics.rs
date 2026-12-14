//! Opt-in timing on the fixed-step thread. No sample state belongs in a save,
//! snapshot, hash, or player observation, and normal play never reads a clock.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

thread_local! {
    static VISION: Cell<Option<Duration>> = const { Cell::new(None) };
}

struct Frame;
impl Drop for Frame {
    fn drop(&mut self) {
        VISION.set(None);
    }
}

pub(crate) fn measure(step: impl FnOnce()) -> Duration {
    let _frame = Frame;
    VISION.set(Some(Duration::ZERO));
    step();
    VISION.get().unwrap_or_default()
}

pub(crate) struct Perception(Instant);

#[inline]
pub(crate) fn perception() -> Option<Perception> {
    VISION.get().map(|_| Perception(Instant::now()))
}

impl Drop for Perception {
    fn drop(&mut self) {
        if let Some(previous) = VISION.get() {
            VISION.set(Some(previous + self.0.elapsed()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measurement_is_scoped_to_one_frame() {
        assert!(perception().is_none());
        assert_eq!(measure(|| {}), Duration::ZERO);
        measure(|| assert!(perception().is_some()));
        assert!(perception().is_none());
    }
}
