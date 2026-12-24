//! About how long a race takes the person on the trainer.
//!
//! It is an estimate, and says so wherever it is shown. The race is ridden once beforehand,
//! with everything in it but him: in his place there is somebody with the legs of a steady bot
//! of his FTP. He goes at what can be held for the time that is left, a little harder uphill
//! and easier downhill, and stays on a wheel for as long as his legs give what it takes. He
//! neither attacks nor sprints, and does not take turns on purpose. A person who races well is
//! faster, one who has a bad day slower: by how much was not measured on anybody.

use core::time::Duration;

use super::plan::Style;
use super::race::Race;
use super::resolve::ResolvedRace;
use super::result::RiderId;
use super::road::{Road, by_gradient, held_for, time_left};
use crate::course::Course;
use crate::physics::RidingParameters;
use crate::units::Watts;

/// How often he looks at the race.
const LOOK: Duration = Duration::from_secs(1);
/// He stays on a wheel only while more than this is left of his reserve, from 0 to 1.
const SPENT: f64 = 0.25;
/// What he adds to come closer, in watts for every metre of a gap ...
const CLOSING_W: f64 = 30.0;
/// ... that is wider than this and no wider than that, in metres.
const GAP_M: (f64, f64) = (1.0, 5.0);
/// Who is not home by then never will be.
const LONGEST: Duration = Duration::from_secs(48 * 3600);

/// How long the race takes a rider of this FTP and body mass on this bicycle, roughly; the same whenever it
/// is asked. None if he does not get home, or if nobody `is_waiting` any more: that is asked
/// after every simulated second, for it takes a while. An hour with twenty bots is about a
/// second of work in a release build.
#[must_use]
pub fn estimate(
    race: &ResolvedRace,
    course: &Course,
    rider: RidingParameters,
    ftp: Watts,
    mass_kg: f64,
    mut is_waiting: impl FnMut() -> bool,
) -> Option<Duration> {
    let traits = Style::Steady.traits();
    let mut legs = traits.legs(ftp.as_f64(), mass_kg);
    let road = Road::new(course.clone(), race.finish_m);
    let mut ridden = Race::new(race, course.clone(), rider);
    while is_waiting() && ridden.elapsed() < LONGEST {
        let me = ridden.human();
        let left = race.finish_m - me.along_m;
        let seconds = time_left(&rider, ftp.as_f64(), left, road.climbing_left(me.along_m));
        let tempo = held_for(ftp.as_f64(), seconds) * by_gradient(me.gradient);
        let most = traits.stays.at(me.gradient) * ftp.as_f64();
        let wheel = me.wheel.map(|wheel| {
            let (close, wide) = GAP_M;
            wheel.power_w + CLOSING_W * (wheel.gap_m.min(wide) - close).max(0.0)
        });
        let power = wheel
            .filter(|power| *power <= tempo || (*power <= most && legs.freshness() > SPENT))
            .unwrap_or(tempo);
        ridden.advance(legs.ride(power, LOOK), LOOK);
        let ranking = ridden.ranking();
        let home = ranking.iter().find(|one| one.rider == RiderId::Human);
        if let Some(time_s) = home.and_then(|one| one.time_s) {
            return Duration::try_from_secs_f64(time_s).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::laps::Laps;
    use crate::race::presets::{FieldLevel, Preset, Temper};
    use crate::units::{GradePercent, Metres};

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    /// The time over so much road, alone but for one rider, or among many.
    fn time(
        road: &[(f64, f32)],
        riders: u32,
        level: FieldLevel,
    ) -> Result<f64, Box<dyn core::error::Error>> {
        let road: Vec<_> = road
            .iter()
            .map(|(m, g)| (Metres(*m), GradePercent(*g)))
            .collect();
        let course = Course::from_gradients(&road)?;
        let temper = Temper::Calm;
        let plan = Preset { level, temper }.plan(riders, &Laps::new(&course, 1), 1);
        let race = plan.resolve(Watts(250), 70.0, &course)?;
        let ride = || {
            let rider = RidingParameters::default();
            estimate(&race, &course, rider, Watts(250), 70.0, || true)
        };
        let time = ride().ok_or("he does not come home")?;
        assert_eq!(ride(), Some(time));
        Ok(time.as_secs_f64())
    }

    #[test]
    fn it_is_near_what_the_physics_say() -> TestResult {
        // Uphill the others help little: 2 km at 8 % at what is held for ten minutes.
        let parameters = RidingParameters::default();
        let power = held_for(250.0, 600.0) * by_gradient(GradePercent(8.0));
        let alone = 2000.0 / parameters.steady_speed(power, GradePercent(8.0), 0.0);
        let found = time(&[(2000.0, 8.0)], 2, FieldLevel::Easier)?;
        assert!((found / alone - 1.0).abs() < 0.05, "{found} for {alone}");
        Ok(())
    }

    /// A bunch goes about as fast as the one at its front, who rides in the wind.
    #[test]
    fn stronger_company_takes_him_along() -> TestResult {
        let parameters = RidingParameters::default();
        let power = held_for(250.0, 600.0);
        let alone = 6000.0 / parameters.steady_speed(power, GradePercent(0.0), 0.0);
        let harder = time(&[(6000.0, 0.0)], 11, FieldLevel::Harder)?;
        let easier = time(&[(6000.0, 0.0)], 11, FieldLevel::Easier)?;
        assert!(harder < easier, "{harder} {easier}");
        // The start from a standstill takes some seconds.
        for found in [harder, easier] {
            assert!((0.95..1.08).contains(&(found / alone)), "{found} {alone}");
        }
        Ok(())
    }

    #[test]
    fn nobody_has_to_wait_for_it() -> TestResult {
        let course = Course::from_gradients(&[(Metres(50_000.0), GradePercent(0.0))])?;
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Calm,
        };
        let race = preset
            .plan(1, &Laps::new(&course, 1), 1)
            .resolve(Watts(250), 70.0, &course)?;
        let mut asked = 0;
        let found = estimate(
            &race,
            &course,
            RidingParameters::default(),
            Watts(250),
            70.0,
            || {
                asked += 1;
                asked < 5
            },
        );
        assert_eq!((found, asked), (None, 5));
        Ok(())
    }
}
