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

    /// The system's monotonic clock goes on during sleep there, and that of the
    /// standard library does not.
    #[cfg(target_os = "macos")]
    fn slept(&self) -> Duration {
        use std::sync::{Mutex, PoisonError};
        use std::time::Instant;

        use rustix::time::{ClockId, clock_gettime};
        static LEAPS: Mutex<Option<(Instant, Leaps)>> = Mutex::new(None);
        let mut leaps = LEAPS.lock().unwrap_or_else(PoisonError::into_inner);
        let time = clock_gettime(ClockId::Monotonic);
        let always = Duration::new(
            u64::try_from(time.tv_sec).unwrap_or(0),
            u32::try_from(time.tv_nsec).unwrap_or(0),
        );
        let (start, leaps) = leaps.get_or_insert_with(|| (Instant::now(), Leaps::from(always)));
        leaps.look(start.elapsed(), always)
    }

    /// Not known how to tell: never.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn slept(&self) -> Duration {
        Duration::ZERO
    }
}

/// Sums up how far a clock that goes on during sleep leaps ahead of one that does not.
/// The two do not run equally fast, by some millionths: what they drift apart from one
/// look to the next is no sleep.
#[cfg(any(target_os = "macos", test))]
struct Leaps {
    awake: Duration,
    always: Duration,
    slept: Duration,
}

#[cfg(any(target_os = "macos", test))]
impl Leaps {
    /// A shorter one is not told from drift.
    const SHORTEST: Duration = Duration::from_millis(200);

    /// From now on: `awake` counts from here.
    fn from(always: Duration) -> Self {
        Self {
            awake: Duration::ZERO,
            always,
            slept: Duration::ZERO,
        }
    }

    /// What the clocks say now; all sleep so far.
    fn look(&mut self, awake: Duration, always: Duration) -> Duration {
        let leap = always
            .saturating_sub(self.always)
            .saturating_sub(awake.saturating_sub(self.awake));
        if leap >= Self::SHORTEST {
            self.slept += leap;
        }
        (self.awake, self.always) = (awake, always);
        self.slept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leap_is_sleep_and_drift_is_not() {
        let s = Duration::from_secs_f64;
        let mut leaps = Leaps::from(s(1000.0));
        // An hour in which one clock runs faster by 500 millionths, and then slower.
        for second in 1..=3600 {
            let awake = f64::from(second);
            assert_eq!(leaps.look(s(awake), s(1000.0 + awake * 1.0005)), s(0.0));
        }
        assert_eq!(leaps.look(s(3601.0), s(4602.5)), s(0.0));
        assert_eq!(leaps.look(s(3602.0), s(4663.5)), s(60.0));
        assert_eq!(leaps.look(s(3603.0), s(4664.5)), s(60.0));
    }

    #[test]
    fn awake_the_sleep_does_not_grow() {
        let before = SystemSleep.slept();
        std::thread::sleep(Duration::from_millis(50));
        let grown = SystemSleep.slept().saturating_sub(before);
        assert!(grown < Duration::from_millis(5), "{grown:?}");
    }
}
