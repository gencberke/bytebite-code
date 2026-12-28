//! In-memory sleep assertions for unit tests and the `acceptance` feature. Selecting this
//! backend keeps tests and acceptance runs from touching real machine power settings.

use super::SleepAssertions;
use std::sync::atomic::{AtomicU32, Ordering};

/// A successful, side-effect-free test double for the platform assertion.
#[derive(Default)]
pub(super) struct Assertions;

impl SleepAssertions for Assertions {
    type Held = u32;

    fn acquire(&mut self, _name: &str) -> Result<u32, String> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Ok(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    fn release(&mut self, _held: u32) {}
}
