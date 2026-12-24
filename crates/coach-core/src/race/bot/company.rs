//! Whether it pays to ride up to others, to wait for them, or to leave them alone.
//!
//! Riders together are faster than each alone, for they share the air ([`FASTER`]). So over
//! the distance to come company is worth so many metres; and riding up to others, or waiting
//! for them, costs the metres of the gap. A rider knows both, roughly: how far it is to the
//! line, how far away the others are and how many. Riding up costs his legs something besides,
//! and only what they can spare will do.
//!
//! The same numbers tell whether those ahead can be caught, and whether one will be caught: a
//! larger group gains on a smaller one what company is worth to it.

use crate::physics::RidingParameters;
use crate::race::curve::{Curve, value_at};
use crate::units::GradePercent;

/// How much faster riders are on the level than one of them alone, by how many they are, if
/// they work together. Judgement: below what their shelter alone would give (`examples/races`,
/// `breaks`: 11 % for three, 16 % for five), for turns and tired legs take a part of it, and
/// above what bots really do (row `company`: 4 % and 5 %, and 3 % for a calm bunch of ten).
const FASTER: Curve = &[
    (1.0, 0.0),
    (2.0, 0.03),
    (3.0, 0.05),
    (5.0, 0.08),
    (10.0, 0.11),
    (20.0, 0.12),
];
/// How much faster than the others one rides up to them, in m/s: for what that costs.
const RIDING_UP: f64 = 0.7;

/// Others on the road.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Others {
    pub(super) riders: usize,
    pub(super) gap_m: f64,
}

/// A group and what is around it, as one of its riders sees it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Situation<'a> {
    /// How many they are.
    pub(super) own: usize,
    pub(super) ahead: Option<Others>,
    pub(super) behind: Option<Others>,
    /// To the line, in metres.
    pub(super) left_m: f64,
    /// Which part of the work to come goes into the air, from 0 to 1. Uphill company is worth
    /// little.
    pub(super) in_the_air: f64,
    pub(super) speed: f64,
    /// What his legs can spare now, in joules.
    pub(super) spare_j: f64,
    pub(super) parameters: &'a RidingParameters,
}

/// What pays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pays {
    /// To ride up to those ahead.
    Closing,
    /// To let those behind come.
    Waiting,
    /// Neither: to ride on, and how much there is to do about those ahead or behind, from 0 to
    /// 1.
    RidingOn(f64),
}

impl Situation<'_> {
    /// What it is worth over the rest of the race, in metres, to be so many and not so few.
    fn worth(&self, many: usize, few: usize) -> f64 {
        let faster = |riders: usize| value_at(FASTER, riders as f64);
        (faster(many) - faster(few)) * self.in_the_air * self.left_m
    }

    /// What riding up to those ahead leaves over, in metres; none if the legs do not have it.
    fn closing(&self) -> Option<f64> {
        let ahead = self.ahead?;
        let power = |speed: f64| {
            let level = GradePercent(0.0);
            self.parameters.power_at(speed, level, 0.0, 0.0)
        };
        let seconds = ahead.gap_m / RIDING_UP;
        let costs_j = (power(self.speed + RIDING_UP) - power(self.speed)) * seconds;
        let left = self.worth(self.own + ahead.riders, self.own) - ahead.gap_m;
        (costs_j < self.spare_j && left > 0.0).then_some(left)
    }

    /// The same for waiting. It pays for those who have somebody ahead of them, as together
    /// they get nearer to him; and for those at the head of the race only if they will be
    /// caught in any case.
    fn waiting(&self) -> Option<f64> {
        let behind = self.behind?;
        let worth = if self.ahead.is_some() {
            self.worth(self.own + behind.riders, self.own)
        } else {
            self.worth(behind.riders, self.own) / SURELY
        };
        let left = worth - behind.gap_m;
        (left > 0.0).then_some(left)
    }

    /// What pays best.
    pub(super) fn pays(&self) -> Pays {
        match (self.closing(), self.waiting()) {
            (Some(closing), waiting) if waiting.is_none_or(|waiting| closing >= waiting) => {
                Pays::Closing
            }
            (_, Some(_)) => Pays::Waiting,
            _ => Pays::RidingOn(
                self.open(self.ahead, true)
                    .max(self.open(self.behind, false)),
            ),
        }
    }

    /// How much hangs on the work done now, from 0 to 1. A smaller group can be caught if the
    /// gap is no more than what the larger one gains up to the line, and nobody wants to be
    /// there only at the line: with half of that it is time for all there is. What cannot be
    /// done is not tried.
    fn open(&self, others: Option<Others>, they_are_ahead: bool) -> f64 {
        let Some(others) = others else { return 0.0 };
        let gains = if they_are_ahead {
            self.worth(self.own, others.riders)
        } else {
            self.worth(others.riders, self.own)
        };
        let share = others.gap_m / gains.max(1.0);
        if share <= 1.0 {
            (2.0 * share).min(1.0)
        } else {
            0.0
        }
    }
}

/// Who leads a race sits up only if those behind gain so many times the gap on him.
const SURELY: f64 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// So many riders 5 km before the line on a level road, with 5 kJ to spare.
    fn situation(own: usize, parameters: &RidingParameters) -> Situation<'_> {
        Situation {
            own,
            ahead: None,
            behind: None,
            left_m: 5000.0,
            in_the_air: 0.87,
            speed: 10.5,
            spare_j: 5000.0,
            parameters,
        }
    }

    const fn others(riders: usize, gap_m: f64) -> Option<Others> {
        Some(Others { riders, gap_m })
    }

    #[test]
    fn two_who_are_alone_come_together() {
        let parameters = RidingParameters::default();
        let alone = situation(1, &parameters);
        // Company of one is worth 0.03 · 0.87 · 5000 = 130 m.
        let behind = Situation {
            ahead: others(1, 60.0),
            ..alone
        };
        assert_eq!(behind.pays(), Pays::Closing);
        let too_far = Situation {
            ahead: others(1, 140.0),
            ..alone
        };
        assert_ne!(too_far.pays(), Pays::Closing);
        // And not with 500 m to go, or with empty legs.
        let late = Situation {
            left_m: 500.0,
            ..behind
        };
        let empty = Situation {
            spare_j: 0.0,
            ..behind
        };
        for other in [late, empty] {
            assert_ne!(other.pays(), Pays::Closing);
        }
        // Between two others the nearer one is ridden up to, or waited for.
        let between = |ahead_m, behind_m| Situation {
            ahead: others(1, ahead_m),
            behind: others(1, behind_m),
            ..alone
        };
        assert_eq!(between(50.0, 100.0).pays(), Pays::Closing);
        assert_eq!(between(100.0, 50.0).pays(), Pays::Waiting);
    }

    #[test]
    fn who_leads_the_race_does_not_wait_unless_he_will_be_caught() {
        let parameters = RidingParameters::default();
        let ahead_of = |own, riders, gap_m| {
            let own = situation(own, &parameters);
            let behind = others(riders, gap_m);
            Situation { behind, ..own }.pays()
        };
        assert!(matches!(ahead_of(1, 1, 60.0), Pays::RidingOn(_)));
        // Ten gain 0.11 · 0.87 · 5000 = 480 m on him.
        assert_eq!(ahead_of(1, 10, 100.0), Pays::Waiting);
        assert!(matches!(ahead_of(1, 10, 400.0), Pays::RidingOn(open) if open > 0.8));
        assert_eq!(ahead_of(1, 10, 600.0), Pays::RidingOn(0.0));
        assert_eq!(ahead_of(5, 5, 60.0), Pays::RidingOn(0.0));
    }

    #[test]
    fn a_bunch_has_the_more_to_do_the_nearer_the_line() {
        let parameters = RidingParameters::default();
        let to_do = |left_m| {
            let bunch = situation(12, &parameters);
            let ahead = others(1, 120.0);
            match (Situation {
                ahead,
                left_m,
                ..bunch
            })
            .pays()
            {
                Pays::RidingOn(open) => open,
                _ => f64::NAN,
            }
        };
        assert!(to_do(8000.0) < 0.4);
        assert!(to_do(4000.0) > to_do(8000.0));
        assert_eq!(to_do(1500.0), 1.0);
        // Too late.
        assert_eq!(to_do(1000.0), 0.0);
    }

    #[test]
    fn uphill_company_is_worth_little() {
        let parameters = RidingParameters::default();
        let climbing = Situation {
            ahead: others(5, 60.0),
            in_the_air: 0.1,
            ..situation(1, &parameters)
        };
        assert_ne!(climbing.pays(), Pays::Closing);
    }
}
