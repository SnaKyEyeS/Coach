//! Whether correcting works: do the pedals follow what the trainer is told?

use std::collections::VecDeque;

use super::window::Comparison;

/// Comparisons looked back on: 5 min of 5 s.
const LENGTH: usize = 60;
/// Comparisons averaged to say whether the target is met, at least. Six of 5 s
/// bring a scatter of 3 W to about 1 W; with fewer, a lucky average now and then
/// would hide a trainer that stays 5 W short. Pedals that scatter more need more.
pub(super) const JUDGED: usize = 6;
/// Comparisons averaged to find a small lack: 2 min, noise 0.6 W.
const JUDGED_FOR_LONG: usize = 24;
/// Comparisons averaged to say whether the pedals follow again.
pub(super) const RECENT: usize = 4;
/// The target is met within this many watts, and this share of it.
const MET: (f64, f64) = (1.0, 0.004);
/// It is missed beyond this many watts, or beyond this many over the longer
/// average. The learner trails a trainer that warms up by 1.5 W at most.
const MISSED: f64 = 3.5;
const MISSED_FOR_LONG: f64 = 2.3;
/// Scatter for which [`JUDGED`] comparisons are enough, in watts.
const JUDGED_NOISE: f64 = 3.0;
/// Healthy pedals gain about 1 W per watt of command; a trainer at a limit
/// gains none. Below this it does not follow.
const LEAST_SLOPE: f64 = 0.4;
/// Accuracy to which the slope must be known before it is believed.
const SLOPE_ERROR: f64 = 0.3;

/// What a comparison shows about the correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Progress {
    /// The pedals read the target.
    Met,
    /// Not yet, and nothing can be said about why.
    Open,
    /// The command was moved towards the target and the pedals did not follow.
    NotFollowing,
}

/// How far from the target still counts as met.
fn met(target: f64) -> f64 {
    MET.0 + MET.1 * target
}

/// Comparisons to average for a mean as sure as that of [`JUDGED`] with little
/// scatter.
pub(super) fn enough(noise: f64) -> usize {
    let count = JUDGED as f64 * (noise / JUDGED_NOISE).powi(2);
    (count.ceil() as usize).clamp(JUDGED, LENGTH)
}

/// The comparisons since the target was last met.
///
/// When the pedals stay off target although the command has moved, either they
/// follow and more of the same will do, or they do not (the trainer is at the
/// lowest or highest power it can hold at this speed, or ignores commands) and
/// more would only build up. The slope of pedal power over command tells the
/// two apart. A command that moves while the target is met is neither: that is a
/// trainer drifting as it warms up.
#[derive(Debug, Clone, Default)]
pub(super) struct Campaign {
    comparisons: VecDeque<Comparison>,
    /// How many of the last ones came after an average that met the target.
    missed: usize,
}

impl Campaign {
    pub(super) fn clear(&mut self) {
        self.comparisons.clear();
        self.missed = 0;
    }

    /// Forgets all but the last `count` comparisons.
    pub(super) fn keep_last(&mut self, count: usize) {
        let dropped = self.comparisons.len().saturating_sub(count);
        self.comparisons.drain(..dropped);
        self.missed = self.missed.min(self.comparisons.len());
    }

    /// Adds a comparison. `noise` is the standard deviation of one, in watts, as
    /// measured during the ride.
    pub(super) fn add(&mut self, comparison: Comparison, noise: f64) -> Progress {
        self.comparisons.push_back(comparison);
        self.missed += 1;
        self.keep_last(LENGTH);
        if self.missed < JUDGED {
            return Progress::Open;
        }
        let missing = self.missing(JUDGED);
        if missing.abs() <= met(comparison.target) {
            // The next attempt starts from here.
            self.missed = 0;
            return Progress::Met;
        }
        let for_long = self.missing(self.missed.min(JUDGED_FOR_LONG));
        let is_missed = missing.abs() >= MISSED
            || (self.missed >= JUDGED_FOR_LONG && for_long.abs() >= MISSED_FOR_LONG);
        let attempt = self.last(self.missed);
        let is_unanswered = attempt
            .slope(noise)
            .is_some_and(|slope| slope < LEAST_SLOPE);
        if is_missed && attempt.moved * for_long > 0.0 && is_unanswered {
            self.clear();
            return Progress::NotFollowing;
        }
        Progress::Open
    }

    /// Whether the target is met beyond a lucky average, for comparisons that
    /// scatter by `noise`. What came before no longer matters then.
    pub(super) fn is_surely_met(&mut self, target: f64, noise: f64) -> bool {
        let count = enough(noise);
        let is_met = self.comparisons.len() >= count && self.missing(count).abs() <= met(target);
        if is_met {
            self.clear();
        }
        is_met
    }

    /// Whether the target is missed, by more than the scatter explains, although
    /// the command was `moved` towards it from where it was met; and as far as
    /// can be guessed, not because more is needed.
    pub(super) fn is_in_vain(&self, moved: f64, noise: f64) -> bool {
        let count = self.comparisons.len().min(enough(noise));
        if count < JUDGED {
            return false;
        }
        let missing = self.missing(count);
        let by_chance = 2.0 * noise / (count as f64).sqrt();
        missing.abs() >= MISSED_FOR_LONG.max(by_chance)
            && moved * missing > 0.0
            && self.guess(noise) == Some(false)
    }

    /// Whether the reference surely moves with the command: closer to as much as
    /// healthy pedals than to the least.
    pub(super) fn is_answered(&self, noise: f64) -> bool {
        self.last(self.comparisons.len())
            .slope(noise)
            .is_some_and(|slope| slope > f64::midpoint(1.0, LEAST_SLOPE))
    }

    /// The better guess, however unsure: whether it moves with the command. None
    /// while the command has moved by less than the scatter can show: that says
    /// nothing against the reference.
    pub(super) fn guess(&self, noise: f64) -> Option<bool> {
        let all = self.last(self.comparisons.len());
        (all.spread >= noise * noise).then(|| all.together > all.spread / 2.0)
    }

    /// Command and reference averaged over the last comparisons, once there are
    /// enough.
    pub(super) fn recent(&self) -> Option<(f64, f64)> {
        (self.comparisons.len() >= RECENT).then(|| {
            (
                self.mean(RECENT, |c| c.command),
                self.mean(RECENT, |c| c.reference),
            )
        })
    }

    /// Which way the command must go: how much the reference was short of the
    /// target of late.
    pub(super) fn recent_lack(&self) -> f64 {
        self.missing(self.comparisons.len().clamp(1, JUDGED))
    }

    /// How much the reference is short of the target.
    fn missing(&self, count: usize) -> f64 {
        self.mean(count, |c| c.target - c.reference)
    }

    /// Mean over the last `count` comparisons.
    fn mean(&self, count: usize, value: impl Fn(&Comparison) -> f64) -> f64 {
        let last = self.comparisons.iter().rev().take(count);
        last.map(value).sum::<f64>() / count as f64
    }

    /// How command and reference moved over the last `count` comparisons.
    fn last(&self, count: usize) -> Moves {
        let (command, reference) = (
            self.mean(count, |c| c.command),
            self.mean(count, |c| c.reference),
        );
        let last = || self.comparisons.iter().rev().take(count);
        let mut moves = Moves::default();
        for c in last() {
            moves.spread += (c.command - command).powi(2);
            moves.together += (c.command - command) * (c.reference - reference);
        }
        if let (Some(first), Some(last)) = (last().next_back(), self.comparisons.back()) {
            moves.moved = last.command - first.command;
        }
        moves
    }
}

/// How much the command varies over some comparisons, and the reference with it.
#[derive(Debug, Clone, Copy, Default)]
struct Moves {
    /// From the first command to the last, in watts.
    moved: f64,
    /// Sum of the squares of the commands' distances from their mean.
    spread: f64,
    /// Sum of the products of theirs and the reference's.
    together: f64,
}

impl Moves {
    /// Watts of the reference per watt of command, once the command has moved
    /// enough to tell.
    fn slope(self, noise: f64) -> Option<f64> {
        (self.spread >= (noise / SLOPE_ERROR).powi(2)).then(|| self.together / self.spread)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tells the trainer 1 W more with each comparison, from 160 W for a target
    /// of 170, and stops at the first result.
    fn raise(reference: impl Fn(f64) -> f64) -> Option<(usize, Progress)> {
        let mut campaign = Campaign::default();
        (0..40).find_map(|index| {
            let command = 160.0 + index as f64;
            let progress = campaign.add(
                Comparison {
                    target: 170.0,
                    command,
                    reference: reference(command),
                    kinetic: 0.0,
                    trainer: None,
                },
                3.0,
            );
            (progress != Progress::Open).then_some((index, progress))
        })
    }

    #[test]
    fn pedals_that_follow_get_there() {
        assert!(matches!(raise(|command| command), Some((_, Progress::Met))));
        assert!(matches!(
            raise(|command| command - 8.0),
            Some((_, Progress::Met))
        ));
    }

    #[test]
    fn pedals_that_stay_are_noticed_before_long() {
        let result = raise(|_| 160.0);
        assert!(
            matches!(result, Some((8..=16, Progress::NotFollowing))),
            "{result:?}"
        );
    }

    #[test]
    fn a_small_lack_is_noticed_in_time() {
        let mut campaign = Campaign::default();
        let noticed = (0..200).position(|index| {
            let noise = [2.0, -3.0, 1.0, 0.0][index % 4];
            let comparison = Comparison {
                target: 170.0,
                // As the learner would creep: 1.5 W per minute.
                command: 170.0 + index as f64 / 8.0,
                reference: 167.0 + noise,
                kinetic: 0.0,
                trainer: None,
            };
            campaign.add(comparison, 3.0) == Progress::NotFollowing
        });
        assert!(noticed.is_some_and(|index| index < 72), "{noticed:?}");
    }

    #[test]
    fn a_command_moving_while_the_target_is_met_is_a_drift() {
        let mut campaign = Campaign::default();
        for index in 0..100 {
            let progress = campaign.add(
                Comparison {
                    target: 170.0,
                    command: 160.0 + f64::from(index) / 4.0,
                    reference: 169.0 + f64::from(index % 3),
                    kinetic: 0.0,
                    trainer: None,
                },
                3.0,
            );
            assert_ne!(progress, Progress::NotFollowing);
        }
    }

    #[test]
    fn a_command_held_at_a_limit_proves_nothing() {
        let mut campaign = Campaign::default();
        for _ in 0..100 {
            let progress = campaign.add(
                Comparison {
                    target: 280.0,
                    command: 280.0,
                    reference: 258.0,
                    kinetic: 0.0,
                    trainer: None,
                },
                3.0,
            );
            assert_eq!(progress, Progress::Open);
        }
    }
}
