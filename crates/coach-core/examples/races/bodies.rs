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

/// Nearer than this across the road two riders touch, in metres.
const APART: f64 = 0.5;

/// Whether these two are in the same place.
fn touch(one: &RiderView, other: &RiderView) -> bool {
    // A bit less, for those who are just so far apart.
    (one.place.along_m - other.place.along_m).abs() < BICYCLE_LENGTH - 1e-6
        && (one.place.aside_m - other.place.aside_m).abs() < APART - 1e-6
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
    let (mut steps, mut inside, mut bots_too) = (0_u32, 0, 0);
    let (mut with_any, mut lasted) = (0, Vec::new());
    for seed in 0..races {
        let field = bots(count, 100.0, Style::Steady);
        let mut race = race(field, &flat(6000.0)?, seed)?;
        let mut now = 0_u32;
        let before = lasted.len();
        ride(&mut race, &mut Person::new(manner, seed), |race: &Race| {
            let mut riders = race.riders();
            riders.retain(|view| view.ranked.time_s.is_none());
            let me = riders
                .iter()
                .position(|view| view.ranked.rider == RiderId::Human);
            let me = me.map(|index| riders.swap_remove(index));
            for (index, one) in riders.iter().enumerate() {
                let others = &riders[index + 1..];
                bots_too += others.iter().filter(|other| touch(one, other)).count();
            }
            // Until the last bot is home he is among them, or could be.
            let Some(me) = me.filter(|_| !riders.is_empty()) else {
                return;
            };
            steps += 1;
            if riders.iter().any(|other| touch(&me, other)) {
                inside += 1;
                now += 1;
            } else if now > 0 {
                lasted.push(now);
                now = 0;
            }
        });
        if now > 0 {
            lasted.push(now);
        }
        with_any += usize::from(lasted.len() > before);
    }
    lasted.sort_unstable();
    let seconds = |tenths: Option<&u32>| f64::from(tenths.copied().unwrap_or(0)) / 10.0;
    row(
        &format!("One who {name}, {count} bots, 6 km: in one place with a bot"),
        &format!(
            "{:.1} % of the time, in {:.0} % of the races, {:.1} times in a race, for {:.1} s in the middle, \
             {:.1} s in nine of ten, {:.1} s at the longest",
            percent(inside, steps),
            percent(with_any, races),
            lasted.len() as f64 / f64::from(races),
            seconds(lasted.get(lasted.len() / 2)),
            seconds(lasted.get(lasted.len() * 9 / 10)),
            seconds(lasted.last()),
        ),
        &format!("few; two bots: {bots_too} (never)"),
    );
    Ok(())
}
