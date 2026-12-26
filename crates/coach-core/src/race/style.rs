//! How the five kinds of bot differ: one table of numbers, and no code of their own.
//!
//! What the legs give is around the usual charts of best powers; how a style behaves is
//! judgement, tuned with `examples/races.rs` until the races came out as real ones do.
//! None of it was measured on anybody.

use super::legs::Legs;
use super::plan::Style;
use super::reserve::{BestPowers, Reserve};
use super::road::CLIMB;
use crate::units::GradePercent;

/// A style in numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Traits {
    /// Best power over 5 s, 1 min and 5 min, as a multiple of FTP.
    pub best: [f64; 3],
    /// Critical power as a multiple of FTP.
    pub critical_power: f64,
    /// The reserve, W′: so many joules for every watt of FTP. 64 is 16 kJ at 250 W.
    pub reserve_s: f64,
    /// How willingly it works in the wind, from 0 to 1: how long its turns at the front
    /// are, and how much it does to catch those ahead.
    pub work: f64,
    /// The pace it sets on a climb, as a multiple of what it would hold otherwise.
    pub uphill: f64,
    /// The most that it gives to stay on a wheel, as a multiple of FTP, as long as the finish
    /// is far. On a climb this is what makes a sprinter ride his own tempo.
    pub stays: ByRoad,
    /// How likely it goes along when somebody attacks: on the flat, and on a climb.
    pub answers: ByRoad,
    /// How often it would attack in a race that is all flat, and in one that is all climb.
    pub attacks: ByRoad,
    /// How much more often it does so at the end of the race than at the start.
    pub attacks_late: f64,
    /// How hard its own attacks are, as a multiple of FTP.
    pub attack_power: f64,
    /// How long its own attacks last, in seconds.
    pub attack_s: f64,
    /// How long before the line its sprint starts, in seconds: at the earliest and at the
    /// latest.
    pub sprint_s: (f64, f64),
}

/// A number for the flat and one for a climb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByRoad {
    /// On the flat, and downhill.
    pub flat: f64,
    /// On a climb.
    pub uphill: f64,
}

impl ByRoad {
    /// The one for this gradient.
    #[must_use]
    pub fn at(self, gradient: GradePercent) -> f64 {
        if gradient.0 >= CLIMB {
            self.uphill
        } else {
            self.flat
        }
    }
}

const fn by_road(flat: f64, uphill: f64) -> ByRoad {
    ByRoad { flat, uphill }
}

const STEADY: Traits = Traits {
    best: [4.3, 2.1, 1.18],
    critical_power: 1.04,
    reserve_s: 64.0,
    work: 1.0,
    uphill: 1.0,
    stays: by_road(1.5, 1.2),
    answers: by_road(0.04, 0.10),
    attacks: by_road(0.05, 0.3),
    attacks_late: 2.0,
    attack_power: 1.6,
    attack_s: 45.0,
    sprint_s: (12.0, 22.0),
};

const CLIMBER: Traits = Traits {
    best: [3.6, 1.9, 1.21],
    critical_power: 1.05,
    reserve_s: 60.0,
    work: 0.6,
    uphill: 1.05,
    stays: by_road(1.4, 1.6),
    answers: by_road(0.04, 0.6),
    attacks: by_road(0.05, 3.0),
    attacks_late: 3.0,
    attack_power: 1.5,
    attack_s: 60.0,
    sprint_s: (15.0, 28.0),
};

const SPRINTER: Traits = Traits {
    best: [5.3, 2.5, 1.18],
    critical_power: 1.03,
    reserve_s: 80.0,
    work: 0.4,
    uphill: 0.95,
    stays: by_road(1.5, 1.05),
    answers: by_road(0.04, 0.02),
    attacks: by_road(0.0, 0.0),
    attacks_late: 1.0,
    attack_power: 1.9,
    attack_s: 30.0,
    sprint_s: (9.0, 15.0),
};

const ATTACKER: Traits = Traits {
    best: [4.4, 2.3, 1.20],
    critical_power: 1.04,
    reserve_s: 72.0,
    work: 0.8,
    uphill: 1.02,
    stays: by_road(1.6, 1.3),
    answers: by_road(0.35, 0.45),
    attacks: by_road(2.0, 4.0),
    attacks_late: 2.0,
    attack_power: 1.75,
    attack_s: 50.0,
    sprint_s: (14.0, 26.0),
};

const WHEEL_SUCKER: Traits = Traits {
    best: [4.5, 2.2, 1.18],
    critical_power: 1.04,
    reserve_s: 64.0,
    work: 0.1,
    uphill: 0.97,
    stays: by_road(1.6, 1.2),
    answers: by_road(0.12, 0.15),
    attacks: by_road(0.0, 0.1),
    attacks_late: 2.0,
    attack_power: 1.7,
    attack_s: 30.0,
    sprint_s: (8.0, 14.0),
};

impl Style {
    /// Its row of the table.
    #[must_use]
    pub const fn traits(self) -> &'static Traits {
        match self {
            Self::Steady => &STEADY,
            Self::Climber => &CLIMBER,
            Self::Sprinter => &SPRINTER,
            Self::Attacker => &ATTACKER,
            Self::WheelSucker => &WHEEL_SUCKER,
        }
    }
}

/// The most that any kind of rider with this FTP gives over 5 s, in watts: what the best sprinter
/// among them has. More than this nobody of his level gives, however fresh: an estimate from the
/// table above, as none of it was measured on anybody.
#[must_use]
pub fn most_of_anybody(ftp_w: f64) -> f64 {
    let best = |style: Style| style.traits().best[0];
    Style::ALL.into_iter().map(best).fold(0.0, f64::max) * ftp_w
}

impl Traits {
    /// Fresh legs of this kind for a rider with this FTP and body mass.
    #[must_use]
    pub fn legs(&self, ftp_w: f64, mass_kg: f64) -> Legs {
        let [five_seconds, one_minute, five_minutes] = self.best.map(|times| times * ftp_w);
        Legs::new(
            Reserve::new(self.critical_power * ftp_w, self.reserve_s * ftp_w).tiring(mass_kg),
            BestPowers::new(five_seconds, one_minute, five_minutes),
        )
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;

    #[test]
    fn the_most_of_anybody_is_the_best_sprinter_s() {
        let sprinter = Style::Sprinter.traits().legs(200.0, 70.0);
        let most = most_of_anybody(200.0);
        assert!(
            (most - sprinter.most(Duration::from_secs(5))).abs() < 1.0,
            "{most}"
        );
        for style in Style::ALL {
            let legs = style.traits().legs(200.0, 70.0);
            assert!(
                legs.most(Duration::from_secs(5)) <= most + 1e-9,
                "{style:?}"
            );
        }
    }

    #[test]
    fn every_row_makes_sense() {
        for style in Style::ALL {
            let traits = style.traits();
            let [five_seconds, one_minute, five_minutes] = traits.best;
            assert!(five_seconds > one_minute && one_minute > five_minutes);
            assert!(five_minutes > traits.critical_power && traits.critical_power > 1.0);
            for share in [traits.work, traits.answers.flat, traits.answers.uphill] {
                assert!((0.0..=1.0).contains(&share), "{style:?}");
            }
            assert!(traits.sprint_s.0 < traits.sprint_s.1);
            // The reserve is large enough for the best minute.
            assert!(traits.reserve_s >= 60.0 * (one_minute - traits.critical_power) * 0.8);
        }
    }

    #[test]
    fn an_attack_of_its_own_is_one_that_its_legs_give() {
        for style in Style::ALL {
            let traits = style.traits();
            let length = Duration::from_secs_f64(traits.attack_s);
            let most = traits.legs(250.0, 70.0).most(length);
            assert!(most >= traits.attack_power * 250.0, "{style:?}: {most}");
        }
    }
}
