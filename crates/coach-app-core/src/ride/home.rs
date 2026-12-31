//! A ride that is over: into the index and the calendar, and what it says about the
//! rider.

use std::path::PathBuf;
use std::sync::Arc;

use coach_core::model::{Id, Ride, RideOrigin, SessionStatus, Source};
use coach_devices::control::Released;
use coach_record::recover::{Closed, FinaliseError, close, export};
use coach_record::store::RideDir;
use coach_session::{Outcome, SessionError};

use super::{RideEnd, RideResult, TrainerEnd, TrainerState};
use crate::app::{App, Core};
use crate::calendar::fulfil;
use crate::command::Command;
use crate::context::{CourseChoice, RideContext};
use crate::error::{AppError, Result};
use crate::ftp_test::FtpProtocol;
use crate::offer::{Action, Offer};
use crate::plain;
use crate::reply::Reply;
use crate::view::format::day;
use crate::{ftp_test, look, measure, proposals, review};

/// Said of a ride that is shorter than [`coach_record::SHORTEST_RIDE`].
const NOTHING_KEPT: &str = "Nothing was ridden, so nothing was saved.";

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
        title: String::new(),
        trainer_warning: None,
        result: RideResult::NotSaved,
        result_text: String::new(),
        directory_path: None,
        trainer_state: TrainerState::NotReleased,
        offers: Vec::new(),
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
    let is_test = context
        .workout
        .as_ref()
        .is_some_and(|w| FtpProtocol::of(w).is_some());
    let (result, title) = match outcome.ride {
        Ok(Some(saved)) => {
            end.directory = Some(dir.path().display().to_string());
            end.directory_path.clone_from(&end.directory);
            match take_in(core, dir, Some(context)) {
                Ok(ride) => {
                    end.ride = Some(ride);
                    if let Err(error) = look::ride_saved(core, ride) {
                        core.notice(error.to_string());
                    }
                    save_by_rule(core, ride);
                    core.looks().review = Some(review::Open {
                        id: ride,
                        is_new: true,
                    });
                    match saved.fit {
                        Ok(()) => {
                            has_file(core, ride);
                            (
                                RideResult::Saved,
                                if is_test { "Test saved" } else { "Ride saved" },
                            )
                        }
                        Err(why) => {
                            (core.options.log)(&format!("no FIT file: {why}"));
                            end.problems.push(
                                "Ride saved, FIT file failed. Retried at next start.".to_owned(),
                            );
                            let make = Command::MakeFitFile { id: ride };
                            end.offers.push(Offer::new(
                                Action::MakeFile,
                                "Try the FIT file again",
                                make,
                            ));
                            let title = if is_test {
                                "Test saved, without its FIT file"
                            } else {
                                "Ride saved, without its FIT file"
                            };
                            (RideResult::SavedWithoutFile, title)
                        }
                    }
                }
                Err(error) => {
                    end.problems.push(format!(
                        "Ride recorded, not in the calendar. Retried at next start. {error}"
                    ));
                    let title = "Ride recorded, not in the calendar yet";
                    (RideResult::NotInCalendar, title)
                }
            }
        }
        Ok(None) => {
            if let Err(error) = RideContext::delete(dir) {
                end.problems.push(format!(
                    "Could not delete the ride's files: {}.",
                    plain::io(&error)
                ));
            }
            // He knows what he has discarded.
            if was_discarded {
                (RideResult::Discarded, "Ride discarded")
            } else {
                end.nothing_kept = Some(NOTHING_KEPT.to_owned());
                core.notice(NOTHING_KEPT);
                (RideResult::NotKept, "Ride not kept")
            }
        }
        Err(SessionError::Delete(error)) => {
            end.problems.push(format!(
                "Could not delete the ride's files: {}. It will be offered again.",
                plain::io(&error)
            ));
            (RideResult::NotDeleted, "Ride not deleted")
        }
        Err(error) => {
            // As after a crash: the rider decides, and need not start the app again
            // for it.
            crate::launch::offer(core, dir);
            let why = match &error {
                SessionError::Unfinished { source, .. } => {
                    format!("Not saved: {}.", plain::recording(source))
                }
                _ => "Not saved.".to_owned(),
            };
            end.problems.push(format!(
                "{why} The recording is safe; see the interrupted ride."
            ));
            (RideResult::NotSaved, "Ride not saved yet")
        }
    };
    title.clone_into(&mut end.title);
    (end.result, end.result_text) = (result, title.to_owned());
    end.trainer_state = match end.trainer {
        TrainerEnd::ReleasedBy(_) => TrainerState::Released,
        TrainerEnd::WasFree => TrainerState::WasFree,
        TrainerEnd::NotReleased => TrainerState::NotReleased,
    };
    for problem in &end.problems {
        core.urgent(problem.clone());
    }
    end
}

/// Keeps a ride that the app has not brought to its end: closes it, takes it in and
/// makes its FIT file. The first two decide; what becomes of the file is said in a
/// notice.
pub(crate) fn keep(core: &Arc<Core>, dir: &RideDir) -> Result<Id<Ride>> {
    match close(dir) {
        Ok(Closed::Ride(_)) => {}
        Ok(Closed::Nothing) => return Err(AppError::NotNow(NOTHING_KEPT)),
        Err(FinaliseError::StillRecording) => {
            return Err(AppError::NotNow("The ride is being recorded."));
        }
        Err(error) => return Err(core.ride_fault(Some(plain::recording(&error)), &error)),
    }
    let id = take_in(core, dir, RideContext::of(dir).as_ref())?;
    if let Err(error) = look::ride_saved(core, id) {
        core.notice(error.to_string());
    }
    save_by_rule(core, id);
    make_file(core, id, dir);
    Ok(id)
}

/// Takes a finished ride into the index and draws the conclusions from it.
pub(crate) fn take_in(
    core: &Arc<Core>,
    dir: &RideDir,
    context: Option<&RideContext>,
) -> Result<Id<Ride>> {
    let id = core.store.index_ride(dir)?.id;
    if let Some(context) = context {
        note_context(core, id, context)?;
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

/// Notes with a ride where it went, and that the session it was for is done.
fn note_context(core: &Core, id: Id<Ride>, context: &RideContext) -> Result<()> {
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
    Ok(())
}

/// A ride has just been saved: whether it goes to Strava by the rule is decided now, and
/// never when its file is made later. Strava is sent a file of its own, made from the
/// recording.
fn save_by_rule(core: &Core, id: Id<Ride>) {
    if let Err(error) = crate::strava::ride_saved(core, id) {
        core.notice(error.to_string());
    }
}

/// The FIT file of a ride is there: what waits for it can begin.
fn has_file(core: &Core, id: Id<Ride>) {
    if let Err(error) = crate::sync::ride_saved(core, id) {
        core.notice(error.to_string());
    }
}

/// Makes the FIT file of a ride of the index, or says why it cannot be made.
fn make_file(core: &Core, id: Id<Ride>, dir: &RideDir) {
    match export(dir) {
        Ok(()) => has_file(core, id),
        Err(error) => {
            let date = core.store.read(|reader| reader.get(id));
            let date = date.map_or_else(|_| String::new(), |ride| day(ride.data.facts.date));
            core.notice(format!(
                "FIT file for {date} failed: {}. The ride is saved; retried at next start.",
                plain::recording(&error)
            ));
        }
    }
}

/// Does what an earlier run of the app has left undone: rides that are over and not
/// in the calendar, `added` by the index just now, are given their session, and FIT
/// files that are missing are made.
pub(crate) fn finish_what_was_left(core: &Core, added: &[Id<Ride>]) -> Result<()> {
    let rides = core.store.read(|reader| reader.all::<Ride>())?;
    // An imported ride has the file it came in.
    for ride in rides.iter().filter(|r| r.data.origin == RideOrigin::App) {
        let dir = core.store.ride_dir(&ride.data);
        if added.contains(&ride.id)
            && let Some(context) = RideContext::of(&dir)
        {
            note_context(core, ride.id, &context)?;
        }
        let state = dir.state();
        if state.finished && !state.exported {
            make_file(core, ride.id, &dir);
        }
    }
    Ok(())
}

impl App {
    /// The FIT file of a ride, made from its recording if it is not there.
    pub fn make_fit_file(&self, id: Id<Ride>) -> Reply<PathBuf> {
        let there = self.fit_file(id);
        let app = self.clone();
        self.spawn(async move {
            if let Ok(path) = there.await {
                return Ok(path);
            }
            let made = app.submit(move |core| {
                let ride = core.store.read(|reader| reader.get(id))?;
                let dir = core.store.ride_dir(&ride.data);
                export(&dir).map_err(|error| {
                    let why = plain::recording(&error);
                    AppError::Unwritten(format!("The FIT file cannot be made: {why}."))
                })?;
                has_file(core, id);
                Ok(dir.fit_path())
            });
            made.await
        })
    }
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
