//! About how long a race takes the person on the trainer.
//!
//! It is an estimate, and says so wherever it is shown. The race is ridden once beforehand,
//! with everything in it but him: in his place there is somebody with the legs of a steady bot
//! of his FTP. He goes at what can be held for the time that is left, a little harder uphill
//! and easier downhill, and stays on a wheel for as long as his legs give what it takes. Where
//! it takes more than he gives for a wheel he gives that most, as a bot does, until the wheel
//! is out of reach. He neither attacks nor sprints, and does not take turns on purpose. A
//! person who races well is faster, one who has a bad day slower: by how much was not measured
//! on anybody.

use core::time::Duration;

use super::plan::Style;
use super::race::{Race, STEP};
use super::resolve::{ResolvedRace, ResolvedRollOut};
use super::result::RiderId;
use super::road::{Road, by_gradient, held_for, time_left};
use super::roll_out::{EASY, Him, RollOut};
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

/// How long the race takes, from the flag on after a neutral roll-out, a rider of this FTP and body mass on this bicycle, roughly; the same
/// whenever it is asked. None if he does not get home, or if nobody `is_waiting` any more: that
/// is asked after every simulated second, for it takes a while. An hour with twenty bots is
/// about a second of work in a release build.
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
        // Behind the lead car nobody does more than its pace takes.
        let easy = (race.roll_out.as_ref()).filter(|_| ridden.roll_out().is_some());
        let tempo = easy.map_or(tempo, |plan| plan.power_w);
        let is_fresh = legs.freshness() > SPENT;
        let power = me.wheel.map_or(tempo, |wheel| {
            let (close, wide) = GAP_M;
            let takes = wheel.power_w + CLOSING_W * (wheel.gap_m.min(wide) - close).max(0.0);
            if takes <= tempo || (takes <= most && is_fresh) {
                takes
            } else if is_fresh && wheel.gap_m <= wide {
                // Nobody sits up for one watt more than he likes to give. If he did, he would lose
                // speed, and the wheel would take more and more.
                most
            } else {
                tempo
            }
        });
        ridden.advance(legs.ride(power, LOOK), LOOK);
        let ranking = ridden.ranking();
        let home = ranking.iter().find(|one| one.rider == RiderId::Human);
        if let Some(time_s) = home.and_then(|one| one.time_s) {
            return Duration::try_from_secs_f64(time_s).ok();
        }
    }
    None
}

/// About how long a neutral roll-out of so many metres takes, from the standstill to the flag:
/// the lead car's pace for a rider of this FTP on this bicycle, ridden by itself. None if it does
/// not arrive.
#[must_use]
pub fn roll_out_time(
    course: &Course,
    rider: RidingParameters,
    ftp: Watts,
    length_m: f64,
) -> Option<Duration> {
    let plan = ResolvedRollOut {
        length_m,
        power_w: EASY * ftp.as_f64(),
    };
    let road = Road::new(course.clone(), course.length().0);
    let mut car = RollOut::new(&plan, course, rider, 0);
    let him = Him {
        speed: 1.0,
        power_w: car.power().0,
        braking_n: 0.0,
        off_the_car_n: 0.0,
        efficiency: rider.efficiency,
    };
    let mut steps = 0;
    while car.is_on() {
        steps += 1;
        if STEP * steps > LONGEST {
            return None;
        }
        let gradient = road.gradient(car.line_m());
        car.go(gradient, &[], &[], him, steps.into());
    }
    Some(STEP * steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::laps::Laps;
    use crate::race::plan::{BotPlan, Level};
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

    /// Among four stronger ones he is home when a bot with his legs is, who starts beside him in
    /// the same race: on average as near as it was when the number that he goes by hardly followed
    /// the wheel, 26 s. When it leapt behind every new wheel, and he went back to his own tempo
    /// whenever it was above the most that he gives, he was 84 s too late.
    #[test]
    fn among_a_few_stronger_ones_it_is_what_a_bot_with_his_legs_needs() -> TestResult {
        let course = Course::from_gradients(&[(Metres(20_000.0), GradePercent(0.0))])?;
        let preset = Preset {
            level: FieldLevel::Harder,
            temper: Temper::Mixed,
        };
        let rider = RidingParameters::default();
        let (races, mut later_s) = (12, 0.0);
        for seed in 1..=races {
            let mut plan = preset.plan(4, &Laps::new(&course, 1), seed);
            let race = plan.resolve(Watts(250), 70.0, &course)?;
            let found = estimate(&race, &course, rider, Watts(250), 70.0, || true);
            plan.bots.push(BotPlan {
                name: "Himself".into(),
                level: Level::PercentRiderFtp(100.0),
                mass_kg: Some(70.0),
                style: Style::Steady,
                orders: Vec::new(),
            });
            let himself = RiderId::at(plan.bots.len());
            let race = plan.resolve(Watts(250), 70.0, &course)?;
            // The person himself stays at the start.
            let mut ridden = Race::new(&race, course.clone(), rider);
            let mut needs = None;
            while needs.is_none() && ridden.elapsed() < Duration::from_secs(3600) {
                ridden.advance(Watts(0), LOOK);
                let ranking = ridden.ranking();
                let his = ranking.iter().find(|one| one.rider == himself);
                needs = his.and_then(|one| one.time_s);
            }
            later_s += found.ok_or("he does not come home")?.as_secs_f64();
            later_s -= needs.ok_or("nor does the bot")?;
        }
        later_s /= f64::from(races);
        assert!(later_s.abs() < 26.0, "{later_s} s");
        Ok(())
    }

    /// After a neutral roll-out it is the time of the race, from the flag on: that from the
    /// standstill, less some seconds.
    #[test]
    fn a_roll_out_is_not_in_it() -> TestResult {
        let course = Course::from_gradients(&[(Metres(6000.0), GradePercent(0.0))])?.repeating();
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Calm,
        };
        let time = |neutral_m| -> Result<f64, Box<dyn core::error::Error>> {
            let laps = Laps::after_a_roll_out(&course, 1, neutral_m);
            let race = preset
                .plan(11, &laps, 2)
                .resolve(Watts(250), 70.0, &course)?;
            let rider = RidingParameters::default();
            let time = estimate(&race, &course, rider, Watts(250), 70.0, || true);
            Ok(time.ok_or("he does not come home")?.as_secs_f64())
        };
        let (rolling, standing) = (time(1000)?, time(0)?);
        let sooner = standing - rolling;
        assert!((-3.0..25.0).contains(&sooner), "{rolling} {standing}");
        Ok(())
    }

    /// The time of the car alone is about that of a race's roll-out behind it.
    #[test]
    fn the_lead_car_takes_what_it_takes_in_a_race() -> TestResult {
        let course = Course::from_gradients(&[(Metres(6000.0), GradePercent(0.0))])?.repeating();
        let rider = RidingParameters::default();
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Calm,
        };
        let laps = Laps::after_a_roll_out(&course, 1, 1000);
        let race = preset
            .plan(11, &laps, 2)
            .resolve(Watts(250), 70.0, &course)?;
        let mut ridden = Race::new(&race, course.clone(), rider);
        while ridden.roll_out().is_some() && ridden.elapsed() < LONGEST {
            ridden.advance(Watts(125), LOOK);
        }
        // Asked once a second: so much later than the flag at most.
        let behind_it = ridden.elapsed().as_secs_f64();
        let alone =
            roll_out_time(&course, rider, Watts(250), 1000.0).ok_or("it does not arrive")?;
        let alone = alone.as_secs_f64();
        assert!((behind_it / alone - 1.0).abs() < 0.1, "{behind_it} {alone}");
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
