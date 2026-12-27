//! Changing the race that is prepared. Each change is kept at once; those of the riders and
//! their attacks make the race one that was changed by hand.

use coach_core::model::{KeptBot, LONGEST_BOT_NAME, MOST_ATTACKS, NEUTRAL_M, is_name, seen_name};
use coach_core::race::laps::Laps;
use coach_core::race::plan::{
    Attack, AttackStart, DURATION_S, MASS_KG, MOST_BOTS, RIDER_FTP_PERCENT, STRENGTH_PERCENT, Style,
};
use coach_core::race::presets::{FieldLevel, MOST_LAPS, Preset, Temper, attack};
use coach_core::race::room::Room;
use serde::{Deserialize, Serialize};

use super::{RaceMark, Road, Setup, view};
use crate::app::App;
use crate::error::{AppError, Result};
use crate::reply::Reply;

/// Said to whoever takes the last rider out.
pub(super) const LAST_ONE: &str = "Somebody has to be there to race against.";
/// Said to whoever plans more attacks for a rider than [`MOST_ATTACKS`].
pub(super) const ENOUGH: &str = "A rider can have five attacks at most.";
/// Said to whoever adds a rider to as many as there can be.
pub(super) const FULL: &str = "There can be 20 riders at most.";
/// Where a new attack is put if no climb is free, as shares of the race, the best first.
const PLACES: [f64; 6] = [0.83, 0.72, 0.6, 0.45, 0.3, 0.15];
/// The FTP by which the reach of an attack is judged as long as the rider has none, in watts.
const USUAL_FTP_W: f64 = 200.0;
/// Attacks closer together than this share of the race are at the same place.
const SAME_PLACE: f64 = 0.02;

/// What is changed about a rider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotChange {
    /// His name. Nobody else has the same: that is how the riders are told apart by who reads.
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

/// The attacks of a rider but for this one.
fn others(bot: &KeptBot, id: &str) -> Vec<Attack> {
    let others = bot.attacks.iter().filter(|kept| kept.id != id);
    others.map(|kept| kept.attack).collect()
}

impl Setup {
    fn bot(&mut self, id: &str) -> Result<&mut KeptBot> {
        let mut bots = self.last.bots.iter_mut();
        bots.find(|bot| bot.id == id).ok_or_else(|| gone("rider"))
    }

    /// An attack and its rider.
    fn attack(&self, id: &str) -> Result<(&KeptBot, Attack)> {
        let mut found = self.last.bots.iter().filter_map(|bot| {
            let kept = bot.attacks.iter().find(|kept| kept.id == id)?;
            Some((bot, kept.attack))
        });
        found.next().ok_or_else(|| gone("attack"))
    }

    /// Puts another one in its place.
    fn set_attack(&mut self, id: &str, attack: Attack) {
        let attacks = self.last.bots.iter_mut().flat_map(|bot| &mut bot.attacks);
        for kept in attacks.filter(|kept| kept.id == id) {
            kept.attack = attack;
        }
    }

    /// Puts an attack near this place.
    fn move_attack(&mut self, id: &str, at_m: f64) -> Result<()> {
        let (bot, attack) = self.attack(id)?;
        let start = self.start_for(bot, &attack, &others(bot, id), Some(at_m))?;
        self.set_attack(id, Attack { start, ..attack });
        Ok(())
    }

    /// Why nothing can be changed by hand; none if it can. A change by hand keeps the attacks
    /// as they are, and without a road there are none to be seen.
    pub(super) fn no_hand(&self) -> Option<String> {
        let why = self.road.as_ref().err()?;
        Some(format!(
            "Riders and attacks can only be changed on a road that can be read. {why}"
        ))
    }

    /// The laps on which an attack can be planned, or why none can.
    fn open_laps(&self) -> std::result::Result<&Laps, String> {
        let laps = self.road.as_ref().map(|road| &road.laps);
        let laps = laps.map_err(Clone::clone)?;
        if laps.open_road(self.riders()).is_some() {
            Ok(laps)
        } else {
            Err("This race is too short for an attack.".to_owned())
        }
    }

    /// Why nobody can be given an attack on this road; none if one can.
    pub(super) fn no_attack(&self) -> Option<String> {
        self.open_laps().err()
    }

    /// The road with this rider on it, to see how far his attacks reach. Without an FTP to go
    /// by he has a usual one: the race cannot start without it.
    fn room(&self, bot: &KeptBot) -> Result<Room<'_>> {
        let Road { course, laps } = self
            .road
            .as_ref()
            .map_err(|why| AppError::Conflict(why.clone()))?;
        let ftp_w = self.ground.ftp.map_or(USUAL_FTP_W, |ftp| ftp.as_f64());
        let mass_kg = bot.mass_kg.unwrap_or_else(|| self.ground.mass_kg());
        Ok(Room {
            course,
            laps,
            rider: self.ground.riding.with_rider(mass_kg),
            ftp_w: ftp_w * bot.level_percent / 100.0,
        })
    }

    /// The start that is meant by a place on the profile, or the best one there is if none is
    /// given, for an attack of this rider: the nearest from which it overlaps none of his
    /// others.
    fn start_for(
        &self,
        bot: &KeptBot,
        attack: &Attack,
        others: &[Attack],
        at_m: Option<f64>,
    ) -> Result<AttackStart> {
        let laps = self.open_laps().map_err(AppError::Conflict)?;
        let at_m = at_m.unwrap_or_else(|| self.free_place(laps));
        let start = self.room(bot)?.nearest(at_m, attack, others, self.riders());
        start.ok_or_else(|| {
            AppError::Conflict(format!(
                "There is no room for it beside the other attacks of {}.",
                bot.name
            ))
        })
    }

    /// Where a new attack goes if nobody says where: to the last climb at which there is none
    /// yet, else to the end of the race, or before that where there is room.
    fn free_place(&self, laps: &Laps) -> f64 {
        let finish = laps.finish_m();
        let attacks = self.last.bots.iter().flat_map(|bot| &bot.attacks);
        let taken: Vec<f64> = attacks
            .filter_map(|kept| laps.place(kept.attack.start).ok())
            .collect();
        let is_free = |at: &f64| {
            taken
                .iter()
                .all(|other| (other - at).abs() > finish * SAME_PLACE)
        };
        let open = laps.open_road(self.riders()).unwrap_or_default();
        let feet: Vec<f64> = laps.feet().map(|foot| foot.at_m).collect();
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
                if !(1..=LONGEST_BOT_NAME).contains(&length) {
                    return Err(AppError::Invalid(format!(
                        "A name has 1 to {LONGEST_BOT_NAME} characters, not {length}."
                    )));
                }
                if !is_name(name) {
                    return Err(AppError::Invalid(
                        "A name needs something to be seen, and no control characters.".to_owned(),
                    ));
                }
                let same = |other: &KeptBot| seen_name(&other.name) == seen_name(name);
                let mut others = self.last.bots.iter().filter(|other| other.id != id);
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
                self.bot(id)?.level_percent = percent.into();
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
        let (bot, before) = self.attack(id)?;
        let mut attack = before;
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
        let others = others(bot, id);
        // Two that already do, since the road is another one, can still be changed.
        let room = self.room(bot)?;
        if room.is_free(&before, &others) && !room.is_free(&attack, &others) {
            return Err(AppError::Conflict(format!(
                "It would reach into another attack of {}.",
                bot.name
            )));
        }
        self.set_attack(id, attack);
        Ok(())
    }

    fn add_attack(&mut self, id: &str, at_m: Option<f64>) -> Result<String> {
        let bot = self.last.bots.iter().find(|bot| bot.id == id);
        let bot = bot.ok_or_else(|| gone("rider"))?;
        if bot.attacks.len() >= MOST_ATTACKS {
            return Err(AppError::Conflict(ENOUGH.to_owned()));
        }
        // Its start is still to be found.
        let wanted = attack(bot.style, AttackStart::DistanceM(0.0));
        let start = self.start_for(bot, &wanted, &others(bot, ""), at_m)?;
        let added = self.last.add_attack(id, start);
        added.ok_or_else(|| gone("rider"))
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
            let road = setup.road.as_ref();
            let road = road.map_err(|why| AppError::Conflict(why.clone()))?;
            if !road.is_loop() {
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

    /// Has the field roll out for so many metres behind a lead car before the race: one of those that
    /// are offered, 0 for none.
    pub fn set_race_roll_out(&self, metres: u32) -> Reply<()> {
        self.change_race(move |setup| {
            if !NEUTRAL_M.contains(&metres) {
                return Err(AppError::Invalid(format!(
                    "A neutral roll-out has none, 250, 500, 1000 or 2000 m, not {metres}."
                )));
            }
            setup.set_roll_out(metres);
            Ok(())
        })
    }

    /// Has so many riders take part besides the rider. A race that was changed by hand keeps
    /// those it has: others join them, or the last ones go.
    pub fn set_race_bots(&self, count: u32) -> Reply<()> {
        self.change_race(move |setup| {
            within(count, (1.0, MOST_BOTS.into()), "There can be", "riders")?;
            if setup.last.is_customized {
                setup.last.bots.truncate(count as usize);
                while setup.last.bots.len() < count as usize && setup.last.add_bot() {}
            } else {
                setup.make_anew(setup.last.preset, count);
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
            let bots = setup.last.bots.len() as u32;
            setup.make_anew(choose(setup.last.preset), bots);
            Ok(())
        })
    }

    /// Has the same riders race with other events. Without it the race is the same one again,
    /// as far as the rider does the same.
    pub fn shuffle_race(&self) -> Reply<()> {
        self.change_race(|setup| {
            let laps = setup.laps().cloned();
            setup.last.shuffle(laps.as_ref());
            Ok(())
        })
    }

    /// Adds a rider, who can be changed then.
    pub fn add_race_bot(&self) -> Reply<()> {
        self.edit_race(|setup| {
            if setup.last.add_bot() {
                Ok(())
            } else {
                Err(AppError::Conflict(FULL.to_owned()))
            }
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
            let bots = &mut setup.last.bots;
            if bots.len() <= 1 {
                return Err(AppError::Conflict(LAST_ONE.to_owned()));
            }
            bots.retain(|bot| bot.id != bot_id);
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
    /// is where it went: to the foot of a climb close by, never into the rows of the start or
    /// into the sprint, and beside his other attacks if it would overlap one.
    pub fn move_race_attack(&self, attack_id: String, at_m: f64) -> Reply<RaceMark> {
        self.edit_race(move |setup| {
            setup.move_attack(&attack_id, at_m)?;
            setup.placed(&attack_id)
        })
    }

    /// Takes an attack out.
    pub fn remove_race_attack(&self, attack_id: String) -> Reply<()> {
        self.edit_race(move |setup| {
            setup.attack(&attack_id)?;
            for bot in &mut setup.last.bots {
                bot.attacks.retain(|kept| kept.id != attack_id);
            }
            Ok(())
        })
    }

    /// A change by hand, on a road that can be read. One that changes nothing leaves the race
    /// what it was.
    fn edit_race<T: Send + 'static>(
        &self,
        edit: impl FnOnce(&mut Setup) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        self.change_race(move |setup| {
            if let Some(why) = setup.no_hand() {
                return Err(AppError::Conflict(why));
            }
            let before = setup.last.bots.clone();
            let answer = edit(setup)?;
            setup.last.is_customized |= setup.last.bots != before;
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
