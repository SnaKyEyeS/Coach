//! The race that is prepared: its laps, who takes part, and who attacks where.
//!
//! What is kept is the [`LastRace`], in the store. Where it goes is chosen as for any other
//! ride ([`prepare`](crate::prepare)), so everything here is made from both together:
//!
//! - A race as the level and the temper make it is made anew for every road.
//! - One that was changed by hand stays as it is. What does not fit the road, such as an
//!   attack at a climb it does not have, is kept, told, and left out of the race. It counts
//!   again on a road where it fits.
//! - Without a road, if its file cannot be read, there are the riders and nothing else: no
//!   laps, no places and no attacks. Those that were planned by hand are kept, and nothing can
//!   be changed by hand until there is a road again.
//!
//! Distances count every lap, from the beginning of the course.

mod edit;
mod times;
mod view;

use std::sync::Arc;

use coach_core::course::{AfterTheEnd, Course};
use coach_core::model::LastRace;
use coach_core::race::laps::Laps;
use coach_core::race::plan::Style;
use coach_core::race::presets::Preset;
use coach_core::race::resolve::ResolvedRace;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::course::Loaded;
use crate::error::{AppError, Result};
use crate::offer::Offer;
use crate::prepare::{Ground, NO_FTP, ground, refused_road};
use crate::reply::Watch;
use crate::review::FigureLine;
use crate::view::format::{count, road_length};
use crate::wire::Span;

pub use edit::{AttackChange, BotChange};
use times::Question;
pub(crate) use times::{Times, close};
pub(crate) use view::field_of;

/// The race that is prepared.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RaceSetupState {
    /// It; none unless a race is chosen as the next ride.
    pub race: Option<Box<RaceSetup>>,
}

/// A race before it is ridden, on the road that is chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceSetup {
    /// It in a line: "Race against 11 riders at 90 to 105 % of your FTP, a few planned attacks".
    pub about_text: String,
    /// The laps. On a road that is no loop there is one, "Start to finish"; none if the road
    /// cannot be read.
    pub laps: Option<Amount>,
    /// Whether the end of the road is its start, so that the laps can be chosen.
    pub is_loop: bool,
    /// From the beginning of the course to the finish, over all laps: what the profile and its
    /// marks go by. After a roll-out on a road that is no loop the race itself is shorter; that is
    /// the `distance` among the figures. None if the road cannot be read.
    pub length_m: Option<f64>,
    /// About how long it takes the rider; none as long as that is not known.
    pub duration: Option<Span>,
    /// The figures of the whole race, in the order they are shown: distance, climbing, time,
    /// steepest 100 m, climbs. As long as the time is not known its words say so, and it
    /// has no value. There are none if the road cannot be read.
    pub figures: Vec<FigureLine>,
    /// What stands at the start of its profile: "0 km"; none if the road cannot be read.
    pub start_text: Option<String>,
    /// What stands at its end: "28.8 km".
    pub end_text: Option<String>,
    /// How many riders there are besides the rider.
    pub bot_count: Amount,
    /// How strong they are, to choose from. None is chosen once they were changed by hand.
    pub levels: Vec<Offer>,
    /// How strong the weakest is, in percent of the rider's FTP.
    pub level_min_percent: f64,
    /// How strong the strongest is.
    pub level_max_percent: f64,
    /// Both in words: "90 to 105 % of your FTP".
    pub level_text: String,
    /// How lively the racing is, to choose from. None is chosen once it was changed by hand.
    pub tempers: Vec<Offer>,
    /// How many attacks are planned that take place on this road; none if it cannot be read.
    pub attack_count: Option<u32>,
    /// That in words: "2 planned".
    pub attack_count_text: Option<String>,
    /// The riders.
    pub bots: Vec<RaceBot>,
    /// What stands along the profile, in the order of the road: where a lap begins, and where
    /// an attack does.
    pub marks: Vec<RaceMark>,
    /// The neutral metres before the race.
    pub roll_out: RaceRollOut,
    /// Whether the riders or their attacks were changed by hand.
    pub is_customized: bool,
    /// What can be done: one more rider, the same race with other events.
    pub offers: Vec<Offer>,
    /// What is wrong with it on this road.
    pub problem_text: Option<String>,
}

/// The neutral roll-out before a race: the field behind a lead car, up to kilometre zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceRollOut {
    /// How long it can be, to choose from: none, 250 m, 500 m, 1 km, 2 km.
    pub lengths: Vec<Offer>,
    /// How long it is on this road, in metres; 0 for none. It can be shorter than what is chosen, on
    /// a road that is no loop.
    pub length_m: f64,
    /// That in words: "500 m", "None".
    pub length_text: String,
    /// What it means for this race, in a few sentences: how long it takes, that the race's
    /// figures count from the flag, and where it is steep.
    pub about_text: String,
    /// Whether that is to be written out: a roll-out is chosen and there is a road to say it of.
    pub is_told: bool,
    /// Where the race begins, in metres from the beginning of the course, as the marks and the
    /// profile count: 0 on a loop, whose roll-out is before its line, and without one. None if the
    /// road cannot be read.
    pub start_m: Option<f64>,
}

/// A whole number that is made smaller or larger step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amount {
    /// It.
    pub value: u32,
    /// It in words: "3 laps".
    pub value_text: String,
    /// The lowest value.
    pub min: u32,
    /// The highest value.
    pub max: u32,
    /// Its unit; empty if it has none.
    pub unit: String,
}

/// A simulated rider before the race.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceBot {
    /// What commands name him by, whatever he is called. Nobody else ever has it.
    pub id: String,
    /// His name.
    pub name: String,
    /// How he rides.
    pub style: Style,
    /// That in words: "Wheel sucker".
    pub style_text: String,
    /// The styles to choose from.
    pub styles: Vec<Offer>,
    /// How strong he is, in percent of the rider's FTP, and beside it for his own mass, if
    /// that is known: "98 % · 4.1 W/kg".
    pub level: Amount,
    /// His FTP; none as long as the rider has none.
    pub ftp_w: Option<f64>,
    /// His body mass in kg: "55 kg", or "as you". If the rider has not said his own, that is
    /// the usual one that every ride takes then, as `preparation.remarks` says.
    pub mass: Amount,
    /// Gives him the body mass of the rider; chosen as long as he has none of his own.
    pub mass_as_you: Offer,
    /// The attacks planned for him, in the order of the road, and those that have no place on it
    /// last; none is shown as long as the road cannot be read.
    pub attacks: Vec<RaceAttack>,
    /// What can be done with him: one more attack, another name, take him out.
    pub offers: Vec<Offer>,
}

/// An attack that is planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceAttack {
    /// What commands name it by. It stays when the attack is moved or changed, and no other one
    /// ever has it.
    pub id: String,
    /// Where it starts, in metres from the beginning of the course; none if this road has no
    /// such place.
    pub at_m: Option<f64>,
    /// That in words: "Lap 2, climb 1", "2.4 km to go".
    pub at_text: String,
    /// How long it lasts.
    pub duration: Span,
    /// The lengths to choose from.
    pub durations: Vec<Offer>,
    /// How hard it is, in percent of the FTP of the one who attacks.
    pub strength_percent: f64,
    /// That in words: "160 % of Anna's own FTP".
    pub strength_text: String,
    /// How hard it can be, to choose from.
    pub strengths: Vec<Offer>,
    /// It on a button: "Lap 2, climb 1 · 1 min".
    pub text: String,
    /// Why it is left out of the race.
    pub problem_text: Option<String>,
    /// What can be done with it: take it out.
    pub offers: Vec<Offer>,
}

/// Something along the profile of a race.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceMark {
    /// Which; that of an attack is its own.
    pub id: String,
    /// Where it is, in metres from the beginning of the course.
    pub at_m: f64,
    /// That in words.
    pub at_text: String,
    /// What stands beside it: "Anna", "Lap 2".
    pub label: String,
    /// What it is.
    pub kind: MarkKind,
    /// Whether it can be put elsewhere: `move_race_attack`.
    pub is_movable: bool,
}

/// What a [`RaceMark`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// A lap begins.
    Lap,
    /// Somebody attacks.
    Attack,
}

/// A race on a road, in a line: "10.9 km · 1 lap · 11 riders". A road that is ridden once has
/// no laps to tell of.
pub(crate) fn summary(course: Arc<Course>, last: &LastRace) -> String {
    let road = Road::new(course, last.laps, last.neutral_m);
    let laps = road.laps.count() as usize;
    let parts = [
        Some(road_length(road.laps.race_m())),
        road.is_loop().then(|| count(laps, "lap", "laps")),
        Some(count(last.bots.len(), "rider", "riders")),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

/// The last race on the road that is chosen.
struct Setup {
    /// It as it is kept.
    last: LastRace,
    ground: Ground,
    /// Its road, or why there is none, in a sentence.
    road: std::result::Result<Road, String>,
}

/// The road of a race.
struct Road {
    course: Arc<Course>,
    /// The laps that are ridden: one on a road that is no loop, whatever is wanted elsewhere.
    laps: Laps,
}

impl Road {
    /// Of a road that is no loop there is one lap, however many are wanted. `neutral_m` is the
    /// roll-out that is wanted before it.
    fn new(course: Arc<Course>, wanted: u32, neutral_m: u32) -> Self {
        let count = if is_loop(&course) { wanted } else { 1 };
        let laps = Laps::after_a_roll_out(&course, count, neutral_m);
        Self { course, laps }
    }

    fn is_loop(&self) -> bool {
        is_loop(&self.course)
    }
}

/// Whether its end is its start. A road that begins again with a jump is none: it is ridden
/// once, from its start to its finish.
fn is_loop(course: &Course) -> bool {
    course.after_the_end() == AfterTheEnd::Loop
}

impl Setup {
    /// What is prepared now; none unless a race is chosen.
    fn now(core: &Core) -> Result<Option<Self>> {
        let Some(ground) = ground(core)? else {
            return Ok(None);
        };
        let last = core.store.read(|reader| reader.last_race())?;
        let last = last.unwrap_or_else(|| LastRace::first(None));
        let road = ground.road.clone();
        let road = road.map(|road| Road::new(road.course, last.laps, last.neutral_m));
        Ok(Some(Self {
            // Without a road the race stays that of the one before.
            last: last.on(road.as_ref().ok().map(|road| &road.laps)),
            ground,
            road,
        }))
    }

    /// The laps; none without a road.
    fn laps(&self) -> Option<&Laps> {
        self.road.as_ref().ok().map(|road| &road.laps)
    }

    /// Changes how many laps are wanted on this road. A race that was not changed by hand has
    /// other attacks then.
    fn set_laps(&mut self, count: u32) {
        self.last.laps = count;
        self.lay_out();
    }

    /// Changes how long the field rolls out before it. The same goes for the attacks: on a road that
    /// is no loop the race begins elsewhere then.
    fn set_roll_out(&mut self, metres: u32) {
        self.last.neutral_m = metres;
        self.lay_out();
    }

    /// Puts the race as it is wanted by now on its road.
    fn lay_out(&mut self) {
        let last = &self.last;
        if let Ok(road) = &mut self.road {
            *road = Road::new(Arc::clone(&road.course), last.laps, last.neutral_m);
        }
        self.last = self.last.clone().on(self.laps());
    }

    /// Has a preset make the riders and their attacks.
    fn make_anew(&mut self, preset: Preset, bots: u32) {
        let laps = self.laps().cloned();
        self.last.make_anew(preset, bots, laps.as_ref());
    }

    /// How many riders there are with the rider himself.
    fn riders(&self) -> usize {
        self.last.bots.len() + 1
    }

    /// Why it cannot be ridden on this road for now.
    fn refused_road(&self) -> Option<String> {
        refused_road(&self.road.as_ref().ok()?.course)
    }

    /// The race as it can be ridden here, in plain numbers: with the laps of this road, and
    /// without the attacks that do not fit it. Or what keeps it from being ridden, in a
    /// sentence each; that there is no road is not among them.
    fn resolved(&self) -> std::result::Result<ResolvedRace, Vec<String>> {
        let ftp = self.ground.ftp.ok_or_else(|| vec![NO_FTP.to_owned()])?;
        let Road { course, laps } = self.road.as_ref().map_err(|_| Vec::new())?;
        if !laps.has_room(self.riders()) {
            return Err(vec![TOO_SHORT.to_owned()]);
        }
        let is_there = |start| laps.place(start).is_ok();
        let plan = self.last.plan(laps.count(), is_there);
        plan.resolve(ftp, self.ground.mass_kg(), course)
            // Nothing that is known to happen.
            .map_err(|problems| vec![format!("This race cannot be ridden: {problems}.")])
    }
}

/// Said of a race in which the riders have no room to line up.
const TOO_SHORT: &str = "This race is hardly longer than the rows its riders line up in. Choose \
                         more laps, fewer riders or a longer road.";

/// Shows the race as it is now, and asks how long it takes. Gives what keeps it from being
/// ridden, a sentence each, as far as the choice of the road does not say it.
pub(crate) fn refresh(core: &Arc<Core>) -> Vec<String> {
    let setup = match Setup::now(core) {
        Ok(setup) => setup,
        Err(error) => {
            core.states.race_setup.publish(RaceSetupState::default());
            return vec![error.to_string()];
        }
    };
    let Some(setup) = setup else {
        times::ask(core, None);
        core.states.race_setup.publish(RaceSetupState::default());
        return Vec::new();
    };
    let resolved = setup.resolved();
    let question = Question::of(&setup, resolved.as_ref().ok());
    let time = times::ask(core, question);
    let mut problems = resolved.err().unwrap_or_default();
    let race = view::of(&setup, &problems, time);
    problems.extend(setup.refused_road());
    core.states.race_setup.publish(RaceSetupState {
        race: Some(Box::new(race)),
    });
    problems
}

/// The race that is prepared, for this rider on this road, to be started now. It is the one that
/// is there the next time.
pub(crate) fn ready(core: &Core) -> Result<(ResolvedRace, Loaded)> {
    let setup = Setup::now(core)?.ok_or(AppError::NotNow("No race is chosen."))?;
    let race = setup.resolved().map_err(AppError::NotReady)?;
    if let Some(why) = setup.refused_road() {
        return Err(AppError::NotReady(vec![why]));
    }
    let Setup { last, ground, .. } = setup;
    let road = ground.road.map_err(AppError::Conflict)?;
    core.store.write(|writer| writer.set_last_race(last))?;
    Ok((race, road))
}

impl App {
    /// The race that is prepared.
    #[must_use]
    pub fn race_setup(&self) -> Watch<RaceSetupState> {
        self.core().states.race_setup.watch()
    }
}
