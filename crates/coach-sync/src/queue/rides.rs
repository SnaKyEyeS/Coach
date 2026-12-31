//! Which ride there is which ride here.
//!
//! A ride can be on the platform without the queue having sent it: uploaded by hand, by a
//! head unit, or through another service. So before one is sent it is looked what is there
//! of its days, and what is found in passing is noted ([`SyncQueue::note_rides`]).
//!
//! - Our own name for a ride says it for certain, whatever the clock says.
//! - Otherwise they are the same if they were ridden at the same time: nobody rides two at
//!   once. Clocks may differ by [`CLOCKS_APART`]. Of a ride that is withheld only the start is
//!   known; it counts all the same.
//! - A ride there belongs to the ride here that began nearest to it, and to no other, not
//!   even if that one has a name there already: then it is a second copy of it. Of several
//!   copies the nearest counts, and one that can be read before one that is withheld.
//!
//! What was sent keeps the name that the platform gave it, whatever else is found. A ride of
//! which the rider has said that it is not to go there stays as it is.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use coach_core::model::{EntityLink, Id, Record, Ride, SyncState};
use coach_store::{Reader, Writer};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ToSpan as _};

use super::SyncQueue;
use crate::platform::{ActivityContent, RemoteActivity};

/// Clocks of two recorders may differ by so much.
const CLOCKS_APART: SignedDuration = SignedDuration::from_mins(10);

/// When a ride here was ridden, by the clock of the rider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RideSpan {
    id: Id<Ride>,
    start: DateTime,
    length: SignedDuration,
}

impl RideSpan {
    /// That of a ride.
    #[must_use]
    pub fn of(ride: &Record<Ride>, zone: &TimeZone) -> Self {
        let facts = &ride.data.facts;
        Self {
            id: ride.id,
            start: facts.started_at.to_zoned(zone.clone()).datetime(),
            length: SignedDuration::from_secs(facts.elapsed_s.into()),
        }
    }

    /// How much later the other one began.
    fn until(&self, theirs: &RemoteActivity) -> SignedDuration {
        theirs.started_at.duration_since(self.start)
    }

    /// Whether the other one was ridden at the same time: they share half of the shorter one,
    /// with the clocks set as favourably as they may be. Without its length its start has to
    /// lie in this one.
    #[must_use]
    pub fn is_ridden_with(&self, theirs: &RemoteActivity) -> bool {
        was_ridden_with(self.length, self.until(theirs), theirs)
    }
}

/// Whether a ride of this length and one that began this much later are one.
fn was_ridden_with(ours: SignedDuration, later: SignedDuration, theirs: &RemoteActivity) -> bool {
    let length = match &theirs.content {
        ActivityContent::Open { is_ride: false, .. } => return false,
        ActivityContent::Open { elapsed_s, .. } => *elapsed_s,
        ActivityContent::Withheld { .. } => None,
    };
    let Some(length) = length.map(|seconds| SignedDuration::from_secs(seconds.into())) else {
        return (-CLOCKS_APART..=ours).contains(&later);
    };
    if later.abs() <= CLOCKS_APART {
        return true;
    }
    let later = later - CLOCKS_APART * i32::from(later.signum());
    let shared = ours.min(later + length) - later.max(SignedDuration::ZERO);
    shared > SignedDuration::ZERO && shared * 2 >= ours.min(length)
}

/// Whether two rides of a platform are one ride, as two recorders send it: by the same
/// measure by which one there is one of ours.
#[must_use]
pub fn is_one_ride(one: &RemoteActivity, other: &RemoteActivity) -> bool {
    let length = match &one.content {
        ActivityContent::Open { elapsed_s, .. } => elapsed_s.unwrap_or(0),
        ActivityContent::Withheld { .. } => 0,
    };
    let later = other.started_at.duration_since(one.started_at);
    was_ridden_with(SignedDuration::from_secs(length.into()), later, other)
}

/// A ride there that is one of ours.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    /// What it is called there.
    pub(super) remote_id: String,
    /// It has our own name: the app has sent it.
    pub(super) is_named: bool,
}

/// What a ride there says it is called here.
fn our_name(theirs: &RemoteActivity) -> Option<Id<Ride>> {
    let ActivityContent::Open { external_id, .. } = &theirs.content else {
        return None;
    };
    external_id
        .as_ref()?
        .strip_prefix("coach-ride-")?
        .parse()
        .ok()
}

/// Which of `theirs` each of `ours` is, but for those that have a name there: `named`, by
/// what they are called there.
fn pairs(
    ours: &[RideSpan],
    named: &BTreeMap<Id<Ride>, Option<String>>,
    theirs: &[RemoteActivity],
) -> BTreeMap<Id<Ride>, Found> {
    let taken: BTreeSet<&str> = named.values().flatten().map(String::as_str).collect();
    let is_free = |theirs: &&RemoteActivity| !taken.contains(theirs.id.as_str());
    let found = |theirs: &RemoteActivity, is_named| Found {
        remote_id: theirs.id.clone(),
        is_named,
    };
    let mut pairs = BTreeMap::new();
    let mut nameless = Vec::new();
    for theirs in theirs.iter().filter(is_free) {
        match our_name(theirs) {
            // One of ours that is not here any more is nobody else's.
            Some(id) if named.contains_key(&id) || ours.iter().all(|ride| ride.id != id) => {}
            Some(id) => {
                pairs.entry(id).or_insert_with(|| found(theirs, true));
            }
            None => nameless.push(theirs),
        }
    }
    let mut copies: BTreeMap<Id<Ride>, Vec<&RemoteActivity>> = BTreeMap::new();
    for theirs in nameless {
        let same = ours.iter().filter(|ride| ride.is_ridden_with(theirs));
        let nearest = same.min_by_key(|ride| (ride.until(theirs).abs(), ride.id));
        if let Some(ride) = nearest {
            copies.entry(ride.id).or_default().push(theirs);
        }
    }
    for ride in ours {
        if named.contains_key(&ride.id) || pairs.contains_key(&ride.id) {
            continue;
        }
        let copies = copies.remove(&ride.id).unwrap_or_default();
        let best = copies.into_iter().min_by_key(|theirs| {
            let is_open = matches!(theirs.content, ActivityContent::Open { .. });
            (
                Reverse(is_open),
                ride.until(theirs).abs(),
                theirs.id.clone(),
            )
        });
        if let Some(best) = best {
            pairs.insert(ride.id, found(best, false));
        }
    }
    pairs
}

/// Whether a state says that a ride was found there, and not sent.
pub(super) fn is_found(state: &SyncState) -> bool {
    let is_ride = matches!(state.entity, EntityLink::Ride(_));
    is_ride && state.remote_id.is_some() && state.last_sync.is_none()
}

/// Whether the rider has said of a ride that it is not to go there.
fn is_declined(state: &SyncState) -> bool {
    let is_there = state.last_sync.is_some() || state.remote_id.is_some();
    !is_there && state.pending.is_none() && state.last_error.is_none()
}

impl SyncQueue {
    /// The states of rides on this platform.
    fn ride_states(
        &self,
        reader: &Reader<'_>,
    ) -> Result<BTreeMap<Id<Ride>, Record<SyncState>>, coach_store::Error> {
        let states = reader.all::<SyncState>()?.into_iter();
        Ok(states
            .filter(|state| state.data.target == self.key())
            .filter_map(|state| match state.data.entity {
                EntityLink::Ride(id) => Some((id, state)),
                _ => None,
            })
            .collect())
    }

    /// Which rides here are among `theirs`, but for those that are known to be there.
    pub(super) fn found_rides(
        &self,
        reader: &Reader<'_>,
        theirs: &[RemoteActivity],
        (first, last): (Date, Date),
    ) -> Result<BTreeMap<Id<Ride>, Found>, coach_store::Error> {
        // The day of a ride may be another there.
        let (first, last) = (first.saturating_sub(1.day()), last.saturating_add(1.day()));
        let rides = reader.rides_between(first, last)?;
        let ours: Vec<RideSpan> = rides
            .iter()
            .map(|ride| RideSpan::of(ride, &self.zone))
            .collect();
        let named = self
            .ride_states(reader)?
            .into_iter()
            .filter(|(_, state)| state.data.last_sync.is_some() || state.data.remote_id.is_some())
            .map(|(id, state)| (id, state.data.remote_id))
            .collect();
        Ok(pairs(&ours, &named, theirs))
    }

    /// Notes which rides here are there already, though the app has not sent them: `theirs`
    /// is everything there from `first` to `last`. What waits of them need not be sent any
    /// more. One that was found so earlier, and is not there now, is forgotten: it can be sent
    /// again. Returns how many were noted.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn note_rides(
        &self,
        theirs: &[RemoteActivity],
        first: Date,
        last: Date,
    ) -> Result<usize, coach_store::Error> {
        self.store.write(|writer| {
            self.forget_rides(writer, theirs, first, last)?;
            let found = self.found_rides(writer, theirs, (first, last))?;
            let mut count = 0;
            for (ride, found) in found {
                let mut state = self.state(writer, EntityLink::Ride(ride))?;
                let is_new = writer.sync_state(self.key(), state.entity)?.is_none();
                if !is_new && is_declined(&state) {
                    continue;
                }
                let attempts = state.pending.as_ref().map_or(0, |pending| pending.attempts);
                self.is_there(writer, &mut state, found, attempts > 0);
                self.note_annotations(writer, &mut state)?;
                writer.set_sync_state(state)?;
                count += 1;
            }
            Ok(count)
        })
    }

    /// Notes in the state of a ride what was found there. `was_tried`: the app has tried to
    /// send it, so one with our name is from that.
    pub(super) fn is_there(
        &self,
        writer: &Writer<'_>,
        state: &mut SyncState,
        found: Found,
        was_tried: bool,
    ) {
        state.last_sync = (found.is_named && was_tried).then(|| writer.now());
        state.remote_id = Some(found.remote_id);
        state.pending = None;
        state.last_error = None;
    }

    /// Forgets the rides that were found there and are gone by now.
    fn forget_rides(
        &self,
        writer: &mut Writer<'_>,
        theirs: &[RemoteActivity],
        first: Date,
        last: Date,
    ) -> Result<(), coach_store::Error> {
        for (id, state) in self.ride_states(writer)? {
            let remote_id = state.data.remote_id.as_ref();
            let is_listed = theirs.iter().any(|theirs| Some(&theirs.id) == remote_id);
            if !is_found(&state.data) || is_listed {
                continue;
            }
            let Some(ride) = writer.find(id)? else {
                continue;
            };
            // At the edge its day may be another there, and one that came from there never
            // goes back.
            let day = ride.data.facts.date;
            let is_looked_at = first < day && day <= last;
            if is_looked_at && !self.is_from_there(&self.store.ride_dir(&ride.data)) {
                writer.delete(state.id)?;
            }
        }
        Ok(())
    }

    /// The day of the oldest ride of which it is not known whether it is there.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn oldest_open_ride(&self) -> Result<Option<Date>, coach_store::Error> {
        self.store.read(|reader| {
            let known = self.ride_states(reader)?;
            let rides = reader.all::<Ride>()?.into_iter();
            Ok(rides
                .filter(|ride| !known.contains_key(&ride.id))
                .filter(|ride| !self.is_from_there(&self.store.ride_dir(&ride.data)))
                .map(|ride| ride.data.facts.date)
                .min())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::external_id;
    use super::*;

    fn ours(name: &str, start: &str, minutes: i64) -> RideSpan {
        let at = jiff::Timestamp::UNIX_EPOCH;
        RideSpan {
            id: Id::derived(at, name),
            start: format!("2026-12-24T{start}").parse().unwrap_or_default(),
            length: SignedDuration::from_mins(minutes),
        }
    }

    fn theirs(id: &str, start: &str, minutes: Option<u32>) -> RemoteActivity {
        RemoteActivity {
            id: id.to_owned(),
            started_at: format!("2026-12-24T{start}").parse().unwrap_or_default(),
            content: match minutes {
                Some(minutes) => ActivityContent::Open {
                    name: "Ride".to_owned(),
                    is_ride: true,
                    external_id: None,
                    elapsed_s: Some(minutes * 60),
                    distance_m: None,
                    load: None,
                },
                None => ActivityContent::Withheld {
                    owner: "STRAVA".to_owned(),
                },
            },
        }
    }

    fn called(ride: &mut RemoteActivity, ours: &str) {
        if let ActivityContent::Open { external_id, .. } = &mut ride.content {
            *external_id = Some(ours.to_owned());
        }
    }

    /// The names there of rides here, in their order.
    fn found(ours: &[RideSpan], known: &[(usize, &str)], theirs: &[RemoteActivity]) -> Vec<String> {
        let known = known
            .iter()
            .map(|&(at, id)| (ours[at].id, Some(id.to_owned())))
            .collect();
        let pairs = pairs(ours, &known, theirs);
        let name = |ride: &RideSpan| pairs.get(&ride.id).map(|found| found.remote_id.clone());
        ours.iter()
            .map(|ride| name(ride).unwrap_or_else(|| "-".to_owned()))
            .collect()
    }

    #[test]
    fn the_same_time_is_the_same_ride() {
        let ride = ours("a", "17:00", 60);
        for (start, minutes, expected) in [
            ("17:00", Some(60), true),
            // Another clock, and one that was started later or stopped earlier.
            ("16:51", Some(60), true),
            ("16:45", Some(60), true),
            ("17:25", Some(40), true),
            // One that begins at the end of it: he went on outside.
            ("17:55", Some(120), false),
            ("15:55", Some(60), false),
            ("18:20", Some(60), false),
            // Of a withheld one only the start is known.
            ("16:51", None, true),
            ("17:55", None, true),
            ("16:49", None, false),
            ("18:01", None, false),
        ] {
            let there = theirs("t", start, minutes);
            assert_eq!(ride.is_ridden_with(&there), expected, "{start} {minutes:?}");
        }
        let mut run = theirs("t", "17:00", Some(60));
        if let ActivityContent::Open { is_ride, .. } = &mut run.content {
            *is_ride = false;
        }
        assert!(!ride.is_ridden_with(&run));
    }

    #[test]
    fn a_ride_there_is_one_ride_here_and_no_other() {
        // One right after the other, with clocks that differ: both could be either.
        let (first, second) = (ours("a", "17:00", 9), ours("b", "17:10", 60));
        let both = [first, second];
        assert_eq!(found(&both, &[], &[theirs("t", "17:08", None)]), ["-", "t"]);
        assert_eq!(found(&both, &[], &[theirs("t", "17:02", None)]), ["t", "-"]);
        let two = [theirs("u", "17:09", None), theirs("t", "17:01", None)];
        assert_eq!(found(&both, &[], &two), ["t", "u"]);
    }

    #[test]
    fn a_second_copy_is_nobody_elses() {
        let both = [ours("a", "17:00", 9), ours("b", "17:10", 60)];
        // The first is there under its name; what else began with it is a copy of it.
        let copy = [theirs("i1", "17:00", Some(9)), theirs("t", "17:01", None)];
        assert_eq!(found(&both, &[(0, "i1")], &copy), ["-", "-"]);
        // And of two copies one is taken: the one that can be read.
        let two = [theirs("s", "17:10", None), theirs("i2", "17:12", Some(60))];
        assert_eq!(found(&both, &[], &two), ["-", "i2"]);
        let two = [theirs("far", "17:13", None), theirs("near", "17:11", None)];
        assert_eq!(found(&both, &[], &two), ["-", "near"]);
    }

    #[test]
    fn our_own_name_for_it_counts_before_the_clock() {
        let both = [ours("a", "17:00", 9), ours("b", "17:10", 60)];
        let mut named = theirs("i1", "17:00", Some(9));
        called(&mut named, &external_id(EntityLink::Ride(both[1].id)));
        let there = [theirs("t", "17:10", None), named.clone()];
        assert_eq!(found(&both, &[], &there), ["-", "i1"]);
        // That of a ride which was deleted here is nobody else's; another service's is no name.
        let gone = Id::<Ride>::derived(jiff::Timestamp::UNIX_EPOCH, "gone");
        called(&mut named, &external_id(EntityLink::Ride(gone)));
        assert_eq!(found(&both, &[], &[named.clone()]), ["-", "-"]);
        called(&mut named, "garmin_push_1");
        assert_eq!(found(&both, &[], &[named]), ["i1", "-"]);
    }
}
