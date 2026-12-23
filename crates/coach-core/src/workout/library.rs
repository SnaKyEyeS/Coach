//! The standard sessions of the training plan, in percent of FTP.
//!
//! The plan states them in watts at an FTP of 190 W; the percentages are those
//! watts divided by 190 and rounded to whole percents (within 1 W, see the
//! tests), so they follow the FTP when it changes. What the plan leaves open is
//! settled here: warm-ups ramp up from 45 % and cool-downs ramp down to 45 %,
//! "easy" is 50 %, the easy part also follows the last interval, and minutes
//! left over up to the planned total are ridden in Zone 2 before the cool-down.
//!
//! The plan's TEST and LONG are not structured workouts and are not here.

use core::time::Duration;

use super::{CadenceTarget, Step, Target, Workout};

/// A session of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionCode {
    /// Endurance: steady Zone 2. Planned for 60 to 90 min, here 75.
    E,
    /// Endurance with three tempo blocks.
    ETempo,
    /// Sweet spot, 3 × 10 min.
    Ss1,
    /// Sweet spot, 3 × 15 min.
    Ss2,
    /// Sweet spot, 2 × 20 min.
    Ss3,
    /// Threshold, 3 × 10 min.
    T1,
    /// Threshold, 2 × 15 min.
    T2,
    /// Over-unders, 3 × 9 min.
    Ou,
    /// Short climbs at low cadence, 8 × 1 min.
    B1,
    /// Short climbs, 6 × 2 min.
    B2,
    /// Openers before an event.
    Open,
}

impl SessionCode {
    /// Every session, in the plan's order.
    pub const ALL: [Self; 11] = [
        Self::E,
        Self::ETempo,
        Self::Ss1,
        Self::Ss2,
        Self::Ss3,
        Self::T1,
        Self::T2,
        Self::Ou,
        Self::B1,
        Self::B2,
        Self::Open,
    ];

    /// The code as written in the plan.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::E => "E",
            Self::ETempo => "E+T",
            Self::Ss1 => "SS1",
            Self::Ss2 => "SS2",
            Self::Ss3 => "SS3",
            Self::T1 => "T1",
            Self::T2 => "T2",
            Self::Ou => "OU",
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::Open => "OPEN",
        }
    }

    /// The session with this code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|session| session.code() == code)
    }

    /// The workout.
    #[must_use]
    pub fn workout(self) -> Workout {
        match self {
            Self::E => Workout::new("Endurance")
                .step(warm_up(10))
                .step(zone_2(60))
                .step(cool_down(5)),
            Self::ETempo => Workout::new("Endurance with tempo")
                .step(warm_up(10))
                .repeat(3, &[range("Tempo", 10, 76.0, 84.0), zone_2(5)])
                .step(zone_2(15))
                .step(cool_down(5)),
            Self::Ss1 => Workout::new("Sweet spot 3 × 10")
                .step(warm_up(10))
                .repeat(3, &[range("Sweet spot", 10, 87.0, 92.0), easy(5)])
                .step(cool_down(5)),
            Self::Ss2 => Workout::new("Sweet spot 3 × 15")
                .step(warm_up(10))
                .repeat(3, &[range("Sweet spot", 15, 87.0, 92.0), easy(5)])
                .step(cool_down(5)),
            Self::Ss3 => Workout::new("Sweet spot 2 × 20")
                .step(warm_up(15))
                .repeat(2, &[range("Sweet spot", 20, 89.0, 94.0), easy(5)])
                .step(cool_down(10)),
            Self::T1 => Workout::new("Threshold 3 × 10")
                .step(warm_up(15))
                .repeat(3, &[range("Threshold", 10, 95.0, 100.0), easy(5)])
                .step(cool_down(10)),
            Self::T2 => Workout::new("Threshold 2 × 15")
                .step(warm_up(15))
                .repeat(2, &[range("Threshold", 15, 97.0, 103.0), easy(8)])
                .step(zone_2(4))
                .step(cool_down(10)),
            Self::Ou => {
                let under = steady("Under", 2, 92.0);
                let over = steady("Over", 1, 108.0);
                // Flat rather than nested: intervals.icu has no nested repeats.
                let set = [
                    under.clone(),
                    over.clone(),
                    under.clone(),
                    over.clone(),
                    under,
                    over,
                    easy(5),
                ];
                Workout::new("Over-unders 3 × 9")
                    .step(warm_up(15))
                    .repeat(3, &set)
                    .step(zone_2(3))
                    .step(cool_down(10))
            }
            Self::B1 => {
                let climb = range("Climb, seated", 1, 137.0, 147.0)
                    .with_cadence(CadenceTarget::between(60.0, 70.0));
                Workout::new("Short climbs 8 × 1")
                    .step(warm_up(15))
                    .repeat(8, &[climb, easy(3)])
                    .step(zone_2(3))
                    .step(cool_down(10))
            }
            Self::B2 => Workout::new("Short climbs 6 × 2")
                .step(warm_up(15))
                .repeat(6, &[range("Climb", 2, 121.0, 132.0), easy(3)])
                .step(zone_2(15))
                .step(cool_down(10)),
            Self::Open => Workout::new("Openers")
                .step(warm_up(10))
                .step(zone_2(10))
                .repeat(3, &[steady("Opener", 1, 116.0), zone_2(4)])
                .step(zone_2(5))
                .step(cool_down(5)),
        }
    }
}

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

fn range(cue: &str, length: u64, low: f64, high: f64) -> Step {
    Step::new(minutes(length), Target::percent_range(low, high)).with_cue(cue)
}

fn steady(cue: &str, length: u64, percent: f64) -> Step {
    Step::new(minutes(length), Target::percent(percent)).with_cue(cue)
}

fn warm_up(length: u64) -> Step {
    Step::new(minutes(length), Target::percent_ramp(45.0, 70.0)).with_cue("Warm-up")
}

fn cool_down(length: u64) -> Step {
    Step::new(minutes(length), Target::percent_ramp(65.0, 45.0)).with_cue("Cool-down")
}

fn zone_2(length: u64) -> Step {
    range("Endurance", length, 61.0, 71.0)
}

fn easy(length: u64) -> Step {
    steady("Easy", length, 50.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Watts;
    use crate::workout::intervals_icu::to_text;
    use crate::workout::{Limits, ResolvedTarget, WorkoutError};

    /// Total minutes; then the work as (watts low, watts high, minutes, times)
    /// at FTP 190 W, as the plan states it.
    type Planned = (SessionCode, u64, &'static [(i16, i16, u64, usize)]);

    const PLAN: [Planned; 11] = [
        (SessionCode::E, 75, &[(115, 135, 60, 1)]),
        (
            SessionCode::ETempo,
            75,
            &[(145, 160, 10, 3), (115, 135, 5, 3)],
        ),
        (SessionCode::Ss1, 60, &[(165, 175, 10, 3)]),
        (SessionCode::Ss2, 75, &[(165, 175, 15, 3)]),
        (SessionCode::Ss3, 75, &[(170, 178, 20, 2)]),
        (SessionCode::T1, 70, &[(180, 190, 10, 3)]),
        (SessionCode::T2, 75, &[(185, 195, 15, 2)]),
        (SessionCode::Ou, 70, &[(175, 175, 2, 9), (205, 205, 1, 9)]),
        (SessionCode::B1, 60, &[(260, 280, 1, 8)]),
        (SessionCode::B2, 70, &[(230, 250, 2, 6)]),
        (SessionCode::Open, 45, &[(220, 220, 1, 3)]),
    ];

    #[test]
    fn sessions_match_the_plan_at_its_ftp() -> Result<(), WorkoutError> {
        for (code, total, work) in PLAN {
            let workout = code.workout().resolve(Watts(190), &Limits::default())?;
            assert_eq!(workout.duration(), minutes(total), "{}", code.code());
            for &(low, high, length, times) in work {
                let found = workout
                    .steps()
                    .iter()
                    .filter(|step| {
                        let bounds = match step.target {
                            ResolvedTarget::Steady(watts) => (watts.0, watts.0),
                            ResolvedTarget::Range { low, high } => (low.0, high.0),
                            _ => return false,
                        };
                        step.duration == minutes(length)
                            && bounds.0.abs_diff(low) <= 1
                            && bounds.1.abs_diff(high) <= 1
                    })
                    .count();
                assert_eq!(found, times, "{} {low}-{high} W", code.code());
            }
        }
        Ok(())
    }

    #[test]
    fn every_session_starts_easy_and_ends_easy() {
        for code in SessionCode::ALL {
            let steps = code.workout().steps;
            let ends = [&steps[0], &steps[steps.len() - 1]];
            assert_eq!(
                ends.map(|s| s.cue.as_deref()),
                [Some("Warm-up"), Some("Cool-down")]
            );
            assert!((minutes(10)..=minutes(15)).contains(&ends[0].duration));
            assert!((minutes(5)..=minutes(10)).contains(&ends[1].duration));
        }
    }

    #[test]
    fn codes_round_trip() {
        for code in SessionCode::ALL {
            assert_eq!(SessionCode::from_code(code.code()), Some(code));
        }
        assert_eq!(SessionCode::from_code("TEST"), None);
    }

    #[test]
    fn every_session_can_be_sent_to_intervals_icu() {
        for code in SessionCode::ALL {
            assert!(to_text(&code.workout()).is_ok(), "{}", code.code());
        }
        assert_eq!(
            to_text(&SessionCode::B1.workout()).as_deref(),
            Ok("- Warm-up 15m ramp 45-70%\n\n\
                8x\n- Climb, seated 1m 137-147% 60-70rpm\n- Easy 3m 50%\n\n\
                - Endurance 3m 61-71%\n- Cool-down 10m ramp 65-45%\n")
        );
    }
}
