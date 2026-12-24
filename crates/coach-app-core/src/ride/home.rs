//! A ride that is over: into the index and the calendar, and what it says about the
//! rider.

use std::sync::Arc;

use coach_core::model::{Id, Ride, SessionStatus, Source};
use coach_devices::control::Released;
use coach_record::store::RideDir;
use coach_session::Outcome;

use super::{RideEnd, TrainerEnd};
use crate::app::Core;
use crate::calendar::fulfil;
use crate::context::{CourseChoice, RideContext};
use crate::error::Result;
use crate::{ftp_test, measure, proposals, review};

/// Said of a ride that is shorter than [`coach_record::SHORTEST_RIDE`].
const NOTHING_KEPT: &str =
    "The ride ended before a second of it was recorded, so nothing was kept.";

/// What to do about a trainer that was not released.
const TRAINER_LOADED: &str = "The trainer may still hold a load. Unplug it before you pedal again.";

/// What is left to do with a ride that is over: the index, the session it was for,
/// what it says about the rider.
pub(super) fn bring_home(
    core: &Arc<Core>,
    outcome: Outcome,
    dir: &RideDir,
    context: &RideContext,
    was_discarded: bool,
) -> RideEnd {
    let mut end = RideEnd {
        ride: None,
        directory: None,
        trainer: TrainerEnd::NotReleased,
        problems: Vec::new(),
        nothing_kept: None,
        title: "Ride saved".to_owned(),
        trainer_warning: None,
    };
    match outcome.trainer {
        Ok(Released::By(step)) => end.trainer = TrainerEnd::ReleasedBy(step.name().to_owned()),
        Ok(Released::NotHeld) => end.trainer = TrainerEnd::WasFree,
        // First: it matters most to somebody on the bike.
        Err(error) => {
            end.trainer_warning = Some(TRAINER_LOADED.to_owned());
            end.problems.push(format!(
                "THE TRAINER MAY STILL HOLD THE LAST POWER, it could not be released: {error}. \
             Unplug it for a moment."
            ));
        }
    }
    match outcome.ride {
        Ok(Some(_)) => {
            end.directory = Some(dir.path().display().to_string());
            match take_in(core, dir, Some(context)) {
                Ok(ride) => {
                    end.ride = Some(ride);
                    core.looks().review = Some(review::Open { id: ride });
                }
                Err(error) => end.problems.push(error.to_string()),
            }
        }
        Ok(None) => {
            if let Err(error) = RideContext::delete(dir) {
                end.problems.push(error.to_string());
            }
            // He knows what he has discarded.
            if was_discarded {
                end.title = "Ride discarded".to_owned();
            } else {
                end.title = "Ride not kept".to_owned();
                end.nothing_kept = Some(NOTHING_KEPT.to_owned());
                core.notice(NOTHING_KEPT);
            }
        }
        Err(error) => end.problems.push(error.to_string()),
    }
    for problem in &end.problems {
        core.urgent(problem.clone());
    }
    end
}

/// Takes a finished ride into the index and draws the conclusions from it.
pub(crate) fn take_in(
    core: &Arc<Core>,
    dir: &RideDir,
    context: Option<&RideContext>,
) -> Result<Id<Ride>> {
    let record = core.store.index_ride(dir)?;
    let id = record.id;
    if let Some(context) = context {
        core.store.write(|writer| {
            let mut annotations = writer.get(id)?.data.annotations;
            annotations.world.clone_from(&context.world);
            // A course may have been deleted meanwhile.
            annotations.course = match &context.course {
                Some(CourseChoice::Library(course)) => writer.find(*course)?.map(|c| c.id),
                _ => None,
            };
            writer.annotate_ride(id, annotations)?;
            // So may the session, or it was done by another ride.
            if let Some(session) = context.session
                && let Some(session) = writer.find(session)?
                && session.data.status != SessionStatus::Done
            {
                fulfil(writer, session.id, id)?;
            }
            Ok(())
        })?;
    }
    if let Err(error) = crate::sync::ride_saved(core, id) {
        core.notice(error.to_string());
    }
    // The ride is saved: what cannot be concluded from it is no failure of that.
    if let Err(error) = propose(core, id) {
        core.notice(error.to_string());
    }
    if let Err(error) = ftp_test::find_past(core) {
        core.notice(error.to_string());
    }
    Ok(id)
}

/// Proposes what the ride has measured about the rider.
fn propose(core: &Arc<Core>, id: Id<Ride>) -> Result<()> {
    let record = core.store.read(|reader| reader.get(id))?;
    let ride = review::replay(core, &record.data)?;
    let date = record.data.facts.date;
    let rider = core.store.read(|reader| reader.profile())?.on(date);
    let heart_rates: Vec<_> = ride.seconds().map(|second| second.heart_rate).collect();
    let test = review::test_result(core, &record.data, &ride);
    let drafts = [
        test.and_then(|result| measure::ftp(&result, &rider, id, date)),
        measure::maximum_heart_rate(&heart_rates, &rider, id, date),
    ];
    for draft in drafts.into_iter().flatten() {
        core.store
            .write(|writer| proposals::put(writer, Source::App, draft))?;
    }
    Ok(())
}
