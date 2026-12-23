//! Noticing that the computer slept.
//!
//! The clock that everything runs on stands still meanwhile, so after a sleep
//! the ride would believe that no time has passed, and every later time stamp
//! would be too early.

use std::time::Duration;

/// Tells how long the computer has slept.
pub trait SleepMeter: Send + Sync {
    /// All sleep so far, counted from any fixed moment.
    fn slept(&self) -> Duration;
}

/// Asks the operating system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemSleep;

impl SleepMeter for SystemSleep {
    #[cfg(target_os = "linux")]
    fn slept(&self) -> Duration {
        use rustix::time::{ClockId, Timespec, clock_gettime};
        // One of the two goes on during sleep. Neither is moved by setting the
        // time of day.
        let duration = |time: Timespec| {
            Duration::new(
                u64::try_from(time.tv_sec).unwrap_or(0),
                u32::try_from(time.tv_nsec).unwrap_or(0),
            )
        };
        let awake = duration(clock_gettime(ClockId::Monotonic));
        duration(clock_gettime(ClockId::Boottime)).saturating_sub(awake)
    }

    /// Not known how to tell: never.
    #[cfg(not(target_os = "linux"))]
    fn slept(&self) -> Duration {
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awake_the_sleep_does_not_grow() {
        let before = SystemSleep.slept();
        std::thread::sleep(Duration::from_millis(50));
        let grown = SystemSleep.slept().saturating_sub(before);
        assert!(grown < Duration::from_millis(5), "{grown:?}");
    }
}
