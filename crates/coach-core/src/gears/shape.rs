//! What a load is made of, slope or wind, while it grows.
//!
//! At one speed of the trainer's wheel the same force can be told as slope, as wind, or as much wind on a
//! descent. At another speed it is another force: a slope is the same at any, and wind goes with the
//! square. Which speed the wheel will have when the order is there is never quite known. It was told a
//! second ago, a light flywheel gains much in a second, and where only the cadence tells it, the real gear
//! may be another than is thought. So a load is worked out for every speed that the wheel may have by then
//! ([`Span`]): at none of them more comes than may come.
//!
//! In a hard gear down a hill this matters most. The road is much wind on a steep descent there, and its
//! force nothing up to some speed. Told step by step as what it is, one order after the other brings
//! nothing and seems to cost nothing, until the wheel is a little faster and all of them are there at once.
//! Here what cannot be told as wind yet is told as slope, so that he has a load to push against from the
//! first second, and the wind takes the place of the slope as fast as that is safe. In between the load is
//! that of the road at the speed of now, and changes less with the speed than it should: when he gains speed
//! he has less than on the road until the next second, and when he loses speed more. The latter is
//! bounded, too.

use crate::codec::ftms::SimulationParameters;

use super::road::{balance, told};

/// The speeds that the trainer's wheel may have, in m/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Span {
    /// That of the legs, for with a freewheel no wheel is slower; or the one told, if that is less:
    /// then the real gear is not the one that is assumed.
    pub(super) slowest: f64,
    /// As that may become before the next order, if he slows down.
    pub(super) slower: f64,
    /// As far as is known.
    pub(super) runs: f64,
    /// By the time that an order is there, with nothing known of the flywheel's weight.
    pub(super) arrives: f64,
    /// The same, or by the next order if the wheel has shown in this ride to be a light one: never slower.
    pub(super) shown: f64,
    /// The same again if earlier rides have shown it to be lighter still: never slower.
    pub(super) fastest: f64,
}

/// What may be told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bounds {
    /// Most force at the slowest and at the fastest speed, in newtons. At the slowest one below zero is
    /// a road that falls more than its wind holds back.
    pub(super) slowest: f64,
    pub(super) fastest: f64,
    /// Least wind resistance, and whether there may be more than that.
    pub(super) least_wind: f32,
    pub(super) has_more_wind: bool,
    /// Steepest slope, in percent.
    pub(super) steepest: f64,
}

impl Span {
    /// The road that is as near to `whole` as these bounds let it: first the force at the slowest speed,
    /// then as much of the wind as there is room for at the fastest.
    pub(super) fn shape(
        self,
        whole: &SimulationParameters,
        bounds: Bounds,
        mass: f64,
    ) -> SimulationParameters {
        let (slower, slowest) = (self.slower.powi(2), self.slowest.powi(2));
        let room = (self.fastest.powi(2) - slowest).max(1e-3);
        let falls = slowest - slower;
        // Where he may be slower before the next order, no more than the whole road takes there. With the
        // wind that there is room for, that is so much here.
        let there = balance(whole, self.slower, mass).max(0.0);
        let most = there + (bounds.fastest - there) * falls / (falls + room);
        let force = bounds.slowest.min(most);
        let wind = if bounds.has_more_wind {
            let wind = 2.0 * (bounds.fastest - force) / room;
            (wind as f32).min(whole.wind_resistance)
        } else {
            0.0
        };
        let shaped = SimulationParameters {
            wind_resistance: wind.max(bounds.least_wind),
            ..*whole
        };
        told(&shaped, self.slowest, force, bounds.steepest, mass)
    }
}

#[cfg(test)]
mod tests {
    use super::super::road::force;
    use super::*;
    use crate::units::GradePercent;

    const MASS: f64 = 80.0;

    fn road(grade: f32, wind: f32) -> SimulationParameters {
        SimulationParameters {
            grade: GradePercent(grade),
            rolling_resistance: 0.005,
            wind_resistance: wind,
            ..SimulationParameters::default()
        }
    }

    fn bounds(slowest: f64, fastest: f64) -> Bounds {
        Bounds {
            slowest,
            fastest,
            least_wind: 0.0,
            has_more_wind: true,
            steepest: 16.0,
        }
    }

    fn span(slowest: f64, faster: f64) -> Span {
        Span {
            slowest,
            slower: slowest / faster,
            runs: slowest,
            arrives: slowest * faster,
            shown: slowest * faster,
            fastest: slowest * faster,
        }
    }

    /// Down a hill in the hardest gear, with nothing held yet: the load is there from the first order,
    /// though the road itself, with as much wind as is safe, would still be nothing.
    #[test]
    fn what_cannot_be_wind_yet_is_slope() {
        let whole = road(-5.0, 0.85);
        let shaped = span(12.0, 1.05).shape(&whole, bounds(5.0, 5.0), MASS);
        assert!((force(&shaped, 12.0, MASS) - 5.0).abs() < 0.5, "{shaped:?}");
        assert!(force(&shaped, 12.6, MASS) < 5.5, "{shaped:?}");
        assert!(shaped.wind_resistance < 0.1 && shaped.grade.0 > 0.0);
        let as_it_is = SimulationParameters {
            wind_resistance: 0.4,
            ..whole
        };
        assert!(force(&as_it_is, 12.0, MASS) < 0.1);
    }

    /// With room at the fastest speed it is the road itself, to the step.
    #[test]
    fn with_room_it_is_the_road() {
        let whole = road(-5.0, 0.85);
        let wanted = balance(&whole, 12.0, MASS);
        let shaped = span(12.0, 1.05).shape(&whole, bounds(wanted, 100.0), MASS);
        assert_eq!(shaped.wind_resistance.to_bits(), 0.85_f32.to_bits());
        assert!((shaped.grade.0 + 5.0).abs() < 0.051, "{shaped:?}");
    }

    /// Whatever the bounds, no more comes at either end; and at a speed that he may fall to no more than
    /// the road takes there.
    #[test]
    fn at_every_speed_no_more_than_may_be() {
        for grade in [-8.0, -3.0, 0.0, 5.0] {
            for slowest in [0.0, 5.0, 9.0, 13.0] {
                for faster in [1.05, 1.15, 1.6] {
                    for most in [0.0, 5.0, 20.0, 60.0] {
                        let whole = road(grade, 0.6);
                        let span = span(slowest, faster);
                        let wanted = balance(&whole, slowest, MASS).min(most);
                        let shaped = span.shape(&whole, bounds(wanted, most), MASS);
                        let of = format!("{grade} %, {span:?}, {most} N: {shaped:?}");
                        assert!(
                            force(&shaped, slowest, MASS) <= wanted.max(0.0) + 0.01,
                            "{of}"
                        );
                        // A hundredth of a wind resistance is half a newton at 10 m/s.
                        assert!(force(&shaped, span.fastest, MASS) <= most + 1.5, "{of}");
                        let there = force(&whole, span.slower, MASS);
                        assert!(force(&shaped, span.slower, MASS) <= there + 1.5, "{of}");
                    }
                }
            }
        }
    }
}
