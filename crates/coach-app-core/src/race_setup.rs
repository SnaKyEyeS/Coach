//! The race that is prepared: its laps, who takes part, and who attacks where.
//!
//! What is kept is the [`LastRace`], in the store. Where it goes is chosen as for any other
//! ride ([`prepare`](crate::prepare)), so everything here is made from both together:
//!
//! - A race as the level and the temper make it is made anew for every road.
//! - One that was changed by hand stays as it is. What does not fit the road, such as an
//!   attack at a climb it does not have, is kept, told, and left out of the race. It counts
//!   again on a road where it fits.
//!
//! Distances count every lap, from the beginning of the course.

mod edit;
mod times;
mod view;

use std::sync::Arc;

use coach_core::model::LastRace;
use coach_core::race::laps::Laps;
use coach_core::race::plan::{Order, RacePlan, Style};
use coach_core::race::presets::{FieldLevel, Preset, Temper};
use coach_core::race::resolve::ResolvedRace;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::error::Result;
use crate::offer::Offer;
use crate::prepare::{Ground, NO_FTP, ground};
use crate::reply::Watch;
use crate::review::FigureLine;
use crate::wire::Span;

pub use edit::{AttackChange, BotChange};
use times::Question;
pub(crate) use times::{Times, close};

/// The first race of all.
const FIRST: Preset = Preset {
    level: FieldLevel::Even,
    temper: Temper::Mixed,
};
const FIRST_BOTS: u32 = 11;
const FIRST_LAPS: u32 = 2;
const FIRST_SEED: u32 = 1;

/// The race that is prepared.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RaceSetupState {
    /// It; none unless a race is chosen as the next ride.
    pub race: Option<Box<RaceSetup>>,
}

/// A race before it is ridden, on the road that is chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceSetup {
    /// It in a line: "Race against 11 riders at 90 to 105 % of your FTP, a few attacks".
    pub about_text: String,
    /// The laps. On a road that is no loop there is one, "Start to finish".
    pub laps: Amount,
    /// Whether the end of the road is its start, so that the laps can be chosen.
    pub is_loop: bool,
    /// From the start to the finish, over all laps; 0 if the road cannot be read.
    pub length_m: f64,
    /// About how long it takes the rider; none as long as that is not known.
    pub duration: Option<Span>,
    /// The figures of the whole race, in the order they are shown: distance, climbing, time,
    /// steepest 100 m, climbs. As long as the time is not known its words say so, and its
    /// value is 0. There are none if the road cannot be read.
    pub figures: Vec<FigureLine>,
    /// What stands at the start of its profile: "0 km".
    pub start_text: String,
    /// What stands at its end: "28.8 km".
    pub end_text: String,
    /// How many riders there are besides the rider.
    pub bot_count: Amount,
    /// How strong they are, to choose from. None is chosen once they were changed by hand.
    pub levels: Vec<Offer>,
    /// How strong they are: "90 to 105 % of your FTP".
    pub level_text: String,
    /// How lively the racing is, to choose from. None is chosen once it was changed by hand.
    pub tempers: Vec<Offer>,
    /// How many attacks are planned, in words: "a few attacks".
    pub temper_text: String,
    /// The same as a number: "2 planned".
    pub attacks_text: String,
    /// The riders.
    pub bots: Vec<RaceBot>,
    /// What stands along the profile, in the order of the road: where a lap begins, and where
    /// an attack does.
    pub marks: Vec<RaceMark>,
    /// Whether the riders or their attacks were changed by hand.
    pub is_customized: bool,
    /// What can be done: one more rider, the same race with other events.
    pub offers: Vec<Offer>,
    /// What is wrong with it on this road.
    pub problem_text: Option<String>,
}

/// A whole number that is made smaller or larger step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amount {
    /// It, in the unit of its words.
    pub value: u32,
    /// The least it can be.
    pub least: u32,
    /// The most.
    pub most: u32,
    /// It in words: "3 laps".
    pub text: String,
}

/// A simulated rider before the race.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceBot {
    /// What commands name him by.
    pub id: String,
    /// His name.
    pub name: String,
    /// How he rides.
    pub style: Style,
    /// That in words: "Wheel sucker".
    pub style_text: String,
    /// The styles to choose from.
    pub styles: Vec<Offer>,
    /// How strong he is, in percent of the rider's FTP, and beside it for his own mass:
    /// "98 % · 4.1 W/kg".
    pub level: Amount,
    /// His FTP; none as long as the rider has none.
    pub ftp_w: Option<f64>,
    /// His body mass in kg: "55 kg", or "as you".
    pub mass: Amount,
    /// The attacks planned for him.
    pub attacks: Vec<RaceAttack>,
    /// What can be done with him: one more attack, another name, take him out.
    pub offers: Vec<Offer>,
}

/// An attack that is planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceAttack {
    /// What commands name it by. It counts within the rider: once one of his attacks is taken
    /// out, those after it move up.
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

/// The last race on the road that is chosen.
struct Setup {
    /// It as it is kept.
    last: LastRace,
    ground: Ground,
    /// The laps that are ridden: one on a road that is no loop, whatever is wanted elsewhere.
    laps: Laps,
}

impl Setup {
    /// What is prepared now; none unless a race is chosen.
    fn now(core: &Core) -> Result<Option<Self>> {
        let Some(ground) = ground(core)? else {
            return Ok(None);
        };
        let last = core.store.read(|reader| reader.last_race())?;
        let wanted = last.as_ref().map_or(FIRST_LAPS, |last| last.plan.laps);
        let laps = Laps::new(&ground.course, if ground.is_loop() { wanted } else { 1 });
        let last = last.unwrap_or_else(|| made(FIRST, FIRST_BOTS, wanted, FIRST_SEED, &laps));
        let mut setup = Self { last, ground, laps };
        // As long as the road cannot be read the race stays that of the one before.
        if !setup.last.is_customized && setup.ground.problem.is_none() {
            setup.make_anew(setup.last.preset, setup.bots());
        }
        Ok(Some(setup))
    }

    /// Puts the race in its place that this level and temper make with so many riders. Its
    /// laps and its seed stay.
    fn make_anew(&mut self, preset: Preset, bots: u32) {
        let plan = &self.last.plan;
        self.last = made(preset, bots, plan.laps, plan.seed, &self.laps);
    }

    /// Changes how many laps are wanted. A race that was not changed by hand has other
    /// attacks then.
    fn set_laps(&mut self, count: u32) {
        self.last.plan.laps = count;
        self.laps = Laps::new(&self.ground.course, count);
        if !self.last.is_customized {
            self.make_anew(self.last.preset, self.bots());
        }
    }

    /// How many riders there are besides the rider: 20 at most.
    fn bots(&self) -> u32 {
        self.last.plan.bots.len() as u32
    }

    /// How many there are with him.
    fn riders(&self) -> usize {
        self.last.plan.bots.len() + 1
    }

    /// The race as it can be ridden here: with the laps of this road, and without the orders
    /// that do not fit it.
    fn fitting(&self) -> RacePlan {
        let mut plan = self.last.plan.clone();
        plan.laps = self.laps.count();
        for bot in &mut plan.bots {
            bot.orders
                .retain(|Order::Attack(attack)| self.laps.place(attack.start).is_ok());
        }
        plan
    }

    /// That in plain numbers, or why it cannot be ridden, in a sentence.
    fn resolved(&self) -> std::result::Result<ResolvedRace, String> {
        let ftp = self.ground.ftp.ok_or_else(|| NO_FTP.to_owned())?;
        self.fitting()
            .resolve(ftp, self.ground.mass_kg, &self.ground.course)
            // The race by itself is one that was kept, the rider's figures are those of his
            // profile, and the orders fit: what is left is its length.
            .map_err(|_| TOO_SHORT.to_owned())
    }
}

/// Said of a race in which the riders have no room to line up.
const TOO_SHORT: &str = "This race is hardly longer than the rows its riders line up in. Choose \
                         more laps, fewer riders or a longer road.";

/// The race that these words make on these laps, and which is kept with so many of them for a
/// road where they can be chosen.
fn made(preset: Preset, bots: u32, wanted_laps: u32, seed: u32, laps: &Laps) -> LastRace {
    LastRace {
        preset,
        is_customized: false,
        plan: RacePlan {
            laps: wanted_laps,
            ..preset.plan(bots, laps, seed)
        },
    }
}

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
    let has_road = setup.ground.problem.is_none();
    let race = resolved.as_ref().ok().filter(|_| has_road);
    let question = race.and_then(|race| Question::of(race, &setup.ground));
    let time = times::ask(core, question);
    let race = view::of(&setup, &resolved, time);
    core.states.race_setup.publish(RaceSetupState {
        race: Some(Box::new(race)),
    });
    resolved.err().into_iter().collect()
}

impl App {
    /// The race that is prepared.
    #[must_use]
    pub fn race_setup(&self) -> Watch<RaceSetupState> {
        self.core().states.race_setup.watch()
    }
}
