//! Who rides on the trainer: stand-ins for a person, from the dullest to a sensible one.

use std::time::Duration;

use coach_core::physics::RidingParameters;
use coach_core::race::hold::Stance;
use coach_core::race::legs::Legs;
use coach_core::race::plan::Style;
use coach_core::race::race::{Race, RiderView};
use coach_core::race::result::RiderId;
use coach_core::units::{GradePercent, Watts};

use crate::field::{FTP, MASS};

/// How long his turns at the front are on average, in seconds: as long as those of the bots.
const TURN_S: u32 = 45;

/// How he rides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manner {
    /// Stands at the start.
    Absent,
    Constant(i16),
    /// 10 % up and down every half second, and nothing at all for a second in every forty.
    Noisy(i16),
    /// Steady, but for a minute at twice the power from this second on.
    Attacks(i16, u32),
    /// Does what a sensible rider does, with the legs of a steady bot of his FTP.
    Sensible,
    /// The same, but from a second on, and again after every so many, he gives only this power
    /// for so long.
    Breaks {
        from_s: u32,
        every_s: u32,
        for_s: u32,
        watts: i16,
    },
}

impl Manner {
    /// Whether he has one of his breaks in this second.
    pub fn is_in_a_break(self, second: u32) -> bool {
        match self {
            Self::Breaks {
                from_s,
                every_s,
                for_s,
                ..
            } => second
                .checked_sub(from_s)
                .is_some_and(|since| since % every_s < for_s),
            _ => false,
        }
    }
}

/// A person during one race.
pub struct Person {
    manner: Manner,
    legs: Legs,
    /// How long before the line he sprints, in seconds.
    sprint_s: f64,
    /// The speed of the last half a minute, in m/s.
    pace: f64,
    /// For how many seconds he has been at the front.
    leads_s: u32,
    /// How long his next turn there is.
    turn_s: u32,
    /// What he has made up his mind to give, in watts, and what he gives by now.
    wanted_w: f64,
    given_w: f64,
}

impl Person {
    /// `seed` is that of the race: he does not sprint from the same place every time.
    pub fn new(manner: Manner, seed: u32) -> Self {
        let traits = Style::Steady.traits();
        let (latest, earliest) = traits.sprint_s;
        let share = f64::from(seed.wrapping_mul(2_654_435_761) >> 16) / 65_536.0;
        Self {
            manner,
            legs: traits.legs(f64::from(FTP), MASS),
            sprint_s: latest + (earliest - latest) * share,
            pace: 0.0,
            leads_s: 0,
            turn_s: TURN_S,
            wanted_w: 0.0,
            given_w: 0.0,
        }
    }

    /// What is left of his legs: of the reserve, from 0 to 1, and of critical power, in watts.
    pub fn legs(&self) -> (f64, f64) {
        (self.legs.freshness(), self.legs.critical_power_w())
    }

    pub fn is_absent(&self) -> bool {
        self.manner == Manner::Absent
    }

    /// His power in this tenth of a second.
    pub fn power(&mut self, tenths: u32, race: &Race) -> Watts {
        let second = tenths / 10;
        Watts(match self.manner {
            Manner::Absent => 0,
            Manner::Constant(watts) => watts,
            Manner::Noisy(_) if second % 40 == 39 => 0,
            Manner::Noisy(watts) => (f64::from(watts) * uneven(tenths, 0.10)) as i16,
            Manner::Attacks(watts, at) if (at..at + 60).contains(&second) => 2 * watts,
            Manner::Attacks(watts, _) => watts,
            Manner::Breaks { watts, .. } if self.manner.is_in_a_break(second) => {
                self.given_w = f64::from(watts);
                self.legs.ride(self.given_w, Duration::from_millis(100)).0
            }
            Manner::Sensible | Manner::Breaks { .. } => return self.sensible(tenths, race),
        })
    }

    /// He looks up once a second, and his legs follow within another one. He knows what the
    /// screen tells him: the wheel ahead, its gap and what it takes, and how far it is.
    fn sensible(&mut self, tenths: u32, race: &Race) -> Watts {
        if tenths.is_multiple_of(10) {
            self.wanted_w = self.decide(race);
        }
        self.given_w += (self.wanted_w - self.given_w) * 0.15;
        let power = self.given_w * uneven(tenths, 0.05);
        self.legs.ride(power, Duration::from_millis(100))
    }

    fn decide(&mut self, race: &Race) -> f64 {
        let ftp_w = f64::from(FTP);
        let me = race.human();
        let riders = race.riders();
        let mine = riders.iter().find(|v| v.ranked.rider == RiderId::Human);
        let Some(mine) = mine.filter(|mine| mine.ranked.time_s.is_none()) else {
            return 0.5 * ftp_w;
        };
        self.pace += (mine.speed - self.pace) / 30.0;
        let left_s = (race.finish_m() - mine.place.along_m) / mine.speed.max(3.0);
        let left = Duration::from_secs_f64(left_s.max(0.5));
        // He goes when the others go, if he has not gone before.
        let is_passed = riders.iter().any(|view| {
            view.speed > mine.speed + 1.5 && (view.place.along_m - mine.place.along_m).abs() < 10.0
        });
        if left_s < self.sprint_s || (left_s < 25.0 && is_passed) {
            self.sprint_s = self.sprint_s.max(left_s + 1.0);
            return self.legs.most(left);
        }
        // What he is ready to give: all of it near the end, else as much as he can afford.
        let most = if left_s < 40.0 {
            self.legs.most(left)
        } else if self.legs.freshness() > 0.35 {
            self.legs.most(Duration::from_secs(45)).min(1.5 * ftp_w)
        } else if self.legs.freshness() > 0.15 {
            self.legs.most(Duration::from_secs(240))
        } else {
            self.legs.critical_power_w()
        };
        let is_at_the_front = me.wheel.is_none() && me.stance == Stance::Free;
        // Nobody likes to lead the others to the line.
        let turn_s = if left_s < 75.0 { 6 } else { self.turn_s };
        if is_at_the_front {
            self.leads_s += 1;
        } else if self.leads_s > 0 {
            // The next one is another length, as those of the bots are.
            let share = f64::from((self.leads_s + self.turn_s).wrapping_mul(2_654_435_761) >> 16);
            self.turn_s = (f64::from(TURN_S) * (0.3 + 1.4 * share / 65_536.0)) as u32;
            self.leads_s = 0;
        }
        if me.stance == Stance::FallingBack
            && let Some(wanted) = back_to_the_end(mine, &riders, me.gradient)
        {
            return wanted.min(most);
        }
        match me.wheel {
            // What it takes, and more to close a gap.
            Some(wheel) if me.stance != Stance::Passing => {
                (wheel.power_w * 1.01 + 30.0 * (wheel.gap_m - 1.0).clamp(0.0, 8.0)).min(most)
            }
            // At the front his turn, and then he eases off; alone he goes on.
            // The app sees that he is done when he gives clearly less than he did.
            _ if self.leads_s > turn_s && mine.gap_m < 1.0 => 0.65 * self.given_w.max(0.5 * ftp_w),
            // As fast as it has gone so far, if that is not too hard.
            _ => {
                let parameters = RidingParameters::default();
                let keeps_up = parameters.power_at(self.pace, me.gradient, 0.0, 0.0);
                keeps_up.clamp(0.8 * ftp_w, 1.35 * ftp_w).min(most)
            }
        }
    }
}

/// What brings him beside a bunch to its end, and there up to its speed again: a little
/// slower than its last rider, the less so the nearer he is.
fn back_to_the_end(mine: &RiderView, riders: &[RiderView], gradient: GradePercent) -> Option<f64> {
    let others = riders
        .iter()
        .filter(|view| view.group == mine.group && view.ranked.rider != RiderId::Human);
    let last = others.min_by(|a, b| a.place.along_m.total_cmp(&b.place.along_m))?;
    let to_go = mine.place.along_m - last.place.along_m + 2.5;
    let slower = (0.25 * to_go.max(0.0)).sqrt().clamp(0.2, 0.7);
    let gain = 0.4 * (last.speed - slower - mine.speed);
    let parameters = RidingParameters::default();
    let power = parameters.power_at(mine.speed, gradient, 0.0, gain);
    Some(power.max(0.0))
}

/// So much up and down, and another number every half second. Any will do that are not
/// regular.
fn uneven(tenths: u32, share: f64) -> f64 {
    let hash = (tenths / 5).wrapping_mul(2_654_435_761) >> 16;
    1.0 + share * (f64::from(hash % 1000) / 500.0 - 1.0)
}
