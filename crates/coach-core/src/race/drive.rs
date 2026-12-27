//! From where a rider wants to be to what he does with his pedals and his brakes.

use crate::physics::RidingParameters;
use crate::units::GradePercent;

/// Answer to a gap that is too large: so many m/s faster for every metre.
const CLOSING_PER_METRE: f64 = 0.35;
/// Fastest falling back to a gap that is too small, in m/s.
const FASTEST_BACK: f64 = 1.5;
/// Answer to a wrong speed: so many m/s every second for each m/s.
const CORRECTING: f64 = 0.9;
/// How much of what the one ahead gains or loses is done at once, without waiting for the
/// gap to tell. It keeps a long line from going in waves.
const FORESEEN: f64 = 0.8;
/// Hardest braking, in m/s every second.
const HARDEST_BRAKING: f64 = 5.0;
/// The gap that nobody wants to be nearer than, in metres.
const CLOSEST: f64 = 0.25;
/// Braking that one counts on when coming from behind, in m/s every second.
const EASY_BRAKING: f64 = 1.5;
/// [`CORRECTING`] where it is urgent.
const QUICK: f64 = 2.5;
/// Below this speed, in m/s, power is counted as at it: at a standstill no power is a
/// force.
const SLOWEST: f64 = 2.0;

/// Another rider, as one who has to do with him along the road sees him.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Wheel {
    /// From his rear wheel to the own front wheel, in metres; below 0 beside him.
    pub(super) gap_m: f64,
    pub(super) speed: f64,
    /// What he gains, in m/s every second.
    pub(super) gaining: f64,
}

impl Wheel {
    /// What to gain, in m/s every second, to come to this gap behind him and to stay there,
    /// closing in by `closing` m/s at most.
    pub(super) fn follow(&self, speed: f64, gap_m: f64, closing: f64) -> f64 {
        let wanted = ((self.gap_m - gap_m) * CLOSING_PER_METRE).clamp(-FASTEST_BACK, closing);
        FORESEEN * self.gaining.clamp(-HARDEST_BRAKING, 2.0)
            + CORRECTING * (self.speed + wanted - speed)
    }

    /// What to gain at most so as not to run into him: as fast as one likes from far away,
    /// and no faster than he is once there.
    pub(super) fn keep_off(&self, speed: f64) -> f64 {
        let room = self.gap_m - CLOSEST;
        let faster = if room > 0.0 {
            (2.0 * EASY_BRAKING * room).sqrt()
        } else {
            room.max(-1.0)
        };
        self.gaining.min(0.0) + QUICK * (self.speed + faster - speed)
    }

    /// What to gain at most to come right up to him, and to be no faster than he is once there: less
    /// and less with every metre, without a bump at the end.
    pub(super) fn come_up(&self, speed: f64) -> f64 {
        let gently = self.follow(speed, CLOSEST, f64::INFINITY);
        gently.min(self.keep_off(speed))
    }
}

/// What to gain to come to a speed.
pub(super) fn reach(speed: f64, wanted: f64) -> f64 {
    CORRECTING * (wanted - speed)
}

/// A rider on the road, for what his pedals and brakes have to do.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rolling<'a> {
    pub(super) parameters: &'a RidingParameters,
    pub(super) speed: f64,
    pub(super) gradient: GradePercent,
    pub(super) shelter: f64,
}

/// What pedals and brakes do.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Drive {
    pub(super) power_w: f64,
    pub(super) braking_n: f64,
}

impl Rolling<'_> {
    /// The work of the legs that brings him from his speed to this one, in joules, besides what
    /// the road and the air take; below 0 if it is slower.
    pub(super) fn work_to(&self, speed: f64) -> f64 {
        let own = self.parameters;
        let motion = 0.5 * (own.mass + own.wheel_mass) * (speed * speed - self.speed * self.speed);
        motion / own.efficiency
    }

    /// The force of the brakes, in newtons, with which one who gives `power_w` gains no more than
    /// this.
    pub(super) fn brakes_against(&self, power_w: f64, gaining: f64) -> f64 {
        let gaining = gaining.max(-HARDEST_BRAKING);
        let takes = (self.parameters).power_at(self.speed, self.gradient, self.shelter, gaining);
        ((power_w - takes) * self.parameters.efficiency / self.speed.max(1.0)).max(0.0)
    }

    /// What it takes to gain so much. Never both pedals and brakes.
    pub(super) fn gain(&self, gaining: f64) -> Drive {
        let gaining = gaining.max(-HARDEST_BRAKING);
        let (road, shelter) = (self.gradient, self.shelter);
        let braking_n = self
            .parameters
            .braking_at(self.speed, road, shelter, gaining);
        let power_w = if braking_n > 0.0 {
            0.0
        } else {
            let speed = self.speed.max(SLOWEST);
            self.parameters
                .power_at(speed, road, shelter, gaining)
                .max(0.0)
        };
        Drive { power_w, braking_n }
    }
}

impl Drive {
    /// Pedals only.
    pub(super) fn power(power_w: f64) -> Self {
        Self {
            power_w,
            braking_n: 0.0,
        }
    }

    /// The same with no more power than this.
    pub(super) fn at_most(self, power_w: f64) -> Self {
        Self {
            power_w: self.power_w.min(power_w),
            ..self
        }
    }

    /// Brakes only, or nothing.
    pub(super) fn without_pedals(self) -> Self {
        Self {
            power_w: 0.0,
            ..self
        }
    }

    /// Pedals only, or nothing.
    pub(super) fn without_brakes(self) -> Self {
        Self::power(self.power_w)
    }

    /// The slower of two.
    pub(super) fn or_slower(self, other: Self) -> Self {
        Self {
            power_w: self.power_w.min(other.power_w),
            braking_n: self.braking_n.max(other.braking_n),
        }
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;
    use crate::physics::VirtualBike;
    use crate::units::{Metres, MetresPerSecond, Watts};

    #[test]
    fn a_follower_closes_in_and_stays_there() {
        let parameters = RidingParameters::default();
        for (start_gap, start_speed) in [(8.0, 10.0), (0.1, 11.5), (3.0, 9.0)] {
            let mut bike = VirtualBike::moving(
                parameters,
                MetresPerSecond(start_speed),
                Metres(0.0),
                Metres(0.0),
            );
            let mut ahead = start_gap;
            let mut least = f64::MAX;
            for _ in 0..600 {
                ahead += 1.0;
                let state = bike.state();
                let wheel = Wheel {
                    gap_m: ahead - 1.0 - state.distance_m,
                    speed: 10.0,
                    gaining: 0.0,
                };
                least = least.min(wheel.gap_m);
                let rolling = Rolling {
                    parameters: &parameters,
                    speed: state.speed_mps,
                    gradient: GradePercent(0.0),
                    shelter: 0.0,
                };
                // As a bot does it.
                let speed = state.speed_mps;
                let drive = rolling.gain(wheel.follow(speed, 0.7, 2.0));
                let drive = drive.or_slower(rolling.gain(wheel.keep_off(speed)));
                bike.advance_sheltered(
                    Watts(drive.power_w as i16),
                    GradePercent(0.0),
                    0.0,
                    drive.braking_n,
                    Duration::from_millis(100),
                );
            }
            let gap = ahead - bike.distance().0;
            assert!((gap - 0.7).abs() < 0.1, "{gap}");
            assert!(least > -0.45, "{least}");
        }
    }

    #[test]
    fn from_a_standstill_there_is_power_and_no_brake() {
        let parameters = RidingParameters::default();
        let rolling = Rolling {
            parameters: &parameters,
            speed: 0.0,
            gradient: GradePercent(0.0),
            shelter: 0.0,
        };
        let drive = rolling.gain(1.0);
        // (3.138 + 0.784 + 81.4) N · 2 m/s / 0.976
        assert!((drive.power_w - 174.8).abs() < 0.1, "{drive:?}");
        assert_eq!(drive.braking_n, 0.0);
        // 81.4 kg from 0 to 5 m/s, and from 6 to 5.
        assert!((rolling.work_to(5.0) - 1042.5).abs() < 0.1);
        let faster = Rolling {
            speed: 6.0,
            ..rolling
        };
        assert!((faster.work_to(5.0) + 458.7).abs() < 0.1);
    }
}
