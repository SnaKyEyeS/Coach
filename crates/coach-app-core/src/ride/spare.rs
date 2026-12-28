//! The session of the calendar that is ridden is left as it is until the ride is saved or
//! discarded: what would take it away or change what it asks for is refused. A ride is
//! judged against its session, so that must say what it said when the ride was started.
//! This is the app's to keep, not the
//! store's: the store does not know that a ride is on.

use coach_core::model::{Id, PlannedSession, Record, SessionStatus};
use coach_record::store::RideDir;
use coach_store::{Reader, Writer};

use super::RideContext;
use crate::app::{Core, lock};
use crate::error::{AppError, Result};

/// Why a change cannot be made now.
pub(crate) const SESSION_RIDDEN: &str = "That would take away, move or change the session that is \
                                         being ridden: finish or discard the ride first.";

/// The sessions of the calendar that are in hand: that of the ride that is on, and those of
/// the rides that were interrupted and are neither saved nor discarded yet, whether or not
/// they can still be carried on.
pub(crate) fn in_hand(core: &Core) -> Vec<Id<PlannedSession>> {
    let on = lock(&core.ride).as_ref().and_then(|ride| ride.session);
    let waiting = core.states.launch.latest();
    let rides = core.store.data_dir().rides();
    let waiting = waiting
        .unfinished
        .iter()
        .filter_map(|ride| RideContext::of(&RideDir::open(rides.join(&ride.directory)))?.session);
    on.into_iter().chain(waiting).collect()
}

/// Whether a change would take a session that is ridden off the calendar, put it on
/// another day, give it something else to ride (another workout, test or length) or have
/// it done by something else: then why it cannot be made. The change
/// is tried out and taken back to find out, so that none is judged by what it is called.
/// One that fails anyway is not judged: making it tells why.
///
/// A session that is done already has nothing to lose: no ride will be noted on it.
pub(crate) fn would_touch<R>(
    core: &Core,
    writer: &mut Writer<'_>,
    change: impl FnOnce(&mut Writer<'_>) -> std::result::Result<R, coach_store::Error>,
) -> std::result::Result<Option<&'static str>, coach_store::Error> {
    let ridden = open_entries(writer, &in_hand(core))?;
    if ridden.is_empty() {
        return Ok(None);
    }
    writer.rehearse(|writer| {
        if change(writer).is_err() {
            return Ok(None);
        }
        for before in &ridden {
            let is_left = writer.find(before.id)?.is_some_and(|after| {
                after.data.date == before.data.date
                    && after.data.status != SessionStatus::Done
                    && asks_the_same(&after.data, &before.data)
            });
            if !is_left {
                return Ok(Some(SESSION_RIDDEN));
            }
        }
        Ok(None)
    })
}

/// Whether two states of a session ask for the same to be ridden. Where the workout was
/// taken from, and what the session is called, are nothing that a ride is judged by.
fn asks_the_same(one: &PlannedSession, other: &PlannedSession) -> bool {
    let workout = |session: &PlannedSession| {
        let planned = session.workout.as_ref();
        planned.map(|planned| planned.workout.clone())
    };
    workout(one) == workout(other) && one.test == other.test && one.duration_s == other.duration_s
}

/// Makes a change in one transaction, unless it [would touch](would_touch) a session
/// that is ridden. To be called among the commands, so that no ride starts in between.
pub(crate) fn write_sparing<R>(
    core: &Core,
    change: impl Fn(&mut Writer<'_>) -> std::result::Result<R, coach_store::Error>,
) -> Result<R> {
    core.store.write(|writer| {
        Ok(match would_touch(core, writer, &change)? {
            Some(why) => Err(AppError::NotNow(why)),
            None => Ok(change(writer)?),
        })
    })?
}

fn open_entries(
    reader: &Reader<'_>,
    ids: &[Id<PlannedSession>],
) -> std::result::Result<Vec<Record<PlannedSession>>, coach_store::Error> {
    let mut entries = Vec::new();
    for id in ids {
        let entry = reader.find(*id)?;
        entries.extend(entry.filter(|entry| entry.data.status != SessionStatus::Done));
    }
    Ok(entries)
}
