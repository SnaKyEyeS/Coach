//! How long a race takes: ridden beforehand, on the side, for one race at a time. The answer
//! is kept for as long as the question is the same; the work on another one is dropped.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::RidingParameters;
use coach_core::race::estimate::estimate;
use coach_core::race::resolve::ResolvedRace;
use coach_core::units::Watts;

use super::Setup;
use crate::app::{App, Core, lock};

/// Everything that the time depends on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Question {
    race: ResolvedRace,
    course: Arc<Course>,
    riding: RidingParameters,
    ftp: Watts,
    mass_kg: f64,
}

impl Question {
    /// None without a race that can be ridden.
    pub(super) fn of(setup: &Setup, race: Option<&ResolvedRace>) -> Option<Self> {
        Some(Self {
            race: race?.clone(),
            course: Arc::clone(&setup.road.as_ref().ok()?.course),
            riding: setup.ground.riding,
            ftp: setup.ground.ftp?,
            mass_kg: setup.ground.mass_kg(),
        })
    }
}

/// What is known of a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Time {
    /// It is being worked out.
    Unfinished,
    /// About so long.
    About(Duration),
    /// There is none.
    Unknown,
}

/// The race that was asked about last.
#[derive(Default)]
pub(crate) struct Times {
    asked: Option<Asked>,
}

struct Asked {
    question: Question,
    time: Time,
    /// Set when nobody waits for the time any more.
    is_dropped: Arc<AtomicBool>,
}

impl Times {
    fn drop_asked(&mut self) {
        if let Some(asked) = self.asked.take() {
            asked.is_dropped.store(true, Ordering::Relaxed);
        }
    }
}

/// How long that takes, as far as it is known. The first time it is asked, the work begins;
/// once it is done the state is shown again.
pub(super) fn ask(core: &Arc<Core>, question: Option<Question>) -> Time {
    let mut times = lock(&core.race_times);
    if let Some(asked) = &times.asked
        && Some(&asked.question) == question.as_ref()
    {
        return asked.time;
    }
    times.drop_asked();
    let Some(question) = question else {
        return Time::Unknown;
    };
    let is_dropped = Arc::new(AtomicBool::new(false));
    times.asked = Some(Asked {
        question: question.clone(),
        time: Time::Unfinished,
        is_dropped: Arc::clone(&is_dropped),
    });
    drop(times);
    // Neither the work nor its answer keeps the app alive.
    let app = Arc::downgrade(core);
    core.handle().spawn_blocking(move || {
        let is_waiting = || !is_dropped.load(Ordering::Relaxed) && app.strong_count() > 0;
        let time = estimate(
            &question.race,
            &question.course,
            question.riding,
            question.ftp,
            question.mass_kg,
            is_waiting,
        );
        if let Some(core) = app.upgrade() {
            answer(&App::of(&core), &is_dropped, time);
        }
    });
    Time::Unfinished
}

/// Notes a time, if it is still that of the race that is prepared.
fn answer(app: &App, is_dropped: &Arc<AtomicBool>, time: Option<Duration>) {
    {
        let mut times = lock(&app.core().race_times);
        let asked = times.asked.as_mut();
        let Some(asked) = asked.filter(|asked| Arc::ptr_eq(&asked.is_dropped, is_dropped)) else {
            return;
        };
        asked.time = time.map_or(Time::Unknown, Time::About);
    }
    app.submit(|core| {
        super::refresh(core);
        Ok(())
    })
    .forget();
}

/// Drops the work, as the app ends.
pub(crate) fn close(core: &Core) {
    lock(&core.race_times).drop_asked();
}
