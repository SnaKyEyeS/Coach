//! Whether a host is needed, and whether a ride has been left.

use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

/// The clock that goes on while the computer sleeps. On macOS that is the monotonic one.
#[cfg(not(target_os = "macos"))]
const CLOCK: ClockId = ClockId::Boottime;
#[cfg(target_os = "macos")]
const CLOCK: ClockId = ClockId::Monotonic;

/// The time since the computer was started, the time it slept included: a ride that was
/// left in the morning has been left for the whole day, though the lid was closed.
pub(crate) fn now() -> Duration {
    Duration::try_from(clock_gettime(CLOCK)).unwrap_or_default()
}

/// How long something has been so without a break.
#[derive(Debug, Default)]
struct Since(Option<Duration>);

impl Since {
    /// Notes how it is now, and says how long it has been so.
    fn note(&mut self, is_so: bool, now: Duration) -> Duration {
        if !is_so {
            self.0 = None;
            return Duration::ZERO;
        }
        now.saturating_sub(*self.0.get_or_insert(now))
    }
}

/// What there is to see at one moment.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sight {
    /// Somebody is connected.
    pub(crate) has_client: bool,
    /// A ride occupies the devices.
    pub(crate) has_ride: bool,
    /// It waits for the rider: before the first pedal stroke, in a pause, or finished.
    pub(crate) is_standing: bool,
    /// A service is at work.
    pub(crate) has_work: bool,
}

/// What to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Stay,
    /// The rider has left it standing: end the ride and keep it.
    EndRide,
    Go,
}

/// How long to wait before what.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) grace: Duration,
    pub(crate) ride: Duration,
    pub(crate) work: Duration,
}

#[derive(Debug, Default)]
pub(crate) struct Watch {
    left: Since,
    working_alone: Since,
    idle: Since,
}

impl Watch {
    pub(crate) fn look(&mut self, sight: Sight, limits: &Limits, now: Duration) -> Verdict {
        let Sight {
            has_client,
            has_ride,
            is_standing,
            has_work,
        } = sight;
        let left = self.left.note(has_ride && is_standing, now);
        // From when it is alone, not from when it began to work.
        let alone = self.working_alone.note(!has_client && !has_ride, now);
        let is_needed = has_client || has_ride || (has_work && alone < limits.work);
        let idle = self.idle.note(!is_needed, now);
        if has_ride && is_standing && left >= limits.ride {
            Verdict::EndRide
        } else if !is_needed && idle >= limits.grace {
            Verdict::Go
        } else {
            Verdict::Stay
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        grace: Duration::from_secs(30),
        ride: Duration::from_secs(3 * 3600),
        work: Duration::from_secs(300),
    };

    /// Shows the same for so many seconds, and returns when something else than staying
    /// comes of it.
    fn until(watch: &mut Watch, now: &mut Duration, sight: Sight, seconds: u64) -> (u64, Verdict) {
        for second in 0..seconds {
            let verdict = watch.look(sight, &LIMITS, *now);
            if verdict != Verdict::Stay {
                return (second, verdict);
            }
            *now += Duration::from_secs(1);
        }
        (seconds, Verdict::Stay)
    }

    const NOBODY: Sight = Sight {
        has_client: false,
        has_ride: false,
        is_standing: false,
        has_work: false,
    };

    #[test]
    fn a_ride_that_is_left_standing_is_ended_with_or_without_a_window() {
        let (mut watch, mut now) = (Watch::default(), super::now());
        let ridden = Sight {
            has_ride: true,
            ..NOBODY
        };
        let standing = Sight {
            is_standing: true,
            ..ridden
        };
        let watched = Sight {
            has_client: true,
            ..standing
        };
        const LEFT: u64 = 3 * 3600;
        // Ridden: as long as it takes.
        assert_eq!(until(&mut watch, &mut now, ridden, 50_000).1, Verdict::Stay);
        // The window may be opened and closed meanwhile.
        assert_eq!(until(&mut watch, &mut now, watched, 5000).1, Verdict::Stay);
        let end = until(&mut watch, &mut now, standing, 50_000);
        assert_eq!(end, (LEFT - 5000, Verdict::EndRide));
        // He pedals on: the time begins again.
        assert_eq!(until(&mut watch, &mut now, ridden, 1).1, Verdict::Stay);
        assert_eq!(
            until(&mut watch, &mut now, watched, LEFT - 1).1,
            Verdict::Stay
        );
        assert_eq!(until(&mut watch, &mut now, ridden, 1).1, Verdict::Stay);
        let end = until(&mut watch, &mut now, watched, 50_000);
        assert_eq!(end, (LEFT, Verdict::EndRide));

        // The lid was closed for the night: it is the first thing that is done.
        let mut watch = Watch::default();
        assert_eq!(watch.look(standing, &LIMITS, now), Verdict::Stay);
        now += Duration::from_secs(8 * 3600);
        assert_eq!(watch.look(standing, &LIMITS, now), Verdict::EndRide);
    }

    #[test]
    fn work_keeps_a_host_for_a_while_and_not_for_ever() {
        let (mut watch, mut now) = (Watch::default(), super::now());
        let working = Sight {
            has_work: true,
            ..NOBODY
        };
        let watched = Sight {
            has_client: true,
            ..working
        };
        assert_eq!(until(&mut watch, &mut now, watched, 9000).1, Verdict::Stay);
        // Nobody listens any more.
        let end = until(&mut watch, &mut now, working, 9000);
        assert_eq!(end, (300 + 30, Verdict::Go));
        // Work that comes and goes does not add up to more.
        let mut watch = Watch::default();
        let mut gone = None;
        for second in 0..9000_u64 {
            let sight = Sight {
                has_work: second % 20 != 0,
                ..NOBODY
            };
            if watch.look(sight, &LIMITS, now) == Verdict::Go {
                gone = Some(second);
                break;
            }
            now += Duration::from_secs(1);
        }
        assert_eq!(gone, Some(330));
        let end = until(&mut Watch::default(), &mut now, NOBODY, 9000);
        assert_eq!(end, (30, Verdict::Go));
    }
}
