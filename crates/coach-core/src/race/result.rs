//! Who is where: the order of a race, while it goes on and when it is over.

use serde::{Deserialize, Serialize};

/// A rider of a race: the person on the trainer, or a bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiderId {
    /// The one on the trainer.
    Human,
    /// A bot, by its place in [`ResolvedRace::bots`](super::resolve::ResolvedRace::bots),
    /// from 0.
    Bot(usize),
}

impl RiderId {
    /// The rider at this place in the lists of a race: the human first, then the bots.
    pub(super) fn at(index: usize) -> Self {
        index.checked_sub(1).map_or(Self::Human, Self::Bot)
    }

    pub(super) fn index(self) -> usize {
        match self {
            Self::Human => 0,
            Self::Bot(bot) => bot.saturating_add(1),
        }
    }
}

/// A rider's place in the race.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ranked {
    /// From 1. Those who crossed the line at the very same time share a place.
    pub rank: usize,
    /// Who it is.
    pub rider: RiderId,
    /// His time in seconds, if he has finished.
    pub time_s: Option<f64>,
    /// Where he is, in metres from the beginning of the course.
    pub distance_m: f64,
}

/// The order of these riders, given with their times and distances: who has finished by
/// time, and after them the others by how far they have come.
pub(super) fn ranking(riders: impl Iterator<Item = (RiderId, Option<f64>, f64)>) -> Vec<Ranked> {
    let mut ranking: Vec<Ranked> = riders
        .map(|(rider, time_s, distance_m)| Ranked {
            rank: 0,
            rider,
            time_s,
            distance_m,
        })
        .collect();
    let time = |ranked: &Ranked| ranked.time_s.unwrap_or(f64::INFINITY);
    let distance = |ranked: &Ranked| {
        // Past the line it no longer counts.
        ranked.time_s.map_or(ranked.distance_m, |_| 0.0)
    };
    ranking.sort_by(|a, b| {
        let by_time = time(a).total_cmp(&time(b));
        by_time.then(distance(b).total_cmp(&distance(a)))
    });
    let mut before: Option<(usize, f64, f64)> = None;
    for (index, ranked) in ranking.iter_mut().enumerate() {
        let here = (time(ranked), distance(ranked));
        let rank = match before {
            Some((rank, time_s, distance_m)) if (time_s, distance_m) == here => rank,
            _ => index + 1,
        };
        ranked.rank = rank;
        before = Some((rank, here.0, here.1));
    }
    ranking
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_time_and_then_by_distance() {
        let riders = [
            (RiderId::Human, None, 900.0),
            (RiderId::Bot(0), Some(61.5), 1010.0),
            (RiderId::Bot(1), Some(60.0), 1005.0),
            (RiderId::Bot(2), None, 950.0),
            (RiderId::Bot(3), Some(61.5), 1002.0),
        ];
        let found: Vec<_> = ranking(riders.into_iter())
            .iter()
            .map(|ranked| (ranked.rank, ranked.rider))
            .collect();
        assert_eq!(
            found,
            [
                (1, RiderId::Bot(1)),
                (2, RiderId::Bot(0)),
                (2, RiderId::Bot(3)),
                (4, RiderId::Bot(2)),
                (5, RiderId::Human),
            ]
        );
    }

    #[test]
    fn an_index_is_a_rider_and_back() {
        for index in 0..4 {
            assert_eq!(RiderId::at(index).index(), index);
        }
        assert_eq!(RiderId::at(0), RiderId::Human);
    }
}
