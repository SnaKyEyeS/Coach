//! The race that the rider prepared last.

use serde::{Deserialize, Serialize};

use crate::problem::{Report, Validate};
use crate::race::plan::RacePlan;
use crate::race::presets::{MOST_LAPS, Preset};

/// The last race, for the next time. It is kept without its course: the same race can be
/// ridden elsewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastRace {
    /// The level and the temper that were chosen last.
    pub preset: Preset,
    /// Whether the riders or their attacks were changed by hand since. If not, they are made
    /// anew from the preset for another course.
    pub is_customized: bool,
    /// The race. Its laps are those that the rider wants on a course that repeats.
    pub plan: RacePlan,
}

impl Validate for LastRace {
    fn check(&self, report: &mut Report) {
        report.field("plan", |report| {
            self.plan.check(report);
            report.within("laps", self.plan.laps.into(), 1.0, MOST_LAPS.into());
            // Every rider is edited by himself.
            report.ensure(self.plan.groups.is_empty(), "groups", "must be empty");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;
    use crate::race::laps::Laps;
    use crate::race::presets::{FieldLevel, Temper};
    use crate::units::{GradePercent, Metres};

    #[test]
    fn it_is_one_that_can_be_edited() -> Result<(), Box<dyn core::error::Error>> {
        let course = Course::from_gradients(&[(Metres(9000.0), GradePercent(0.0))])?;
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Lively,
        };
        let mut race = LastRace {
            preset,
            is_customized: false,
            plan: preset.plan(9, &Laps::new(&course, MOST_LAPS), 1),
        };
        race.validate()?;
        race.plan.laps += 1;
        assert!(race.validate().is_err());
        Ok(())
    }
}
