//! The rider in a race: the [`Race`] with what the ride and its journal need of it.
//!
//! The race is given the time ridden and the power that counts, and nothing else: it stands
//! still before the start and in a pause, and goes on from the very same state. A long time at
//! once, after a stall of the computer, is ridden step by step like any other.
//!
//! What it is given is written down whenever it changes. How the time is cut into calls makes
//! no difference to a race, so that is enough to ride it again to the last bit.

use std::sync::Arc;
use std::time::Duration;

use coach_core::physics::RidingParameters;
use coach_core::race::events::Event;
use coach_core::race::race::{HumanView, LONGEST_CALL, Race};
use coach_core::race::result::{Ranked, RiderId};
use coach_core::units::{Metres, Watts};
use coach_record::journal::{
    BicycleRecord, Body, RaceEventRecord, RacePlaceRecord, RaceRecord, rider_number,
};

use crate::mode::RaceRide;
use crate::snapshot::{RaceGroup, RaceStage, RaceStatus};

#[derive(Debug, Clone)]
pub(super) struct Racing {
    race: Race,
    /// As the journal has it in its head.
    record: RaceRecord,
    /// Length of a lap.
    lap_m: f64,
    /// The power it is ridden at, as the journal has it. Before the first it is none.
    given: Option<Watts>,
    /// How many of its events the journal has.
    events_told: usize,
    status: Arc<RaceStatus>,
    /// For the journal.
    records: Vec<Body>,
}

impl Racing {
    /// At the start. None if the race cannot be ridden on its course.
    pub(super) fn new(ride: &RaceRide, rider: RidingParameters) -> Option<Self> {
        let race = Race::new(&ride.race, ride.course.as_ref().clone(), rider);
        if !race.is_sound() {
            return None;
        }
        let record = RaceRecord {
            seed: ride.race.seed,
            finish_m: ride.race.finish_m,
            road_width_m: ride.race.road_width_m,
            roll_out: ride.race.roll_out.map(Into::into),
            course_digest: race.course_digest(),
            start_m: race.human().along_m,
            rider: BicycleRecord::from(rider),
            bots: ride.race.bots.iter().map(Into::into).collect(),
        };
        let lap_m = ride.course.length().0;
        Some(Self {
            status: Arc::new(look(&race, lap_m, None)),
            race,
            record,
            lap_m,
            given: None,
            events_told: 0,
            records: Vec::new(),
        })
    }

    pub(super) fn human(&self) -> HumanView {
        self.race.human()
    }

    pub(super) fn status(&self) -> Arc<RaceStatus> {
        Arc::clone(&self.status)
    }

    pub(super) fn record(&self) -> RaceRecord {
        self.record.clone()
    }

    /// Rides on for the time that has `passed` since the ride time `from`.
    pub(super) fn advance(&mut self, power: Watts, from: Duration, passed: Duration) {
        if passed.is_zero() {
            // An event may still have to be told, in a ride that is carried on.
            self.tell_events();
            return;
        }
        let power = power.max(Watts(0));
        if self.given.unwrap_or_default() != power {
            self.given = Some(power);
            self.records.push(Body::RacePower {
                // The ride time of a ride without steps is in whole milliseconds, as is the
                // clock.
                from_ms: u64::try_from(from.as_millis()).unwrap_or(u64::MAX),
                w: power.0,
            });
        }
        self.ride(passed);
        self.tell_events();
        self.look_again();
    }

    /// At the power given last.
    fn ride(&mut self, mut passed: Duration) {
        let power = self.given.unwrap_or_default();
        while !passed.is_zero() {
            let part = passed.min(LONGEST_CALL);
            self.race.advance(power, part);
            passed -= part;
        }
    }

    fn tell_events(&mut self) {
        let events = self.race.events();
        let new = events.get(self.events_told..).unwrap_or_default();
        let told = new.iter().map(|event| Body::RaceEvent(event.into()));
        self.records.extend(told);
        self.events_told = events.len();
    }

    /// The race ends as it stands: who has not finished has no time.
    pub(super) fn end(&mut self) {
        self.race.end();
        self.look_again();
        self.records.push(Body::RaceResult {
            riders: self.race.ranking().iter().map(Into::into).collect(),
        });
    }

    pub(super) fn take_records(&mut self) -> Vec<Body> {
        core::mem::take(&mut self.records)
    }

    pub(super) fn place_record(&self) -> Body {
        let human = self.race.human();
        let rounded = |value: f64, parts: f64| (value * parts).round() / parts;
        Body::RacePlace(RacePlaceRecord {
            is_neutral: self.status.roll_out.is_some(),
            rank: self.status.rank,
            shelter: rounded(human.shelter, 1000.0),
            stance: human.stance.into(),
            wheel: human.wheel.map(|wheel| rider_number(wheel.rider)),
            gap_m: human.wheel.map(|wheel| rounded(wheel.gap_m, 100.0)),
            pushed_j: rounded(human.pushed_j, 10.0),
            braked_j: rounded(human.braked_j, 10.0),
        })
    }

    fn look_again(&mut self) {
        self.status = Arc::new(look(&self.race, self.lap_m, Some(&self.status)));
    }

    // ---- Riding it again ---------------------------------------------------------------

    /// Rides on at the power that the journal has told last.
    pub(super) fn ride_again(&mut self, passed: Duration) {
        if !passed.is_zero() {
            self.ride(passed);
            self.look_again();
        }
    }

    /// The journal says that it is ridden at this power from here on.
    pub(super) fn is_given(&mut self, power: Watts) {
        self.given = Some(power);
    }

    /// The journal has this event. Returns whether the race has it, too.
    pub(super) fn has_told(&mut self, event: &RaceEventRecord) -> bool {
        let mut events = self.race.events().iter();
        let index = events.position(|known| RaceEventRecord::from(known) == *event);
        if let Some(index) = index {
            self.events_told = self.events_told.max(index + 1);
        }
        index.is_some()
    }
}

/// The race as it stands, for whoever shows it. What has not changed since the last look
/// stays the same list.
fn look(race: &Race, lap_m: f64, before: Option<&RaceStatus>) -> RaceStatus {
    let human = race.human();
    let riders = race.riders();
    let me = riders
        .iter()
        .find(|rider| rider.ranked.rider == RiderId::Human);
    let is_home = me.is_some_and(|me| me.ranked.time_s.is_some());
    let my_gap_s = me.map_or(0.0, |me| me.gap_s);
    let mut groups: Vec<RaceGroup> = Vec::new();
    // Those on the road, the foremost first: the order of the ranking, for who has finished is
    // in no group.
    for rider in &riders {
        let Some(group) = rider.group else { continue };
        let is_me = rider.ranked.rider == RiderId::Human;
        let ahead_s = my_gap_s - rider.gap_s;
        match groups.get_mut(group) {
            Some(known) => {
                known.size += 1;
                known.has_me |= is_me;
                // The last of those ahead is the one to reach.
                if !known.has_me && ahead_s > 0.0 {
                    known.ahead_s = ahead_s;
                }
            }
            None => groups.push(RaceGroup {
                ahead_s,
                size: 1,
                has_me: is_me,
                place: Metres(rider.ranked.distance_m),
            }),
        }
    }
    for group in groups.iter_mut().filter(|group| group.has_me) {
        group.ahead_s = 0.0;
    }
    let laps = (race.finish_m() / lap_m).round().max(1.0) as u32;
    let lap = (human.along_m / lap_m).floor().max(0.0) as u32 + 1;
    let finished = riders.iter().map(|rider| rider.ranked);
    let result: Vec<Ranked> = finished.filter(|ranked| ranked.time_s.is_some()).collect();
    let roll_out = race.roll_out();
    let neutral_m = roll_out.map_or(0.0, |car| car.left_m);
    let kept_events = before.filter(|before| before.events.len() == race.events().len());
    let kept_result = before.filter(|before| before.result.len() == result.len());
    RaceStatus {
        stage: if race.is_over() {
            RaceStage::Over
        } else if is_home {
            RaceStage::Finished
        } else {
            RaceStage::Racing
        },
        roll_out,
        lead_car: race.lead_car(),
        began: race.began(),
        start: Metres(race.start_m()),
        lap: lap.min(laps),
        laps,
        place: Metres(human.along_m),
        length: Metres(race.finish_m()),
        left: Metres((race.finish_m() - neutral_m - human.along_m).max(0.0)),
        rank: me.map_or(riders.len(), |me| me.ranked.rank),
        shelter: human.shelter,
        stance: human.stance,
        wheel: human.wheel,
        groups,
        events: kept_events.map_or_else(
            || Arc::<[Event]>::from(race.events()),
            |before| Arc::clone(&before.events),
        ),
        result: kept_result.map_or_else(|| result.into(), |before| Arc::clone(&before.result)),
        riders,
    }
}
