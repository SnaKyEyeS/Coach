//! The session clock: where the [`Instant`]s given to the core come from.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_core::units::Instant;

/// Monotonic milliseconds since the clock was created. Follows tokio's clock,
/// so tests with paused time are deterministic. Clones are the same clock.
#[derive(Debug, Clone)]
pub struct SessionClock {
    origin: tokio::time::Instant,
    /// Time that passed unnoticed, in milliseconds.
    skipped: Arc<AtomicU64>,
}

impl SessionClock {
    /// A clock starting now.
    #[must_use]
    pub fn start() -> Self {
        Self {
            origin: tokio::time::Instant::now(),
            skipped: Arc::default(),
        }
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> Instant {
        let elapsed = u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        Instant(elapsed.saturating_add(self.skipped.load(Ordering::Relaxed)))
    }

    /// Puts the clock forward, for everybody who uses it. The computer's
    /// monotonic clock stands still while it sleeps; this makes up for it.
    pub fn put_forward(&self, by: Duration) {
        let by = u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
        self.skipped.fetch_add(by, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn every_clone_is_put_forward() {
        let clock = SessionClock::start();
        let clone = clock.clone();
        tokio::time::advance(Duration::from_secs(2)).await;
        clock.put_forward(Duration::from_secs(60));
        assert_eq!(clone.now(), Instant(62_000));
    }
}
