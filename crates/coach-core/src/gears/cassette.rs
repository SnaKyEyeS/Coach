//! The gears a rider steps through.

use core::fmt;

use crate::model::Gearing;

/// A chainring and a sprocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Gear {
    /// Teeth of the chainring.
    pub front: u8,
    /// Teeth of the sprocket.
    pub rear: u8,
}

impl Gear {
    /// Turns of the wheel for one of the cranks.
    #[must_use]
    pub fn ratio(self) -> f64 {
        f64::from(self.front) / f64::from(self.rear.max(1))
    }
}

impl fmt::Display for Gear {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} × {}", self.front, self.rear)
    }
}

/// A step in ratio smaller than this when the chainring changes is not worth it: it
/// costs this much, and is only taken if there is no other way.
const LEAST_STEP: f64 = 1.05;
const NO_STEP: f64 = 10.0;
/// Of so many sprockets one is left out at each end where the chain would run crossed: two
/// of a cassette of ten to thirteen.
const SPROCKETS_FOR_ONE_CROSSED: usize = 5;

/// The combinations of chainrings and sprockets, and the sequence of the synchronised
/// shift through them.
///
/// The sequence follows from the teeth by one rule, for any number of chainrings; with one
/// it is the cassette.
///
/// The sequence goes from the easiest gear to the hardest, each harder than the one before.
/// It has not every combination: on two chainrings many are nearly the same, and in the order
/// of their ratios the chain would jump from ring to ring at nearly every shift. As with
/// an electronic synchronised shift, the sprockets are gone through on one ring, then
/// the ring changes together with the sprockets so that the step is one like the others,
/// and it goes on there. Where the ring changes is chosen so that the steps are as even
/// as possible: the least sum of their squares, as logarithms. Left out are the gears in
/// which the chain would run crossed, as an electronic shift does: the smallest sprockets on
/// a ring that has a larger one beside it, and the largest on one that has a smaller one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gears {
    /// Teeth, the smallest first; never empty.
    rings: Vec<u8>,
    sprockets: Vec<u8>,
    /// Never empty.
    sequence: Vec<Gear>,
}

impl Gears {
    /// The gears of these chainrings and sprockets. Where there are none, one of a
    /// single tooth.
    #[must_use]
    pub fn new(gearing: &Gearing) -> Self {
        let sorted = |teeth: &[u8]| {
            let mut teeth: Vec<u8> = teeth.iter().copied().filter(|&t| t > 0).collect();
            teeth.sort_unstable();
            teeth.dedup();
            if teeth.is_empty() {
                teeth.push(1);
            }
            teeth
        };
        let (rings, sprockets) = (sorted(&gearing.chainrings), sorted(&gearing.sprockets));
        // Ring by ring, each from its easiest gear.
        let all: Vec<(usize, usize, Gear)> = rings
            .iter()
            .enumerate()
            .flat_map(|(ring, &front)| {
                let by_ease = sprockets.iter().rev().enumerate();
                by_ease.map(move |(place, &rear)| (ring, place, Gear { front, rear }))
            })
            .collect();
        let left_out = sprockets.len() / SPROCKETS_FOR_ONE_CROSSED;
        let is_crossed = |ring: usize, place: usize| {
            let (is_smallest, is_largest) = (ring == 0, ring + 1 == rings.len());
            (!is_largest && place + left_out >= sprockets.len())
                || (!is_smallest && place < left_out)
        };
        // For each gear, the most even way to it from the easiest: the sum of the
        // squared steps, and the gear before.
        let mut ways: Vec<Option<(f64, usize)>> = vec![None; all.len()];
        if let Some(first) = ways.first_mut() {
            *first = Some((0.0, 0));
        }
        for (to, &(ring, place, gear)) in all.iter().enumerate().skip(1) {
            if is_crossed(ring, place) {
                continue;
            }
            ways[to] = all[..to]
                .iter()
                .enumerate()
                .filter(|&(_, &(from_ring, from_place, from))| {
                    let is_next = from_ring == ring && from_place + 1 == place;
                    let changes_ring = from_ring + 1 == ring && gear.ratio() > from.ratio();
                    is_next || changes_ring
                })
                .filter_map(|(from, &(_, _, gear_before))| {
                    let step = gear.ratio() / gear_before.ratio();
                    let is_small = step < LEAST_STEP && gear_before.front != gear.front;
                    let cost = if is_small { NO_STEP } else { step.ln().powi(2) };
                    Some((ways[from]?.0 + cost, from))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
        }
        let mut sequence = Vec::new();
        let mut at = all.len().checked_sub(1);
        while let Some(index) = at {
            sequence.push(all[index].2);
            at = ways[index].map(|(_, before)| before).filter(|_| index > 0);
        }
        sequence.reverse();
        Self {
            rings,
            sprockets,
            sequence,
        }
    }

    /// How many chainrings there are.
    pub(super) fn chainrings(&self) -> usize {
        self.rings.len()
    }

    /// The sequence, the easiest gear first.
    #[must_use]
    pub fn all(&self) -> &[Gear] {
        &self.sequence
    }

    /// Whether there is this combination.
    pub(super) fn has(&self, gear: Gear) -> bool {
        self.rings.contains(&gear.front) && self.sprockets.contains(&gear.rear)
    }

    pub(super) fn position(&self, gear: Gear) -> Option<usize> {
        self.sequence.iter().position(|&other| other == gear)
    }

    /// The next gear of the sequence, harder or easier; also from one beside it.
    pub(super) fn next(&self, gear: Gear, is_up: bool) -> Option<Gear> {
        let mut gears = self.sequence.iter().copied();
        if is_up {
            gears.find(|other| other.ratio() > gear.ratio())
        } else {
            gears.rfind(|other| other.ratio() < gear.ratio())
        }
    }

    /// The next sprocket on the same chainring, harder or easier.
    pub(super) fn rear(&self, gear: Gear, is_up: bool) -> Option<Gear> {
        let rear = neighbour(&self.sprockets, gear.rear, !is_up)?;
        Some(Gear { rear, ..gear })
    }

    /// The next chainring with the same sprocket, larger or smaller.
    pub(super) fn front(&self, gear: Gear, is_up: bool) -> Option<Gear> {
        let front = neighbour(&self.rings, gear.front, is_up)?;
        Some(Gear { front, ..gear })
    }

    /// The gear of the sequence whose ratio is nearest to this one.
    pub(super) fn nearest(&self, ratio: f64) -> Gear {
        let off = |gear: &Gear| (gear.ratio() / ratio.max(1e-3)).ln().abs();
        let mut nearest = self.sequence[0];
        for &gear in &self.sequence {
            if off(&gear) < off(&nearest) {
                nearest = gear;
            }
        }
        nearest
    }
}

/// The next larger or smaller of some sorted numbers of teeth.
fn neighbour(teeth: &[u8], of: u8, is_larger: bool) -> Option<u8> {
    let mut teeth = teeth.iter().copied();
    if is_larger {
        teeth.find(|&other| other > of)
    } else {
        teeth.rfind(|&other| other < of)
    }
}
