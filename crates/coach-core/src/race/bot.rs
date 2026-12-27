//! A bot: from what it sees to the power and the line that it wants.
//!
//! It does so at two rates. About once a second it makes up its mind what it is up to
//! ([`mind`]): that is its [`Intent`]. At every step it does what that takes, in watts,
//! brakes and a line across the road; this is what is here.
//!
//! What it knows is what a rider knows: where the others are and how fast, the road, and
//! its own legs. How it judges them is in [`judgement`]. It does not know which of the others is a person, and nothing in here asks
//! for the style: the [`Traits`] are numbers.

mod company;
mod judgement;
mod mind;

use core::time::Duration;

use serde::{Deserialize, Serialize};

pub(super) use judgement::BESIDE_THE_BUNCH;
use judgement::{
    ALL_OUT, ANSWERING, COMING_THROUGH, EASY_GAP, EMPTY, FALLING_BACK, FINALE, HALF_A_WHEEL,
    LOOKING_AFTER, NO_HURRY, RISING, ROLLING_OUT, START_S, TAKING_OVER, TIRED, TOO_SLOW,
};

use super::chance::Chance;
use super::drive::{Drive, Rolling, reach};
use super::lane::{Lane, is_out_of_the_way};
use super::legs::Legs;
use super::plan::Style;
use super::race::STEP_S;
use super::resolve::{ResolvedAttack, ResolvedBot};
use super::road::{Road, by_gradient};
use super::roll_out::Line;
use super::shelter::BICYCLE_LENGTH;
use super::sight::{Seen, Sight};
use super::style::Traits;

/// What everything a bot decides on is taken from: the state at the start of a step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Moment<'a> {
    pub(super) sight: Sight<'a>,
    pub(super) road: &'a Road,
    pub(super) rolling: Rolling<'a>,
    /// Since the start of the race: 0 until the flag drops.
    pub(super) now_s: f64,
    /// The line behind the lead car, while it is neutral: nobody races then.
    pub(super) car: Option<Line>,
}

/// What a rider wants to do in a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Wish {
    pub(super) drive: Drive,
    pub(super) line_m: f64,
}

/// What a bot is up to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Intent {
    /// To ride with the others: on a wheel if it has one, else at the front or alone.
    Ride,
    /// To take its turn in the wind, past the others.
    ComeThrough { until_s: f64, file_m: f64 },
    /// To get back into the shelter after a turn in the wind.
    FallBack,
    /// To get away.
    Attack {
        power_w: f64,
        until_s: f64,
        is_ordered: bool,
    },
    /// To stay away, alone.
    Away,
    /// To get to the wheel of one who attacks.
    Answer { rider: usize, until_s: f64 },
    /// To give all that is left up to the line.
    Sprint,
    /// Nothing more: it has finished.
    Home,
}

/// One bot, as it is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bot {
    style: Style,
    ftp_w: f64,
    legs: Legs,
    chance: Chance,
    /// Its orders to attack that are still to come, the next one last.
    orders: Vec<ResolvedAttack>,
    /// How long before the line it will sprint, in seconds.
    sprint_s: f64,
    /// The gap that it keeps behind a wheel, in metres.
    gap_m: f64,
    intent: Intent,
    /// The wheel it sits on, or is on its way to.
    wheel: Option<usize>,
    /// The line it is on its way to.
    line_m: f64,
    /// The one of the two lines of a bunch that it takes at the front.
    file_m: f64,
    /// Who leads its group, and since when.
    leader: Option<usize>,
    leader_since_s: f64,
    /// The power it wanted in the last step, in watts.
    given_w: f64,
    /// The power it sets when it is in the wind, on the level, in watts.
    tempo_w: f64,
    /// How fast it would be by itself in the wind on this gradient, in m/s.
    alone_mps: f64,
    /// How much more it would do at the front than those who are there, on average over the
    /// last minutes: 0.1 is 10 % more power.
    strength: f64,
    /// Since when it has its turn in the wind, and until when that lasts.
    turn_since_s: Option<f64>,
    turn_until_s: Option<f64>,
    /// Attacks that it has let go: whose, and until when that holds.
    let_go: Vec<(usize, f64)>,
}

impl Bot {
    pub(super) fn new(bot: &ResolvedBot, mut chance: Chance, line_m: f64) -> Self {
        let traits = bot.style.traits();
        let mut orders = bot.attacks.clone();
        orders.reverse();
        Self {
            style: bot.style,
            ftp_w: bot.ftp_w,
            legs: traits.legs(bot.ftp_w, bot.mass_kg),
            orders,
            sprint_s: chance.between(traits.sprint_s.0, traits.sprint_s.1),
            gap_m: chance.between(0.5, 0.9),
            chance,
            intent: Intent::Ride,
            wheel: None,
            line_m,
            file_m: line_m,
            leader: None,
            leader_since_s: 0.0,
            given_w: 0.0,
            tempo_w: bot.ftp_w,
            alone_mps: 0.0,
            strength: 0.0,
            turn_since_s: None,
            turn_until_s: None,
            let_go: Vec::new(),
        }
    }

    /// Whether this may be a bot among so many riders `now_s` seconds into a race of so many
    /// metres: as it is read from a file.
    pub(super) fn is_sound(&self, riders: usize, lane: Lane, finish_m: f64, now_s: f64) -> bool {
        // Nothing that a bot has in mind is further away than this, in seconds.
        const LONGEST: f64 = 3700.0;
        let is_time = |seconds: f64| (0.0..=now_s + LONGEST).contains(&seconds);
        let is_past = |seconds: f64| (0.0..=now_s).contains(&seconds);
        let is_rider = |index: usize| index < riders;
        let is_line = |metres: f64| lane.has(metres);
        let is_power = |watts: f64| (0.0..=1e5).contains(&watts);
        let is_intent = match self.intent {
            Intent::ComeThrough { until_s, file_m } => is_time(until_s) && is_line(file_m),
            Intent::Attack {
                power_w, until_s, ..
            } => is_power(power_w) && is_time(until_s),
            Intent::Answer { rider, until_s } => is_rider(rider) && is_time(until_s),
            Intent::Ride | Intent::FallBack | Intent::Away | Intent::Sprint | Intent::Home => true,
        };
        let is_order = |order: &ResolvedAttack| {
            (0.0..=finish_m).contains(&order.start_m) && is_power(order.power_w)
        };
        let traits = self.traits();
        is_intent
            && self.ftp_w > 0.0
            && self.legs.is_sound()
            && self.legs.are_those_of(&traits.legs(self.ftp_w, f64::NAN))
            && self.orders.iter().all(is_order)
            && (traits.sprint_s.0..=traits.sprint_s.1).contains(&self.sprint_s)
            && (0.0..=2.0).contains(&self.gap_m)
            && self.wheel.is_none_or(is_rider)
            && self.leader.is_none_or(is_rider)
            && is_line(self.line_m)
            && is_line(self.file_m)
            && is_past(self.leader_since_s)
            && is_power(self.given_w)
            && is_power(self.tempo_w)
            && (0.0..=100.0).contains(&self.alone_mps)
            && (-1.0..=1.0).contains(&self.strength)
            && self.turn_since_s.is_none_or(is_past)
            && self.turn_until_s.is_none_or(is_time)
            && self
                .let_go
                .iter()
                .all(|(rider, until_s)| is_rider(*rider) && is_time(*until_s))
    }

    fn traits(&self) -> &'static Traits {
        self.style.traits()
    }

    pub(super) fn legs_mut(&mut self) -> &mut Legs {
        &mut self.legs
    }

    /// Whoever is slower than this and does not get faster holds it up, in m/s. At the start and
    /// before it everybody is slow, and only who does not ride at all holds anybody up.
    pub(super) fn slowest_mps(&self, now_s: f64) -> f64 {
        if now_s < START_S / 2.0 {
            0.0
        } else {
            TOO_SLOW * self.alone_mps
        }
    }

    /// Whether the others see it go back through the bunch.
    pub(super) fn falls_back(&self) -> bool {
        self.intent == Intent::FallBack
    }

    /// Whether the others see it go past them to the front.
    pub(super) fn comes_through(&self) -> bool {
        matches!(self.intent, Intent::ComeThrough { .. })
    }

    /// Whether the others see it attack.
    pub(super) fn attacks(&self) -> bool {
        matches!(self.intent, Intent::Attack { .. })
    }

    /// What it wants to do in this step.
    pub(super) fn act(&mut self, at: &Moment<'_>) -> Wish {
        let sight = &at.sight;
        let speed = at.rolling.speed;
        let wanted = match self.intent {
            // The car waits, and so does everybody, where he is.
            Intent::Ride if at.car.is_some_and(|car| car.waits()) => Wish {
                drive: at.rolling.gain(reach(speed, 0.0)).without_pedals(),
                line_m: sight.mine().place.aside_m,
            },
            Intent::Ride => match self.seen(at, self.wheel) {
                Some(wheel) => self.sit_on(at, wheel, 2.0, self.willing(at)),
                None => match &at.car {
                    Some(car) => self.behind_the_car(at, car),
                    None => self.lead(at),
                },
            },
            Intent::FallBack => match self.seen(at, self.wheel) {
                Some(wheel) => self.sit_on(at, wheel, 1.0, self.willing(at)),
                None => self.fall_back(at),
            },
            Intent::Answer { rider, .. } => match self.seen(at, Some(rider)) {
                Some(other) => {
                    let most = self.legs.most(Duration::from_secs(20));
                    self.sit_on(at, other, 3.5, most.min(ANSWERING * self.ftp_w))
                }
                None => self.lead(at),
            },
            Intent::ComeThrough { .. } => {
                let bunch = sight.leader().map_or(speed, |(_, leader)| leader.speed);
                let gain = reach(speed, bunch + COMING_THROUGH);
                let most = self.legs.most(Duration::from_secs(120));
                Wish {
                    drive: at
                        .rolling
                        .gain(gain)
                        .at_most(most.min(NO_HURRY * self.ftp_w)),
                    line_m: sight.open_line(speed + COMING_THROUGH, self.line_m),
                }
            }
            Intent::Attack { power_w, .. } => Wish {
                drive: Drive::power(power_w),
                line_m: sight.open_line(speed + 1.0, self.line_m),
            },
            Intent::Away => Wish {
                drive: Drive::power(self.alone_to_the_line(at)),
                line_m: self.file_m,
            },
            Intent::Sprint => Wish {
                drive: Drive::power(self.legs.most(self.up_to_the_line(at))),
                line_m: sight.open_line(speed + 1.0, self.line_m),
            },
            Intent::Home => Wish {
                drive: Drive::power(ROLLING_OUT * self.ftp_w),
                line_m: sight.mine().place.aside_m,
            },
        };
        // Round one who holds it up, whatever else it is up to, and not back into his line
        // before it is past him.
        let aside = sight.mine().place.aside_m;
        let faster = speed.max(self.alone_mps);
        let is_held_up = sight.is_held_up(aside)
            || sight.is_held_up(wanted.line_m)
            || sight.cuts_across(wanted.line_m, faster);
        let line_m = if is_held_up {
            sight.open_line(faster, self.line_m)
        } else {
            wanted.line_m
        };
        self.line_m = line_m;
        let drive = match sight.in_the_way(aside) {
            Some((_, other)) => {
                let slower = at.rolling.gain(sight.wheel(other).keep_off(speed));
                wanted.drive.or_slower(slower)
            }
            None => wanted.drive,
        };
        // Nobody gives all he has from one moment to the next.
        let drive = drive.at_most(self.given_w + RISING * self.ftp_w * STEP_S);
        self.given_w = drive.power_w;
        Wish { drive, line_m }
    }

    fn seen<'a>(&self, at: &Moment<'a>, rider: Option<usize>) -> Option<&'a Seen> {
        at.sight.riders.get(rider?)
    }

    /// How long it still takes to the line at this speed.
    fn up_to_the_line(&self, at: &Moment<'_>) -> Duration {
        let left = at.road.finish_m() - at.sight.mine().place.along_m;
        let seconds = (left / at.rolling.speed.max(3.0)).clamp(0.5, 600.0);
        // Not a number only if the finish is none.
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    }

    /// To a wheel, and on it.
    fn sit_on(&self, at: &Moment<'_>, wheel: &Seen, closing: f64, most_w: f64) -> Wish {
        let sight = &at.sight;
        let speed = at.rolling.speed;
        let gain = sight.wheel(wheel).follow(speed, self.gap_m, closing);
        let is_between = |line: f64| {
            let nearest = sight.in_the_way(line);
            nearest.is_some_and(|(_, other)| sight.ahead(other) < sight.ahead(wheel) - 0.1)
        };
        let line_m = if is_between(wheel.place.aside_m) || is_between(sight.mine().place.aside_m) {
            sight.open_line(speed + 0.5, self.line_m)
        } else {
            wheel.place.aside_m
        };
        Wish {
            drive: at.rolling.gain(gain).at_most(most_w),
            line_m,
        }
    }

    /// Without a wheel while it is neutral: at the front, right behind the line.
    fn behind_the_car(&self, at: &Moment<'_>, car: &Line) -> Wish {
        let along_m = at.sight.mine().place.along_m;
        let gain = car.follow(along_m, at.rolling.speed);
        Wish {
            drive: at.rolling.gain(gain).at_most(self.willing(at)),
            line_m: self.file_m,
        }
    }

    /// In the wind: alone, at the front, or beside the one who is.
    fn lead(&self, at: &Moment<'_>) -> Wish {
        match at.sight.leader() {
            Some((_, leader)) => {
                let level = HALF_A_WHEEL - BICYCLE_LENGTH;
                let gain = at.sight.wheel(leader).follow(at.rolling.speed, level, 2.0);
                Wish {
                    drive: at.rolling.gain(gain).at_most(self.willing(at)),
                    line_m: at.sight.file(Some(leader)),
                }
            }
            None => {
                let drive = Drive::power(self.in_the_wind(at));
                let drive = match self.brought_along(at) {
                    Some((behind, gap)) => {
                        let wanted = behind.speed + LOOKING_AFTER * (EASY_GAP - gap);
                        let gain = reach(at.rolling.speed, wanted);
                        drive.or_slower(at.rolling.gain(gain).without_brakes())
                    }
                    None => drive,
                };
                Wish {
                    drive,
                    line_m: self.file_m,
                }
            }
        }
    }

    /// The next one behind and his gap, if he may lose the wheel of this bot, which has just
    /// come to the front: whoever takes over does not ride away from those he works for.
    fn brought_along<'a>(&self, at: &Moment<'a>) -> Option<(&'a Seen, f64)> {
        let is_new = self
            .turn_since_s
            .is_some_and(|since_s| at.now_s < since_s + TAKING_OVER);
        let next = at.sight.next_behind().filter(|_| is_new)?;
        let gap = -at.sight.ahead(next) - BICYCLE_LENGTH;
        (EASY_GAP..8.0).contains(&gap).then_some((next, gap))
    }

    /// Aside, and then slower than the bunch until it has passed.
    fn fall_back(&self, at: &Moment<'_>) -> Wish {
        let sight = &at.sight;
        let aside = sight.mine().place.aside_m;
        let most = self.in_the_wind(at);
        // Slower than whoever rides freely, and not than one who is held up, perhaps by himself.
        let drive = match sight.fastest().filter(|_| is_out_of_the_way(aside)) {
            Some(bunch) => {
                let gain = reach(at.rolling.speed, (bunch - FALLING_BACK).max(1.0));
                at.rolling.gain(gain).at_most(most)
            }
            None => Drive::power(most),
        };
        Wish {
            drive,
            line_m: sight.lane.beside_the_bunch(aside),
        }
    }

    /// The power in the wind on this gradient.
    fn in_the_wind(&self, at: &Moment<'_>) -> f64 {
        let wanted = self.tempo_w * by_gradient(at.rolling.gradient);
        // The last part of the reserve is not for this: the less there is, the nearer to what
        // spends nothing.
        let easy = wanted.min(0.97 * self.legs.critical_power_w());
        let hard = wanted.min(self.legs.most(Duration::from_secs(120)));
        let share = ((self.legs.freshness() - EMPTY) / (TIRED - EMPTY)).clamp(0.0, 1.0);
        easy + (hard - easy).max(0.0) * share
    }

    /// The same for one who is away alone: near the line all he has, evenly.
    fn alone_to_the_line(&self, at: &Moment<'_>) -> f64 {
        let left = self.up_to_the_line(at);
        let steady = self.in_the_wind(at);
        if left < ALL_OUT {
            steady.max(self.legs.most(left))
        } else {
            steady
        }
    }

    /// The most that it is willing to give to stay on a wheel.
    fn willing(&self, at: &Moment<'_>) -> f64 {
        let freshness = self.legs.freshness();
        let left = self.up_to_the_line(at);
        if left < FINALE {
            // There is nothing to keep it for.
            self.legs.most(left)
        } else if freshness > TIRED {
            let most = self.legs.most(Duration::from_secs(45));
            most.min(self.traits().stays.at(at.rolling.gradient) * self.ftp_w)
        } else if freshness > EMPTY {
            self.legs.most(Duration::from_secs(240))
        } else {
            self.legs.critical_power_w()
        }
    }
}
