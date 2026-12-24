//! Changing the race that is prepared. Each change is kept at once; those of the riders and
//! their attacks make the race one that was changed by hand.

use coach_core::race::plan::{
    Attack, AttackStart, BotPlan, DURATION_S, Level, MASS_KG, MOST_BOTS, Order, RIDER_FTP_PERCENT,
    STRENGTH_PERCENT, Style,
};
use coach_core::race::presets::{FieldLevel, MOST_LAPS, Preset, Temper, attack};
use serde::{Deserialize, Serialize};

use super::{RaceMark, Setup, view};
use crate::app::App;
use crate::error::{AppError, Result};
use crate::reply::Reply;

/// Most attacks that one rider can be given here.
pub(super) const MOST_ATTACKS: usize = 5;
/// Said to whoever takes the last rider out.
pub(super) const LAST_ONE: &str = "Somebody has to be there to race against.";
/// Where a new attack is put if no climb is free, as shares of the race, the best first.
const PLACES: [f64; 6] = [0.83, 0.72, 0.6, 0.45, 0.3, 0.15];
/// Attacks closer together than this share of the race are at the same place.
const SAME_PLACE: f64 = 0.02;
/// Longest name of a rider that is given here, in characters.
const LONGEST_NAME: usize = 40;

/// What is changed about a rider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotChange {
    /// His name, by which commands name him from then on.
    Name(String),
    /// How he rides.
    Style(Style),
    /// How strong he is, in percent of the rider's FTP.
    LevelPercent(u32),
    /// His body mass; none for that of the rider.
    MassKg(Option<u32>),
}

/// What is changed about an attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackChange {
    /// How long it lasts.
    DurationS(u32),
    /// How hard it is, in percent of the FTP of the one who attacks.
    StrengthPercent(u32),
}

/// What commands name an attack by: the rider, and which of his it is.
pub(super) fn attack_id(bot: &str, index: usize) -> String {
    format!("{bot}/{}", index + 1)
}

fn gone(what: &str) -> AppError {
    AppError::Conflict(format!("This {what} is not there any more."))
}

/// Refuses a value outside its limits, in a sentence: "A race has 1 to 20 laps, not 25."
fn within(value: u32, limits: (f64, f64), what: &str, unit: &str) -> Result<()> {
    let (least, most) = limits;
    if (least..=most).contains(&f64::from(value)) {
        Ok(())
    } else {
        Err(AppError::Invalid(format!(
            "{what} {least} to {most} {unit}, not {value}."
        )))
    }
}

impl Setup {
    fn bot(&mut self, id: &str) -> Result<&mut BotPlan> {
        let mut bots = self.last.plan.bots.iter_mut();
        bots.find(|bot| bot.name == id).ok_or_else(|| gone("rider"))
    }

    /// The rider an attack belongs to, and which of his orders it is.
    fn attack_of(&mut self, id: &str) -> Result<(&mut BotPlan, usize)> {
        let known =
            |bot: &BotPlan| (0..bot.orders.len()).find(|at| attack_id(&bot.name, *at) == id);
        let mut bots = self.last.plan.bots.iter_mut();
        bots.find_map(|bot| known(bot).map(|index| (bot, index)))
            .ok_or_else(|| gone("attack"))
    }

    fn attack(&mut self, id: &str) -> Result<&mut Attack> {
        let (bot, index) = self.attack_of(id)?;
        match bot.orders.get_mut(index) {
            Some(Order::Attack(attack)) => Ok(attack),
            None => Err(gone("attack")),
        }
    }

    /// Why nobody can be given an attack on this road; none if one can.
    pub(super) fn no_attack(&self) -> Option<String> {
        self.ground.problem.clone().or_else(|| {
            let is_open = self.laps.open_road(self.riders()).is_some();
            (!is_open).then(|| "This race is too short for an attack.".to_owned())
        })
    }

    /// The start that is meant by a place on the profile.
    fn start_near(&self, at_m: f64) -> Result<AttackStart> {
        if let Some(why) = self.no_attack() {
            return Err(AppError::Conflict(why));
        }
        let start = self.laps.start_near(at_m, self.riders());
        start.ok_or_else(|| AppError::Conflict("There is no such place.".to_owned()))
    }

    /// Where a new attack goes if nobody says where: to the last climb at which there is none
    /// yet, else to the end of the race, or before that where there is room.
    fn free_place(&self) -> f64 {
        let finish = self.laps.finish_m();
        let bots = self.last.plan.bots.iter();
        let taken: Vec<f64> = bots
            .flat_map(|bot| &bot.orders)
            .filter_map(|Order::Attack(attack)| self.laps.place(attack.start).ok())
            .collect();
        let is_free = |at: &f64| {
            taken
                .iter()
                .all(|other| (other - at).abs() > finish * SAME_PLACE)
        };
        let open = self.laps.open_road(self.riders()).unwrap_or_default();
        let feet: Vec<f64> = self.laps.feet().map(|foot| foot.at_m).collect();
        let feet = feet
            .into_iter()
            .rev()
            .filter(|at| (open.0..=open.1).contains(at));
        let mut places = feet.chain(PLACES.map(|share| share * finish));
        places.find(is_free).unwrap_or(finish * PLACES[0])
    }

    fn edit_bot(&mut self, id: &str, change: BotChange) -> Result<()> {
        match change {
            BotChange::Name(name) => {
                let name = name.trim();
                let length = name.chars().count();
                if !(1..=LONGEST_NAME).contains(&length) {
                    return Err(AppError::Invalid(format!(
                        "A name has 1 to {LONGEST_NAME} characters, not {length}."
                    )));
                }
                let same =
                    |other: &BotPlan| other.name.trim().to_lowercase() == name.to_lowercase();
                let mut others = self.last.plan.bots.iter().filter(|other| other.name != id);
                if others.any(same) {
                    return Err(AppError::Invalid(format!(
                        "Somebody else is called {name} already."
                    )));
                }
                self.bot(id)?.name = name.to_owned();
            }
            BotChange::Style(style) => self.bot(id)?.style = style,
            BotChange::LevelPercent(percent) => {
                within(
                    percent,
                    RIDER_FTP_PERCENT.into_inner(),
                    "The level is",
                    "% of your FTP",
                )?;
                self.bot(id)?.level = Level::PercentRiderFtp(percent.into());
            }
            BotChange::MassKg(mass) => {
                if let Some(mass) = mass {
                    within(mass, MASS_KG.into_inner(), "The weight is", "kg")?;
                }
                self.bot(id)?.mass_kg = mass.map(f64::from);
            }
        }
        Ok(())
    }

    fn edit_attack(&mut self, id: &str, change: AttackChange) -> Result<()> {
        let attack = self.attack(id)?;
        match change {
            AttackChange::DurationS(seconds) => {
                let (least, most) = DURATION_S.into_inner();
                within(seconds, (least.into(), most.into()), "An attack lasts", "s")?;
                attack.duration_s = seconds;
            }
            AttackChange::StrengthPercent(percent) => {
                within(
                    percent,
                    STRENGTH_PERCENT.into_inner(),
                    "An attack has",
                    "% of the FTP of its rider",
                )?;
                attack.strength_percent_own_ftp = percent.into();
            }
        }
        Ok(())
    }

    fn add_attack(&mut self, id: &str, at_m: Option<f64>) -> Result<String> {
        let start = self.start_near(at_m.unwrap_or_else(|| self.free_place()))?;
        let bot = self.bot(id)?;
        if bot.orders.len() >= MOST_ATTACKS {
            return Err(AppError::Conflict(format!(
                "Nobody attacks more than {MOST_ATTACKS} times."
            )));
        }
        bot.orders.push(Order::Attack(attack(bot.style, start)));
        Ok(attack_id(&bot.name, bot.orders.len() - 1))
    }

    /// The mark of an attack that was just put somewhere.
    fn placed(&self, id: &str) -> Result<RaceMark> {
        view::mark_of(self, id).ok_or_else(|| gone("attack"))
    }
}

impl App {
    /// Has the race go over so many laps, on a road that is a loop.
    pub fn set_race_laps(&self, laps: u32) -> Reply<()> {
        self.change_race(move |setup| {
            if !setup.ground.is_loop() {
                return Err(AppError::Conflict(
                    "This road is no loop: it is ridden once, from its start to its finish."
                        .to_owned(),
                ));
            }
            within(laps, (1.0, MOST_LAPS.into()), "A race has", "laps")?;
            setup.set_laps(laps);
            Ok(())
        })
    }

    /// Has so many riders take part besides the rider. A race that was changed by hand keeps
    /// those it has: others join them, or the last ones go.
    pub fn set_race_bots(&self, count: u32) -> Reply<()> {
        self.change_race(move |setup| {
            within(count, (1.0, MOST_BOTS.into()), "There can be", "riders")?;
            let last = &mut setup.last;
            if last.is_customized {
                last.plan.bots.truncate(count as usize);
                while last.plan.bots.len() < count as usize {
                    let one = last.preset.another(&last.plan);
                    last.plan.bots.push(one);
                }
            } else {
                let preset = last.preset;
                setup.make_anew(preset, count);
            }
            Ok(())
        })
    }

    /// Makes the riders and their attacks anew, so strong. What was changed by hand is lost.
    pub fn choose_race_level(&self, level: FieldLevel) -> Reply<()> {
        self.make_race(move |preset| Preset { level, ..preset })
    }

    /// Makes them anew, so lively. What was changed by hand is lost.
    pub fn choose_race_temper(&self, temper: Temper) -> Reply<()> {
        self.make_race(move |preset| Preset { temper, ..preset })
    }

    fn make_race(&self, choose: impl FnOnce(Preset) -> Preset + Send + 'static) -> Reply<()> {
        self.change_race(move |setup| {
            setup.make_anew(choose(setup.last.preset), setup.bots());
            Ok(())
        })
    }

    /// Has the same riders race with other events. Without it the race is the same one again,
    /// as far as the rider does the same.
    pub fn shuffle_race(&self) -> Reply<()> {
        self.change_race(|setup| {
            let last = &mut setup.last;
            last.plan.seed = last.plan.seed.wrapping_add(1);
            if !last.is_customized {
                setup.make_anew(setup.last.preset, setup.bots());
            }
            Ok(())
        })
    }

    /// Adds a rider, who can be changed then.
    pub fn add_race_bot(&self) -> Reply<()> {
        self.edit_race(|setup| {
            let last = &mut setup.last;
            if last.plan.bots.len() >= MOST_BOTS as usize {
                return Err(AppError::Conflict(format!(
                    "There are {MOST_BOTS} at most."
                )));
            }
            let one = last.preset.another(&last.plan);
            last.plan.bots.push(one);
            Ok(())
        })
    }

    /// Changes something about a rider.
    pub fn edit_race_bot(&self, bot_id: String, change: BotChange) -> Reply<()> {
        self.edit_race(move |setup| setup.edit_bot(&bot_id, change))
    }

    /// Takes a rider out, but not the last one.
    pub fn remove_race_bot(&self, bot_id: String) -> Reply<()> {
        self.edit_race(move |setup| {
            setup.bot(&bot_id)?;
            let bots = &mut setup.last.plan.bots;
            if bots.len() <= 1 {
                return Err(AppError::Conflict(LAST_ONE.to_owned()));
            }
            bots.retain(|bot| bot.name != bot_id);
            Ok(())
        })
    }

    /// Plans an attack for a rider, as one of his style makes it: near this place, or where
    /// there is room if none is given. The answer is where it went.
    pub fn add_race_attack(&self, bot_id: String, at_m: Option<f64>) -> Reply<RaceMark> {
        self.edit_race(move |setup| {
            let id = setup.add_attack(&bot_id, at_m)?;
            setup.placed(&id)
        })
    }

    /// Changes how long an attack lasts, or how hard it is.
    pub fn edit_race_attack(&self, attack_id: String, change: AttackChange) -> Reply<()> {
        self.edit_race(move |setup| setup.edit_attack(&attack_id, change))
    }

    /// Puts an attack near this place, in metres from the beginning of the course. The answer
    /// is where it went: to the foot of a climb close by, and never into the rows of the
    /// start or into the sprint.
    pub fn move_race_attack(&self, attack_id: String, at_m: f64) -> Reply<RaceMark> {
        self.edit_race(move |setup| {
            let start = setup.start_near(at_m)?;
            setup.attack(&attack_id)?.start = start;
            setup.placed(&attack_id)
        })
    }

    /// Takes an attack out.
    pub fn remove_race_attack(&self, attack_id: String) -> Reply<()> {
        self.edit_race(move |setup| {
            let (bot, index) = setup.attack_of(&attack_id)?;
            bot.orders.remove(index);
            Ok(())
        })
    }

    /// A change by hand. One that changes nothing leaves the race what it was.
    fn edit_race<T: Send + 'static>(
        &self,
        edit: impl FnOnce(&mut Setup) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        self.change_race(move |setup| {
            let before = setup.last.plan.clone();
            let answer = edit(setup)?;
            setup.last.is_customized |= setup.last.plan != before;
            Ok(answer)
        })
    }

    /// Changes the race that is prepared, and keeps it.
    fn change_race<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut Setup) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        self.submit(move |core| {
            let nothing = AppError::NotNow("No race is chosen.");
            let mut setup = Setup::now(core)?.ok_or(nothing)?;
            let answer = change(&mut setup)?;
            core.store
                .write(|writer| writer.set_last_race(setup.last.clone()))?;
            Ok(answer)
        })
    }
}
