//! How often the person on the trainer and a bot are in the same place: he cannot steer, so
//! nobody ever holds him up, and where the app finds him no free line he goes through.

use coach_core::race::plan::Style;
use coach_core::race::race::{Race, RiderView};
use coach_core::race::result::RiderId;
use coach_core::race::shelter::BICYCLE_LENGTH;

use crate::Failure;
use crate::field::{bots, flat, race, ride};
use crate::person::{Manner, Person};
use crate::table::{percent, row};

/// Two bots who are level are at least so far apart across the road, in metres: the width of a
/// handlebar and a little air.
const APART: f64 = 0.5;
/// The handlebar without the air: nearer than this two riders touch.
const HANDLEBAR: f64 = 0.42;

/// Whether these two are level and nearer than so many metres across the road.
fn is_near(one: &RiderView, other: &RiderView, metres: f64) -> bool {
    // A bit less, for those who are just so far apart.
    (one.place.along_m - other.place.along_m).abs() < BICYCLE_LENGTH - 1e-6
        && (one.place.aside_m - other.place.aside_m).abs() < metres - 1e-6
}

/// How often and for how long he was nearer to a bot than so many metres, in tenths of a second.
struct Nearness {
    metres: f64,
    steps: usize,
    now: u32,
    lasted: Vec<u32>,
    races: usize,
}

impl Nearness {
    fn than(metres: f64) -> Self {
        Self {
            metres,
            steps: 0,
            now: 0,
            lasted: Vec::new(),
            races: 0,
        }
    }

    fn look(&mut self, me: &RiderView, bots: &[RiderView]) {
        if bots.iter().any(|bot| is_near(me, bot, self.metres)) {
            self.steps += 1;
            self.now += 1;
        } else {
            self.is_over();
        }
    }

    fn is_over(&mut self) {
        if self.now > 0 {
            self.lasted.push(self.now);
            self.now = 0;
        }
    }

    fn told(&mut self, steps: u32, races: u32) -> String {
        self.lasted.sort_unstable();
        let last = self.lasted.len().saturating_sub(1);
        let seconds = |share: f64| {
            let index = (last as f64 * share) as usize;
            f64::from(self.lasted.get(index).copied().unwrap_or(0)) / 10.0
        };
        format!(
            "{:.1} % of the time, in {:.0} % of the races, {:.1} times in a race, for {:.1} s in \
             the middle, {:.1} s in nine of ten, {:.1} s at the longest",
            percent(self.steps, steps),
            percent(self.races, races),
            self.lasted.len() as f64 / f64::from(races),
            seconds(0.5),
            seconds(0.9),
            seconds(1.0),
        )
    }
}

/// For one who holds wheels, one who passes everybody and one whom everybody passes.
pub fn through_one_another(races: u32) -> Result<(), Failure> {
    let forever = u32::MAX;
    let goes_back = Manner::Breaks {
        from_s: 120,
        every_s: forever,
        for_s: forever,
        watts: 130,
    };
    for count in [4, 11, 20] {
        for (name, manner) in [
            ("holds wheels", Manner::Sensible),
            ("passes them all", Manner::Attacks(200, 120)),
            ("is passed by all", goes_back),
        ] {
            count_them(name, manner, count, races)?;
        }
    }
    Ok(())
}

fn count_them(name: &str, manner: Manner, count: usize, races: u32) -> Result<(), Failure> {
    let (mut steps, mut bots_too) = (0_u32, 0);
    let mut nearness = [Nearness::than(APART), Nearness::than(HANDLEBAR)];
    for seed in 0..races {
        let field = bots(count, 100.0, Style::Steady);
        let mut race = race(field, &flat(6000.0)?, seed)?;
        let before = nearness.each_ref().map(|near| near.lasted.len());
        ride(&mut race, &mut Person::new(manner, seed), |race: &Race| {
            let mut riders = race.riders();
            riders.retain(|view| view.ranked.time_s.is_none());
            let me = riders
                .iter()
                .position(|view| view.ranked.rider == RiderId::Human);
            let me = me.map(|index| riders.swap_remove(index));
            for (index, one) in riders.iter().enumerate() {
                let others = riders[index + 1..].iter();
                bots_too += others.filter(|other| is_near(one, other, APART)).count();
            }
            // Until the last bot is home he is among them, or could be.
            if let Some(me) = me.filter(|_| !riders.is_empty()) {
                steps += 1;
                for near in &mut nearness {
                    near.look(&me, &riders);
                }
            }
        });
        for (near, before) in nearness.iter_mut().zip(before) {
            near.is_over();
            near.races += usize::from(near.lasted.len() > before);
        }
    }
    for near in &mut nearness {
        row(
            &format!(
                "One who {name}, {count} bots, 6 km: level with a bot and nearer than {} m",
                near.metres
            ),
            &near.told(steps, races),
            &format!("few; two bots: {bots_too} (never)"),
        );
    }
    Ok(())
}
