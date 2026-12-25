//! What a journal tells of a race that was ridden.

use crate::journal::{
    Body, PositionRecord, RaceEventKind, RaceEventRecord, RaceRankRecord, RaceRecord, TravelRecord,
};

/// The number of the person on the trainer among the riders. The others count from 1, as in
/// the head of the journal.
pub const PERSON: usize = 0;

/// What came of a race.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RiddenRace {
    /// Everything that happened, in the order of time.
    pub events: Vec<RaceEventRecord>,
    /// How everybody has done, the first one first. Of a ride that was not ended by the rider
    /// only those who had crossed the line are known, and himself.
    pub result: Vec<RaceRankRecord>,
    /// Whether that is everybody, as it is written when the rider ends the ride.
    pub is_whole: bool,
}

impl RiddenRace {
    /// How the person has done; none if the journal does not say.
    #[must_use]
    pub fn person(&self) -> Option<&RaceRankRecord> {
        self.result.iter().find(|ranked| ranked.rider == PERSON)
    }
}

/// It on its way through the journal.
#[derive(Debug, Clone, Default)]
pub(super) struct Telling {
    events: Vec<RaceEventRecord>,
    result: Option<Vec<RaceRankRecord>>,
    /// The person's place in the race, and how far he had ridden.
    rank: Option<usize>,
    ridden_m: f64,
}

impl Telling {
    pub(super) fn take(&mut self, body: &Body) {
        match body {
            Body::RaceEvent(event) => self.events.push(*event),
            Body::RacePlace(place) => self.rank = Some(place.rank),
            Body::RaceResult { riders } => self.result = Some(riders.clone()),
            Body::Position(PositionRecord { distance_m, .. })
            | Body::Travel(TravelRecord { distance_m, .. }) => self.ridden_m = *distance_m,
            _ => {}
        }
    }

    pub(super) fn told(self, race: &RaceRecord) -> RiddenRace {
        let events = self.events;
        let is_whole = self.result.is_some();
        let result = self.result.unwrap_or_else(|| {
            let home = events
                .iter()
                .filter(|event| event.event == RaceEventKind::Finished);
            let mut result: Vec<RaceRankRecord> = home
                .filter_map(|event| {
                    Some(RaceRankRecord {
                        rider: event.rider,
                        rank: event.rank?,
                        time_s: Some(event.time_s),
                        place_m: event.place_m,
                    })
                })
                .collect();
            let is_home = result.iter().any(|ranked| ranked.rider == PERSON);
            result.extend(self.rank.filter(|_| !is_home).map(|rank| RaceRankRecord {
                rider: PERSON,
                rank,
                time_s: None,
                place_m: race.start_m + self.ridden_m,
            }));
            result
        });
        RiddenRace {
            events,
            result,
            is_whole,
        }
    }
}
