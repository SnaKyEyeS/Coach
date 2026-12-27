//! What happens in a race, told as it is seen from outside.

use serde::{Deserialize, Serialize};

use super::groups::Groups;
use super::result::RiderId;
use super::sight::Seen;

/// A change that lasts less than this, in seconds, is none: two groups pull apart and come
/// together again.
const LASTING: u32 = 5;

/// Fewer riders than this are no bunch.
const SMALLEST_BUNCH: usize = 3;

/// Something that happened.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// When, in seconds since the start of the race: since the flag, after a roll-out.
    pub time_s: f64,
    /// Where the rider was, in metres from the beginning of the course.
    pub distance_m: f64,
    /// Who.
    pub rider: RiderId,
    /// What.
    pub kind: EventKind,
}

impl Event {
    /// Whether it may have happened in a race of so many riders between these places until `now_s`:
    /// as it is read from a file.
    pub(super) fn is_sound(&self, riders: usize, road: (f64, f64), now_s: f64) -> bool {
        let is_rank = match self.kind {
            EventKind::Finished(rank) => (1..=riders).contains(&rank),
            _ => true,
        };
        is_rank
            && self.rider.index() < riders
            && (0.0..=now_s).contains(&self.time_s)
            && (road.0..=road.1).contains(&self.distance_m)
    }
}

/// What can happen to a rider. The bunch is all riders at the start, and from then on where
/// most of those are who were in it; once fewer than three are left of it there is none, and
/// nobody is away or dropped any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// He tries to get away.
    Attack,
    /// He is ahead of the bunch.
    Away,
    /// He was ahead, and the bunch has him back.
    Caught,
    /// He could not stay with the bunch.
    Dropped,
    /// He was behind, and is in the bunch again.
    Back,
    /// He crossed the line, and this is his place.
    Finished(usize),
}

/// Where a rider is, seen from the bunch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Standing {
    Ahead,
    In,
    Behind,
}

/// What was seen last of a rider.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    standing: Standing,
    /// For how many seconds he has been somewhere else.
    changed_for: u32,
    attacks: bool,
}

/// Somebody who watches the race.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    riders: Vec<Known>,
}

impl Watch {
    /// All together, as at the start.
    pub(super) fn new(riders: usize) -> Self {
        let together = Known {
            standing: Standing::In,
            changed_for: 0,
            attacks: false,
        };
        Self {
            riders: vec![together; riders],
        }
    }

    /// Whether it watched so many riders: as it is read from a file.
    pub(super) fn is_sound(&self, riders: usize) -> bool {
        self.riders.len() == riders && self.riders.iter().all(|known| known.changed_for < LASTING)
    }

    /// Looks at the road, once a second, and tells what is new.
    pub(super) fn look(&mut self, time_s: f64, riders: &[Seen], groups: &Groups) -> Vec<Event> {
        let mut events = Vec::new();
        let mut tell = |index: usize, kind: EventKind| {
            events.push(Event {
                time_s,
                distance_m: riders[index].place.along_m,
                rider: RiderId::at(index),
                kind,
            });
        };
        for (index, (known, seen)) in self.riders.iter_mut().zip(riders).enumerate() {
            if seen.attacks && !known.attacks {
                tell(index, EventKind::Attack);
            }
            known.attacks = seen.attacks;
        }
        // From the first arrival on, what is left on the road is no longer the bunch.
        let has_finish = riders.iter().any(|seen| seen.is_home);
        let Some(bunch) = self.bunch(groups).filter(|_| !has_finish) else {
            return events;
        };
        for (index, known) in self.riders.iter_mut().enumerate() {
            let Some(group) = groups.of(index) else {
                continue;
            };
            let standing = match group.cmp(&bunch) {
                core::cmp::Ordering::Less => Standing::Ahead,
                core::cmp::Ordering::Equal => Standing::In,
                core::cmp::Ordering::Greater => Standing::Behind,
            };
            if standing == known.standing {
                known.changed_for = 0;
                continue;
            }
            known.changed_for += 1;
            if known.changed_for < LASTING {
                continue;
            }
            match (known.standing, standing) {
                (_, Standing::Ahead) => tell(index, EventKind::Away),
                (_, Standing::Behind) => tell(index, EventKind::Dropped),
                (Standing::Ahead, _) => tell(index, EventKind::Caught),
                (Standing::Behind, _) => tell(index, EventKind::Back),
                (Standing::In, _) => {}
            }
            known.standing = standing;
            known.changed_for = 0;
        }
        events
    }

    /// Where the bunch is now: the group with the most of those who were in it, if they are
    /// still enough for one.
    fn bunch(&self, groups: &Groups) -> Option<usize> {
        let of_it = |group: &Vec<usize>| {
            let was_in = |rider: &&usize| {
                let known = self.riders.get(**rider);
                known.is_some_and(|known| known.standing == Standing::In)
            };
            group.iter().filter(was_in).count()
        };
        let counts = groups.all().iter().map(of_it).enumerate();
        // Of several the foremost, which `max_by_key` finds from the back.
        let (bunch, count) = counts.rev().max_by_key(|(_, count)| *count)?;
        (count >= SMALLEST_BUNCH).then_some(bunch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::shelter::Place;

    /// Riders in one line at these distances, looked at for some seconds.
    fn look(watch: &mut Watch, seconds: u32, along: &[f64]) -> Vec<(usize, EventKind)> {
        let riders: Vec<_> = along
            .iter()
            .map(|&along_m| Seen {
                place: Place {
                    along_m,
                    aside_m: 0.0,
                },
                speed: 10.0,
                gaining: 0.0,
                falls_back: false,
                comes_through: false,
                attacks: false,
                stands: false,
                is_home: false,
            })
            .collect();
        let mut order: Vec<_> = (0..riders.len()).collect();
        order.sort_by(|a, b| along[*b].total_cmp(&along[*a]));
        let groups = Groups::new(&order, &riders);
        (0..seconds)
            .flat_map(|_| watch.look(0.0, &riders, &groups))
            .map(|event| (event.rider.index(), event.kind))
            .collect()
    }

    #[test]
    fn away_and_caught_dropped_and_back() {
        let mut watch = Watch::new(4);
        let together = [100.0, 97.0, 94.0, 91.0];
        assert_eq!(look(&mut watch, 10, &together), []);
        let alone = [150.0, 97.0, 94.0, 91.0];
        // Not at once.
        assert_eq!(look(&mut watch, 4, &alone), []);
        assert_eq!(look(&mut watch, 10, &alone), [(0, EventKind::Away)]);
        assert_eq!(look(&mut watch, 10, &together), [(0, EventKind::Caught)]);
        let behind = [100.0, 97.0, 94.0, 50.0];
        assert_eq!(look(&mut watch, 10, &behind), [(3, EventKind::Dropped)]);
        assert_eq!(look(&mut watch, 10, &together), [(3, EventKind::Back)]);
    }

    #[test]
    fn the_bunch_stays_the_bunch_until_too_few_are_left() {
        let mut watch = Watch::new(7);
        let three_ahead = [150.0, 147.0, 144.0, 94.0, 91.0, 88.0, 85.0];
        assert_eq!(look(&mut watch, 10, &three_ahead).len(), 3);
        // One of the four falls behind: those ahead are as many now, and still only ahead.
        let one_less = [150.0, 147.0, 144.0, 94.0, 91.0, 88.0, 50.0];
        let found = look(&mut watch, 10, &one_less);
        assert_eq!(found, [(6, EventKind::Dropped)]);
        // Two are no bunch.
        let scattered = [150.0, 147.0, 144.0, 94.0, 91.0, 70.0, 50.0];
        assert_eq!(look(&mut watch, 10, &scattered), []);
    }
}
