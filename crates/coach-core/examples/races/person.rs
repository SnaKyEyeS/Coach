//! Who rides on the trainer: stand-ins for a person, from the dullest to a sensible one.

use std::time::Duration;

use coach_core::race::hold::Stance;
use coach_core::race::legs::Legs;
use coach_core::race::plan::Style;
use coach_core::race::race::Race;
use coach_core::race::result::RiderId;
use coach_core::units::Watts;

use crate::field::FTP;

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
}

/// A person during one race.
pub struct Person {
    manner: Manner,
    legs: Legs,
    /// How long before the line he sprints, in seconds.
    sprint_s: f64,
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
            legs: traits.legs(f64::from(FTP)),
            sprint_s: latest + (earliest - latest) * share,
            wanted_w: 0.0,
            given_w: 0.0,
        }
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
            Manner::Sensible => return self.sensible(tenths, race),
        })
    }

    /// He looks up once a second, and his legs follow within another one. He knows what the
    /// screen tells him: the wheel ahead, its gap and what it takes, and how far it is.
    fn sensible(&mut self, tenths: u32, race: &Race) -> Watts {
        if tenths % 10 == 0 {
            self.wanted_w = self.decide(race);
        }
        self.given_w += (self.wanted_w - self.given_w) * 0.15;
        let power = self.given_w * uneven(tenths, 0.05);
        self.legs.ride(power, Duration::from_millis(100))
    }

    fn decide(&self, race: &Race) -> f64 {
        let ftp_w = f64::from(FTP);
        let me = race.human();
        let riders = race.riders();
        let mine = riders.iter().find(|v| v.ranked.rider == RiderId::Human);
        let Some(mine) = mine.filter(|mine| mine.ranked.time_s.is_none()) else {
            return 0.5 * ftp_w;
        };
        let left_s = (race.finish_m() - mine.place.along_m) / mine.speed.max(3.0);
        let left = Duration::from_secs_f64(left_s.max(0.5));
        if left_s < self.sprint_s {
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
        match me.wheel {
            // A little too much is what the brakes are for; and he closes a gap.
            Some(wheel) if me.stance != Stance::Passing => {
                (wheel.power_w * 1.05 + 30.0 * (wheel.gap_m - 1.0).clamp(0.0, 8.0)).min(most)
            }
            // At the front, or alone: his turn, but no more than others do.
            _ => (0.85 * ftp_w).min(most),
        }
    }
}

/// So much up and down, and another number every half second. Any will do that are not
/// regular.
fn uneven(tenths: u32, share: f64) -> f64 {
    let hash = (tenths / 5).wrapping_mul(2_654_435_761) >> 16;
    1.0 + share * (f64::from(hash % 1000) / 500.0 - 1.0)
}
