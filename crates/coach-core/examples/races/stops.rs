//! What becomes of the bots behind a person who stops, or only freewheels for a moment.

use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::RidingParameters;
use coach_core::race::plan::Style;
use coach_core::race::race::RiderView;
use coach_core::race::result::RiderId;
use coach_core::units::Metres;

use crate::Failure;
use crate::field::{FTP, MASS, bot, flat, hills, race};
use crate::person::{Manner, Person};
use crate::table::{percent, row};

/// So close behind him a bot may be held up by him, in metres.
const BEHIND: f64 = 12.0;
/// Held up is who is slower than this share of what it takes his FTP to alone on this road, and
/// does not get faster.
const SLOW: f64 = 0.6;
/// For longer than so many seconds, that is.
const LONGEST: u32 = 5;
/// Whoever passes him this long after he began to freewheel does so because of it, in seconds.
const PASSED_WITHIN: u32 = 7;

/// 10 km without a climb.
pub fn on_the_flat(races: u32) -> Result<(), Failure> {
    all_manners("flat", &flat(10_000.0)?, races)
}

/// 20 km with two climbs.
pub fn in_the_hills(races: u32) -> Result<(), Failure> {
    all_manners("hills", &hills()?, races)
}

/// A quarter of the races for each kind of person: with bots of all kinds, from 2 to 20.
fn all_manners(road: &str, course: &Course, races: u32) -> Result<(), Failure> {
    let breaks = |every_s, for_s, watts| {
        move |from_s| Manner::Breaks {
            from_s,
            every_s,
            for_s,
            watts,
        }
    };
    let forever = u32::MAX;
    behind_one(
        "stops for good",
        road,
        course,
        races / 4,
        breaks(forever, forever, 0),
    )?;
    behind_one(
        "stops for 20 s",
        road,
        course,
        races / 4,
        breaks(300, 20, 0),
    )?;
    behind_one(
        "goes on with 60 W",
        road,
        course,
        races / 4,
        breaks(forever, forever, 60),
    )?;
    behind_one(
        "freewheels for 5 s",
        road,
        course,
        races / 4,
        breaks(60, 5, 0),
    )
}

fn behind_one(
    name: &str,
    road: &str,
    course: &Course,
    races: u32,
    manner: impl Fn(u32) -> Manner,
) -> Result<(), Failure> {
    let styles = [
        Style::Steady,
        Style::Climber,
        Style::Sprinter,
        Style::Attacker,
        Style::WheelSucker,
    ];
    let (mut held_up, mut longest, mut standing, mut away) = (0, 0, 0, 0);
    let (mut breaks, mut behind, mut passed) = (0, 0, 0);
    for seed in 0..races {
        let count = [2, 3, 5, 8, 11, 20][seed as usize % 6];
        let bots =
            (0..count).map(|n| bot(n, 100.0 - (n % 4) as f64, styles[(n + seed as usize) % 5]));
        let mut race = race(bots.collect(), course, seed)?;
        let manner = manner(90 + seed * 37 % 700);
        let mut person = Person::new(manner, seed);
        let (mut held, mut stood, mut speeds) = (vec![0; count], vec![0; count], vec![0.0; count]);
        let mut worst = 0;
        // Those who were behind him when he began to freewheel.
        let mut followers: Vec<RiderId> = Vec::new();
        let mut is_racing = true;
        for second in 0..5000 {
            if !is_racing {
                break;
            }
            for tenth in 0..10 {
                let power = person.power(10 * second + tenth, &race);
                race.advance(power, Duration::from_millis(100));
            }
            let views = race.riders();
            let is_me = |view: &&RiderView| view.ranked.rider == RiderId::Human;
            let me = *views.iter().find(is_me).ok_or("nobody rides")?;
            let is_behind = |view: &RiderView| {
                let gap = me.place.along_m - view.place.along_m;
                view.ranked.rider != RiderId::Human && gap > 0.0 && gap < BEHIND
            };
            let since = |before| {
                second
                    .checked_sub(before)
                    .is_some_and(|then| manner.is_in_a_break(then))
            };
            if since(0) && !since(1) && me.ranked.time_s.is_none() {
                followers = views
                    .iter()
                    .filter(|view| is_behind(view))
                    .map(|view| view.ranked.rider)
                    .collect();
                breaks += usize::from(!followers.is_empty());
                behind += followers.len();
            }
            if since(PASSED_WITHIN) && !since(PASSED_WITHIN + 1) {
                let ahead = |view: &&RiderView| {
                    view.place.along_m > me.place.along_m && followers.contains(&view.ranked.rider)
                };
                passed += views.iter().filter(ahead).count();
                followers.clear();
            }
            is_racing = false;
            for view in &views {
                let RiderId::Bot(index) = view.ranked.rider else {
                    continue;
                };
                if view.ranked.time_s.is_some() {
                    continue;
                }
                is_racing = true;
                let gradient = course.gradient_at(Metres(view.place.along_m), Metres(20.0));
                let own = RidingParameters::default().with_rider(MASS).steady_speed(
                    f64::from(FTP),
                    gradient,
                    0.0,
                );
                let is_near = second > 60 && me.ranked.time_s.is_none() && is_behind(view);
                let is_slow = view.speed < SLOW * own && view.speed < speeds[index] + 0.1;
                held[index] = if is_near && is_slow {
                    held[index] + 1
                } else {
                    0
                };
                stood[index] = if is_near && view.speed < 1.0 {
                    stood[index] + 1
                } else {
                    0
                };
                speeds[index] = view.speed;
                worst = worst.max(held[index]);
                standing = standing.max(stood[index]);
            }
        }
        away += usize::from(is_racing);
        longest = longest.max(worst);
        held_up += usize::from(worst > LONGEST);
    }
    row(
        &format!("{road}, {races} races, a person who {name}"),
        &format!(
            "bots held up for more than {LONGEST} s in {held_up} races, for {longest} s at the longest, {standing} s of it at a standstill; \
             not home in {away}; of {behind} behind him at {breaks} breaks {:.0} % pass within {PASSED_WITHIN} s",
            percent(passed, behind.max(1) as u32)
        ),
        "0 races, a few seconds; 0",
    );
    Ok(())
}
