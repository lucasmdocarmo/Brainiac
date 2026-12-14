//! Cooperative transport cancellation. Implementations must poll and drain before return.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub struct Control<'a> {
    pub cancel: &'a AtomicBool,
    pub deadline: Instant,
}
impl Control<'_> {
    pub fn check(&self) -> Result<(), &'static str> {
        if self.cancel.load(Ordering::Acquire) {
            Err("reasoning_cancelled")
        } else if Instant::now() >= self.deadline {
            Err("reasoning_deadline")
        } else {
            Ok(())
        }
    }
    /// A bounded, interruptible delay for cooperative transports and fixtures.
    pub fn wait(&self, duration: Duration) -> Result<(), &'static str> {
        let end = Instant::now()
            .checked_add(duration)
            .ok_or("invalid_deadline")?;
        loop {
            self.check()?;
            let now = Instant::now();
            if now >= end {
                return Ok(());
            }
            std::thread::sleep(
                (end - now)
                    .min(Duration::from_millis(5))
                    .min(self.deadline.saturating_duration_since(now)),
            );
        }
    }
}
