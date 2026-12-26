//! What is not known about a trainer beforehand, measured while it is ridden.

use super::HARDLY;
use crate::rise::{DRIVES_WITH, MOST_OFF, drives};
use crate::trainer::TrainerFigures;
use crate::units::{Instant, Rpm, Watts};

/// Developments a bicycle on a trainer can have, in metres.
const PLAUSIBLE: core::ops::RangeInclusive<f64> = 2.0..=14.0;
/// The hardest gear that a bicycle is taken to have on a trainer before anything is known of it, in metres. 56
/// teeth on 11 are 10.7; the rest is for wheels and sensors.
const HARDEST: f64 = 12.0;
/// By so many times it can be harder than his power makes it, or than a told speed that his power bears out.
const ROUGHLY: f64 = 1.2;
/// Below this cadence it is not learned: what the sensors tell is too coarse to compare. It has to be well below
/// the one at which a load gives way. Where the gear is much harder than it is taken for his load is far too
/// heavy, he grinds along just there, and would for good.
const GRINDING: f64 = 30.0;
/// The stretch over which the way of the wheel is compared with the turns of the cranks, in
/// milliseconds. The two are told by two sensors of which one may be a second or two behind, and
/// nobody turns the cranks evenly: over eight seconds that is a percent or two, if he is about as fast
/// at its end as at its beginning.
const STRETCH_MS: core::ops::RangeInclusive<u64> = 8000..=20_000;
/// So much of his power may have gone into the flywheel in that time, or have come out of it, if it
/// were the heaviest: its mass is not known. That also tells legs that drive the wheel from those that
/// turn along while it runs on ahead of them, for then it slows down with nobody to hold it.
const STORED: f64 = 0.15;
/// By so many seconds one sensor may be behind the other.
const BEHIND: f64 = 1.5;
/// The brake of a trainer makes at least so many times the force of the road that it is told, and at
/// most.
const WEAKEST: f64 = 0.7;
const STRONGEST: f64 = 1.4;
/// So many times as long as was thought a gear has to seem without that anything bears it out. Some
/// percent are what two sensors differ by while he gains speed, and down a hill, where nothing puts that
/// right again, they are all of the load.
const LONGER: f64 = 1.1;
/// A difference smaller than this is not worth another road.
const SAME: f64 = 0.015;

/// How it is at a moment in which the legs turn and push.
#[derive(Debug, Clone, Copy)]
pub(super) struct Driven {
    pub(super) at: Instant,
    /// What the trainer says of its wheel, in m/s; none if it says nothing.
    pub(super) told: Option<f64>,
    /// Turns of the cranks in a second, and the power on them.
    pub(super) turns: f64,
    pub(super) watts: f64,
    /// The road that the trainer brakes for: its force in newtons, and what comes to that with the
    /// square of the speed.
    pub(super) slope: f64,
    pub(super) wind: f64,
}

/// Metres the trainer's wheel goes in a turn of the cranks.
///
/// The speed that the trainer tells says it, over a stretch of road. But a trainer may tell a speed that
/// is not true, and the wind of a gear goes with the cube of it. So the rider's power has to bear it out:
/// what he gives is what the brake takes at the true speed. Where it does not, or not yet, or where no
/// speed is told, the power still says how fast the wheel is at most and at least, and so how long the
/// way of a turn is. That it is much longer than was thought needs no more proof than the speed told and
/// legs that push: the load is lighter for it, and no wheel is slower than the legs that drive it.
///
/// It begins with what the rider has stated, or with what is assumed. That is a first guess at what a load has to
/// feel like, and says nothing of how fast the wheel can be at most ([`Self::unsure`]): a chainring is easily
/// miscounted, and with one that is too small the wheel seems slower than it is, and each load safer. For that
/// only counts what the wheel and his power have shown.
#[derive(Debug, Clone)]
pub(super) struct Development {
    metres: f64,
    /// His power has borne out that it can be this one. Before that it may be any that a bicycle has.
    is_known: bool,
    /// The hardest that it can be by his power and the told speed, about. That it can be this one does
    /// not make it so: on a hill a gear half as hard again takes no more than a strong brake does.
    hardest: f64,
    stretch: Vec<Driven>,
}

impl Development {
    pub(super) fn new(assumed: f64) -> Self {
        Self {
            metres: assumed.clamp(*PLAUSIBLE.start(), *PLAUSIBLE.end()),
            is_known: false,
            hardest: HARDEST,
            stretch: Vec::new(),
        }
    }

    pub(super) fn metres(&self) -> f64 {
        self.metres
    }

    pub(super) fn is_known(&self) -> bool {
        self.is_known
    }

    /// So many times as fast as the legs say by this gear the wheel can be. That speed is never less for what was
    /// stated.
    pub(super) fn unsure(&self) -> f64 {
        if self.is_known {
            ((ROUGHLY * self.hardest).min(HARDEST) / self.metres).max(ROUGHLY)
        } else {
            (HARDEST / self.metres).max(HARDLY)
        }
    }

    /// The legs rest, or nobody knows what they do.
    pub(super) fn is_not_driven(&mut self) {
        self.stretch.clear();
    }

    /// They do. Whether it is another gear now.
    pub(super) fn is_driven(&mut self, now: Driven, trainer: &TrainerFigures) -> bool {
        let is_gap = |last: &Driven| now.at.millis_since(last.at) > GAP_MS;
        if self.stretch.last().is_some_and(is_gap) || now.turns * 60.0 < GRINDING {
            self.stretch.clear();
        }
        self.stretch.push(now);
        self.stretch
            .retain(|driven| now.at.millis_since(driven.at) <= *STRETCH_MS.end());
        // Those that will do, the longest first.
        let stretches: Vec<Stretch<'_>> = (0..self.stretch.len())
            .map(|from| &self.stretch[from..])
            .filter_map(|readings| Stretch::of(readings, self.metres, trainer))
            .collect();
        for stretch in &stretches {
            let (least, most) = stretch.between(self.metres, trainer);
            // Each of them is a limit, so the lowest counts, until one speaks against it: another app may have had
            // the trainer meanwhile, and his power was no measure of the road.
            self.hardest = if least > ROUGHLY * self.hardest {
                most
            } else {
                self.hardest.min(most)
            };
        }
        let mut found = stretches.iter();
        let found = found.find_map(|stretch| stretch.gear(self.metres, trainer));
        let Some(metres) = found.filter(|metres| PLAUSIBLE.contains(metres)) else {
            return false;
        };
        let is_new = (metres / self.metres - 1.0).abs() > SAME;
        self.is_known |= !is_new;
        if is_new {
            self.metres = metres;
        }
        is_new
    }
}

impl Driven {
    /// The force of its road, in a gear of so many metres. A brake cannot push.
    fn force(&self, metres: f64) -> f64 {
        let speed = self.turns * metres;
        (self.slope + self.wind * speed * speed).max(0.0)
    }
}

/// What a stretch of road says as a whole.
struct Stretch<'a> {
    readings: &'a [Driven],
    seconds: f64,
    /// Turns of the cranks in a second, and the power on them, on average.
    turns: f64,
    watts: f64,
    /// Metres in a turn by the speed told, if one was; the middle one of all readings, for the first
    /// cadence after a stop counts the stop as well.
    told: Option<f64>,
    /// By how much the speed told changed from its beginning to its end.
    changed: f64,
    /// He pushed all the time so hard that he drove the wheel, whatever the road took: against one that runs
    /// ahead of him nobody can.
    is_pushed: bool,
    /// He did, or the brake took about what he gave. Soft legs on a road that takes nothing may as well
    /// turn along behind the wheel, and the gear seems harder than it is, though never easier.
    is_held: bool,
    /// So many watts of it went into the flywheel, if it is the heaviest, or came out of it.
    gained: f64,
    lost: f64,
}

impl<'a> Stretch<'a> {
    /// None if it is too short, or he slowed down or stopped pushing in it: then the wheel may have run on
    /// ahead of him.
    fn of(readings: &'a [Driven], assumed: f64, trainer: &TrainerFigures) -> Option<Self> {
        let (first, last) = (readings.first()?, readings.last()?);
        let millis = last.at.millis_since(first.at);
        if millis < *STRETCH_MS.start() {
            return None;
        }
        // A speed that is missing now and then does not make of it a trainer that tells none.
        let told = readings.iter().filter(|now| now.told.is_some()).count();
        if told != 0 && told != readings.len() {
            return None;
        }
        let gears: Option<Vec<f64>> = readings
            .iter()
            .map(|now| Some(now.told? / now.turns))
            .collect();
        let told_ends = first.told.zip(last.told);
        let mut stretch = Self {
            readings,
            seconds: millis as f64 / 1000.0,
            turns: mean(readings, |now| now.turns),
            watts: mean(readings, |now| now.watts),
            told: gears.map(|mut gears| {
                gears.sort_by(f64::total_cmp);
                gears[gears.len() / 2]
            }),
            changed: told_ends.map_or(0.0, |(from, to)| (to - from).abs()),
            is_pushed: readings.iter().all(|now| now.watts >= DRIVES_WITH),
            is_held: false,
            gained: 0.0,
            lost: 0.0,
        };
        // By the legs, and by what the trainer says, which may not be true.
        let metres = assumed.min(stretch.longest((1.0 + STORED) * stretch.watts));
        let stored = |from: f64, to: f64| {
            trainer.heaviest_flywheel * (to.powi(2) - from.powi(2)) / 2.0 / stretch.seconds
        };
        let by_legs = stored(first.turns * metres, last.turns * metres);
        let by_wheel = told_ends.map_or(by_legs, |(from, to)| stored(from, to));
        stretch.gained = by_legs.max(by_wheel).max(0.0);
        stretch.lost = -by_legs.min(by_wheel).min(0.0);
        let takes = |now: &Driven| {
            let speed = now.told.unwrap_or(now.turns * metres);
            (now.slope + now.wind * speed * speed).max(0.0) * speed
        };
        let pushes = |now: &Driven| drives(Watts::rounded(now.watts), takes(now));
        stretch.is_held = readings
            .iter()
            .all(|now| now.watts >= DRIVES_WITH || now.watts <= STRONGEST * takes(now));
        let is_driven = stretch.watts > 0.0
            && stretch.lost <= STORED * stretch.watts
            && readings.iter().all(pushes);
        is_driven.then_some(stretch)
    }

    /// What the roads of this stretch take in a gear of so many metres, in watts. From reading to reading
    /// and not from a mean road: where a level one is followed by a descent the brake takes much on the
    /// first and nothing on the second, and on one between the two it would do neither.
    fn takes(&self, metres: f64) -> f64 {
        mean(self.readings, |now| now.force(metres) * now.turns * metres)
    }

    /// The gear in which they take so many watts, or one that no bicycle has, on a brake that makes at least so
    /// much force.
    fn takes_so_much(&self, watts: f64, least_force: f64) -> f64 {
        let (mut low, mut high) = (0.0, 2.0 * PLAUSIBLE.end());
        // To a millimetre.
        for _ in 0..15 {
            let middle = f64::midpoint(low, high);
            let takes = mean(self.readings, |now| {
                now.force(middle).max(least_force) * now.turns * middle
            });
            if takes > watts {
                high = middle;
            } else {
                low = middle;
            }
        }
        low
    }

    /// With so many watts from him it can be no longer one.
    fn longest(&self, watts: f64) -> f64 {
        self.takes_so_much(watts / WEAKEST, 0.0)
    }

    /// Nor a shorter one. What a brake takes by itself, which nobody told it to, is no sign of a longer.
    fn shortest(&self, watts: f64, trainer: &TrainerFigures) -> f64 {
        self.takes_so_much(watts / STRONGEST, trainer.least_force)
    }

    /// Whether the road brakes in this gear by more than a brake does by itself, which is only roughly
    /// known.
    fn brakes(&self, metres: f64, trainer: &TrainerFigures) -> bool {
        mean(self.readings, |now| now.force(metres)) > trainer.least_force
    }

    /// Whatever the mass of the flywheel is, the brake has had no less than this from him, and no more.
    fn had(&self) -> (f64, f64) {
        (self.watts - self.gained, self.watts + self.lost)
    }

    /// The gear by the speed told, if his power bears it out.
    fn borne_out(&self, assumed: f64, trainer: &TrainerFigures) -> Option<f64> {
        let (least, most) = self.had();
        self.told.filter(|told| {
            let takes = self.takes(*told);
            (self.is_held || *told <= assumed)
                && self.brakes(*told, trainer)
                && most <= STRONGEST * takes
                && WEAKEST * takes <= least
        })
    }

    /// Between which gears the real one is if the brake makes just what it is told. One that makes more of it seems
    /// to have a harder gear, and one that makes less an easier. But every order then brings as much more, or
    /// less: how fast the wheel can be is asked for the sake of that, so it comes to the same. What the brake
    /// takes by itself only makes the hardest harder.
    fn between(&self, assumed: f64, trainer: &TrainerFigures) -> (f64, f64) {
        if let Some(told) = self.borne_out(assumed, trainer) {
            return (told, told);
        }
        let (least, most) = self.had();
        let easiest = self.takes_so_much(least, trainer.least_force);
        let easiest = if self.brakes(easiest, trainer) {
            easiest
        } else {
            0.0
        };
        let hardest = self.takes_so_much(most, 0.0);
        (easiest, hardest.max(self.told.unwrap_or(0.0)))
    }

    /// The real gear, as far as it can be told: the one that is assumed if it may be that one. None if
    /// this says nothing.
    fn gear(&self, assumed: f64, trainer: &TrainerFigures) -> Option<f64> {
        let behind = self.changed * BEHIND / self.seconds / self.turns;
        let longer = self.told.map(|told| told - behind);
        let longer = longer.filter(|metres| self.is_pushed && *metres > LONGER * assumed);
        if self.gained > STORED * self.watts {
            // He gains speed: however heavy the wheel is, his legs drive it.
            return longer;
        }
        if let Some(told) = self.borne_out(assumed, trainer) {
            return Some(told);
        }
        let (least, most) = self.had();
        let at_most = self.longest(most).max(self.told.unwrap_or(0.0));
        if at_most < assumed {
            return Some(at_most);
        }
        // One that tells a speed may as well have a strong brake.
        let shortest = self.shortest(least, trainer);
        let says = self.told.is_none() && self.brakes(shortest, trainer);
        let at_least = says.then(|| shortest.max(assumed));
        longer.or(at_least)
    }
}

fn mean(readings: &[Driven], of: impl Fn(&Driven) -> f64) -> f64 {
    readings.iter().map(of).sum::<f64>() / readings.len() as f64
}

/// How far the trim may go either way.
const RANGE: (f64, f64) = (0.6, MOST_OFF);
/// How fast it goes there, per second.
const PACE: f64 = 0.01;
/// Length of a comparison.
const WINDOW_MS: u64 = 5000;
const LEAST_SAMPLES: usize = 4;
/// Longest gap between two readings of one comparison, and of one stretch.
const GAP_MS: u64 = 2000;
/// Largest change of cadence in one.
const STEADY: f32 = 6.0;
/// Largest change of the expected load in one.
const STEADY_LOAD: f64 = 1.15;
/// Less than this is not compared, in watts: a KICKR CORE 2 told to simulate a level
/// road without any resistance still took 90 to 110 W at 90 rpm.
const LEAST_POWER: f64 = 110.0;
/// Weight of a comparison once there have been some.
const LEAST_WEIGHT: f64 = 0.1;
/// Below this cadence nothing is compared.
const LEAST_CADENCE: f64 = 50.0;
/// What a healthy trainer and power meter can differ by.
const BELIEVABLE: core::ops::RangeInclusive<f64> = 0.33..=3.0;

/// One comparison of the power meter with what the trainer was asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimReading {
    /// Average power the road told to the trainer takes, in watts.
    pub expected: f64,
    /// Average power measured, without what went into the flywheel.
    pub measured: f64,
    /// Where the trim is going, after this.
    pub trim: f64,
}

#[derive(Debug, Clone, Copy)]
struct Taken {
    watts: f64,
    cadence: f32,
    speed: f64,
    expected: f64,
    at: Instant,
}

/// What the forces of the road are multiplied by so that the pedals feel them.
#[derive(Debug, Clone, Default)]
pub(super) struct Trim {
    /// Mass of the trainer's flywheel, in kg.
    flywheel: f64,
    /// Logarithms of what is learned and what is applied.
    learned: f64,
    applied: f64,
    comparisons: u32,
    window: Vec<Taken>,
    /// The trainer is asked for something else than the road: nothing to compare.
    pub(super) is_frozen: bool,
    pub(super) reading: Option<TrimReading>,
}

impl Trim {
    pub(super) fn new(flywheel: f64) -> Self {
        Self {
            flywheel,
            ..Self::default()
        }
    }

    /// What was learned with another real gear in mind was about that gear and not about the
    /// trainer.
    pub(super) fn begin_anew(&mut self) {
        *self = Self::new(self.flywheel);
    }

    pub(super) fn factor(&self) -> f64 {
        self.applied.exp()
    }

    /// Goes on towards what was learned.
    pub(super) fn advance(&mut self, millis: u64) {
        let most = PACE * millis as f64 / 1000.0;
        self.applied += (self.learned - self.applied).clamp(-most, most);
    }

    /// A power, with the speed of the trainer's wheel and the power expected there.
    pub(super) fn power(
        &mut self,
        watts: Watts,
        cadence: Option<Rpm>,
        expected: Option<(f64, f64)>,
        at: Instant,
    ) {
        let (Some(cadence), Some((speed, expected))) = (cadence, expected) else {
            self.window.clear();
            return;
        };
        let taken = Taken {
            watts: watts.as_f64(),
            cadence: cadence.0,
            speed,
            expected,
            at,
        };
        if self.is_frozen
            || watts.0 <= 0
            || f64::from(cadence.0) < LEAST_CADENCE
            || !self.fits(&taken)
        {
            self.window.clear();
        }
        if self.is_frozen || watts.0 <= 0 || f64::from(cadence.0) < LEAST_CADENCE {
            return;
        }
        self.window.push(taken);
        let (first, last) = (self.window[0], taken);
        let millis = last.at.millis_since(first.at);
        if millis < WINDOW_MS || self.window.len() < LEAST_SAMPLES {
            return;
        }
        // The trainer needs a moment to follow, so the first readings are of the load
        // before only if it changed: then the window began anew.
        let average = |of: fn(&Taken) -> f64| {
            self.window.iter().map(of).sum::<f64>() / self.window.len() as f64
        };
        let speeding_up = self.flywheel * (last.speed.powi(2) - first.speed.powi(2))
            / 2.0
            / (millis as f64 / 1000.0);
        let measured = average(|taken| taken.watts) - speeding_up;
        let expected = average(|taken| taken.expected);
        self.window.clear();
        self.window.push(taken);
        if expected < LEAST_POWER || !BELIEVABLE.contains(&(measured / expected)) {
            return;
        }
        self.comparisons += 1;
        let weight = (1.0 / f64::from(self.comparisons + 1)).max(LEAST_WEIGHT);
        let missing = (expected / measured).ln();
        self.learned =
            (self.learned + weight * (missing - self.learned)).clamp(RANGE.0.ln(), RANGE.1.ln());
        self.reading = Some(TrimReading {
            expected,
            measured,
            trim: self.learned.exp(),
        });
    }

    /// Whether a reading belongs to the comparison under way.
    fn fits(&self, taken: &Taken) -> bool {
        let is_recent = self
            .window
            .last()
            .is_none_or(|last| taken.at.millis_since(last.at) <= GAP_MS);
        is_recent
            && self.window.iter().all(|other| {
                let load = taken.expected.max(1.0) / other.expected.max(1.0);
                (taken.cadence - other.cadence).abs() <= STEADY
                    && (1.0 / STEADY_LOAD..=STEADY_LOAD).contains(&load)
            })
    }
}
