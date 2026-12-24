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
/// Logarithm of the odds from which on an explanation is believed: a hundred to one. As
/// the odds are looked at after each comparison, a wrong one gets there about once in a
/// hundred times, however long it is given. At less the rider is not told that the
/// pedals do not follow, unless they are further off than any healthy meters. (The
/// correction is held, and given back, by the better guess: `is_worth_more`.)
pub(super) const SURE: f64 = 4.6;
/// How far the offset between two meters drifts from one comparison to the next, in
/// watts, as a standard deviation. Fitted to the comparisons of the first two rides with
/// pedals, as a random walk under scatter: 0.55 W, with 95 % confidence 0.35 to 0.85 W.
const DRIFT: f64 = 0.5;
/// Comparisons that the scatter measured earlier counts for, beside that of the
/// comparisons looked at.
const KNOWN: f64 = 6.0;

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
/// more would only build up. Two explanations of the same readings are weighed:
///
/// - The pedals follow: they read the command and an offset.
/// - They do not: they read the same whatever the command.
///
/// In both the meters may drift against each other, as they do in the first minutes of
/// a ride: the offset, or the reading, stays or drifts. What counts is only which one
/// the readings fit better, so an offset between the meters says nothing, however
/// large, and neither does one that changes. A command that moves while the target is
/// met is neither: that is a trainer drifting as it warms up.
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
        let is_towards_target = self.moved(self.missed) * for_long > 0.0;
        if is_missed && is_towards_target && self.odds_of_staying(self.missed, noise) >= SURE {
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
            && self.odds_against(noise).is_some_and(|odds| odds > 0.0)
    }

    /// Whether the reference surely moves with the command.
    pub(super) fn is_answered(&self, noise: f64) -> bool {
        self.odds_of_staying(self.comparisons.len(), noise) <= -SURE
    }

    /// Whether it surely does not. When the correction is given back the command moves by
    /// all of it, and the comparisons since then show best whether the reference does.
    pub(super) fn is_surely_unanswered(&self, noise: f64) -> bool {
        is_against_following(self.comparisons.iter(), noise)
    }

    /// Logarithm of the odds that the reference does not move with the command. None
    /// while the command has moved by less than the scatter can show: that says
    /// nothing against the reference.
    pub(super) fn odds_against(&self, noise: f64) -> Option<f64> {
        let count = self.comparisons.len();
        let mean = self.mean(count, |c| c.command);
        let spread: f64 = self
            .comparisons
            .iter()
            .map(|c| (c.command - mean).powi(2))
            .sum();
        (spread >= noise * noise).then(|| self.odds_of_staying(count, noise))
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
        self.last(count).map(value).sum::<f64>() / count as f64
    }

    /// How far the command has moved over the last `count` comparisons.
    fn moved(&self, count: usize) -> f64 {
        let first = self.last(count).next();
        let last = self.comparisons.back();
        first
            .zip(last)
            .map_or(0.0, |(first, last)| last.command - first.command)
    }

    fn odds_of_staying(&self, count: usize, noise: f64) -> f64 {
        odds_of_staying(self.last(count), noise)
    }

    /// The last `count` comparisons, oldest first.
    fn last(&self, count: usize) -> impl Iterator<Item = &Comparison> + Clone {
        let earlier = self.comparisons.len().saturating_sub(count);
        self.comparisons.iter().skip(earlier)
    }
}

/// Whether the reference surely stays where it is whatever the command.
pub(super) fn is_against_following<'a>(
    comparisons: impl Iterator<Item = &'a Comparison> + Clone,
    noise: f64,
) -> bool {
    odds_of_staying(comparisons, noise) >= SURE
}

/// Logarithm of the odds that the reference stayed where it was, against that it followed
/// the command. `noise` is the scatter known so far.
fn odds_of_staying<'a>(
    comparisons: impl Iterator<Item = &'a Comparison> + Clone,
    noise: f64,
) -> f64 {
    let readings = comparisons.clone().map(|c| c.reference);
    let offsets = comparisons.map(|c| c.reference - c.command);
    settled_or_drifting(readings, noise) - settled_or_drifting(offsets, noise)
}

/// Logarithm of how likely `values` are if their level stays or drifts, as meters do in
/// the first minutes of a ride. Either is as likely beforehand, so it is the average.
fn settled_or_drifting(values: impl Iterator<Item = f64> + Clone, noise: f64) -> f64 {
    let settled = likelihood(values.clone(), 0.0, noise);
    let drifting = likelihood(values, DRIFT, noise);
    let best = settled.max(drifting);
    best + f64::midpoint((settled - best).exp(), (drifting - best).exp()).ln()
}

/// Logarithm of how likely `values` are, up to a constant, if they scatter around a level
/// that drifts by `drift` from one to the next.
///
/// Neither the level nor the scatter is known. The scatter is found from the values
/// themselves and from `noise`, so that a few values that happen to lie close together
/// prove little. (A Kalman filter for the level, and Student's distribution.)
fn likelihood(mut values: impl Iterator<Item = f64>, drift: f64, noise: f64) -> f64 {
    let Some(mut level) = values.next() else {
        return 0.0;
    };
    // Variances are in units of that of the scatter.
    let drift = (drift / noise).powi(2);
    let mut uncertainty = 1.0;
    let mut squares = KNOWN * noise * noise;
    let mut count = KNOWN;
    let mut spread = 0.0;
    for value in values {
        uncertainty += drift;
        let expected = uncertainty + 1.0;
        let error = value - level;
        squares += error * error / expected;
        spread += expected.ln();
        count += 1.0;
        level += error * uncertainty / expected;
        uncertainty /= expected;
    }
    -(count * squares.ln() + spread) / 2.0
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

    fn campaign_of(readings: &[(f64, f64)]) -> Campaign {
        let comparisons = readings.iter().map(|&(command, reference)| Comparison {
            target: 170.0,
            command,
            reference,
            kinetic: 0.0,
            trainer: None,
        });
        Campaign {
            comparisons: comparisons.collect(),
            missed: 0,
        }
    }

    fn odds_of(readings: &[(f64, f64)]) -> f64 {
        campaign_of(readings).odds_of_staying(readings.len(), 3.0)
    }

    #[test]
    fn a_hundred_to_one_is_enough_and_needed() {
        // The command goes up by 10 W and the pedals stay where they were, give or take
        // 2 W, for so many comparisons before and after.
        let readings = |each: usize| {
            let at = |command: f64| (0..each).map(move |i| (command, 160.0 + [2.0, -2.0][i % 2]));
            at(160.0).chain(at(170.0)).collect::<Vec<_>>()
        };
        let is_told = |each: usize| campaign_of(&readings(each)).is_surely_unanswered(3.0);
        let odds = |each: usize| odds_of(&readings(each)).exp();
        assert!(
            (40.0..70.0).contains(&odds(2)) && !is_told(2),
            "{}",
            odds(2)
        );
        assert!(
            (250.0..500.0).contains(&odds(3)) && is_told(3),
            "{}",
            odds(3)
        );
    }

    #[test]
    fn pedals_that_creep_at_a_limit_do_not_follow() {
        // The command goes up by 12 W at once and the pedals creep up by 10 W within two
        // minutes: the meters drift whether the trainer follows or not.
        let readings: Vec<_> = (0..24)
            .map(|index| {
                let command = if index < 12 { 200.0 } else { 212.0 };
                let scatter = [2.0, -3.0, 3.0, -2.0][index % 4];
                (command, 190.0 + 10.0 * index as f64 / 24.0 + scatter)
            })
            .collect();
        assert!(odds_of(&readings) > SURE, "{}", odds_of(&readings));
    }

    #[test]
    fn a_few_readings_prove_little_and_many_prove_much() {
        // The command goes up by 7 W and the pedals stay, give or take 4 W.
        let readings = |each: usize| {
            let scattered =
                |at: f64| (0..each).map(move |i| (at, 160.0 + [4.0, -4.0, 1.0, -1.0][i % 4]));
            scattered(160.0).chain(scattered(167.0)).collect::<Vec<_>>()
        };
        let odds = [3, 4, 20].map(|each| odds_of(&readings(each)));
        assert!(
            odds[0] < SURE && odds[1] < SURE && odds[2] > SURE,
            "{odds:?}"
        );
    }

    #[test]
    fn an_offset_says_nothing_even_when_it_changes() {
        // The pedals come to read 7 W less within a minute, and the command follows
        // slowly: they read lower while it goes up.
        let readings: Vec<_> = (0..40)
            .map(|index| {
                let shift = 7.0 - 7.0 * (f64::from(index) / 12.0).min(1.0);
                let command = 100.0 + 7.0 * f64::from(index) / 40.0;
                let scatter = [3.0, -4.0, 4.0, -3.0][index as usize % 4];
                (command, command + shift + scatter)
            })
            .collect();
        assert!(odds_of(&readings) < SURE / 2.0, "{}", odds_of(&readings));
        let apart: Vec<_> = (0..20)
            .map(|i| (100.0 + f64::from(i), 140.0 + f64::from(i)))
            .collect();
        assert!(odds_of(&apart) < -SURE);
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
