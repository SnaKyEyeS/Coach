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
    /// The app ends: nothing more is begun.
    is_closed: bool,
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
    ask_by(core, question, |question, is_waiting| {
        estimate(
            &question.race,
            &question.course,
            question.riding,
            question.ftp,
            question.mass_kg,
            is_waiting,
        )
    })
}

/// The same, with the work given: it asks now and then whether somebody is still waiting, and
/// ends if nobody is.
fn ask_by(
    core: &Arc<Core>,
    question: Option<Question>,
    work: impl FnOnce(&Question, &dyn Fn() -> bool) -> Option<Duration> + Send + 'static,
) -> Time {
    let mut times = lock(&core.race_times);
    if let Some(asked) = &times.asked
        && Some(&asked.question) == question.as_ref()
    {
        return asked.time;
    }
    times.drop_asked();
    let Some(question) = question.filter(|_| !times.is_closed) else {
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
        let time = work(&question, &is_waiting);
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

/// Drops the work, as the app ends, and has none begun after it.
pub(crate) fn close(core: &Core) {
    let mut times = lock(&core.race_times);
    times.is_closed = true;
    times.drop_asked();
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use coach_core::race::laps::Laps;
    use coach_core::race::presets::{FieldLevel, Preset, Temper};
    use coach_core::units::{GradePercent, Metres};
    use coach_store::DataDir;

    use super::*;
    use crate::{DeviceSource, Options};

    /// A race over so many metres of level road.
    fn question(metres: f64) -> Question {
        let course = Course::from_gradients(&[(Metres(metres), GradePercent(0.0))]).unwrap();
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Calm,
        };
        let plan = preset.plan(1, &Laps::new(&course, 1), 1);
        Question {
            race: plan.resolve(Watts(200), 70.0, &course).unwrap(),
            course: Arc::new(course),
            riding: RidingParameters::default(),
            ftp: Watts(200),
            mass_kg: 70.0,
        }
    }

    /// Asks for work that has no end of its own: that it ends proves that it was dropped.
    fn ask_for_ever(app: &App, metres: f64) -> Time {
        ask_by(app.core(), Some(question(metres)), |_, is_waiting| {
            while is_waiting() {
                std::thread::sleep(Duration::from_millis(1));
            }
            None
        })
    }

    /// An app that has looked through its rides. That look remakes the page before a ride,
    /// and with it the race's time: no race is prepared here, so it would drop what a test
    /// has asked for by hand.
    async fn app() -> (tempfile::TempDir, App) {
        let root = tempfile::tempdir().unwrap();
        let devices = DeviceSource::Simulated { seed: 1 };
        let app = App::attach(Options::new(DataDir::at(root.path()), devices)).unwrap();
        let mut launched = app.launched();
        launched.until(|state| state.is_ready).await.unwrap();
        // The states are made again at the end of a command, that one included: one more
        // command, and they are.
        app.submit(|_| Ok(())).await.unwrap();
        (root, app)
    }

    /// What says that the work asked for last is dropped.
    fn flag(app: &App) -> Arc<AtomicBool> {
        let times = lock(&app.core().race_times);
        Arc::clone(&times.asked.as_ref().unwrap().is_dropped)
    }

    /// Waits until nobody but the test has it any more: the work has ended.
    async fn ended(flag: &Arc<AtomicBool>) {
        let limit = Duration::from_secs(20);
        let wait = async {
            while Arc::strong_count(flag) > 1 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(limit, wait).await.unwrap();
    }

    #[tokio::test]
    async fn the_work_on_a_race_that_is_no_longer_prepared_ends() {
        let (_root, app) = app().await;
        let core = app.core();
        assert_eq!(ask_for_ever(&app, 1000.0), Time::Unfinished);
        let first = flag(&app);
        // Asked again it goes on.
        assert_eq!(ask_for_ever(&app, 1000.0), Time::Unfinished);
        assert!(Arc::ptr_eq(&first, &flag(&app)) && !first.load(Ordering::Relaxed));
        // Another one takes its place.
        assert_eq!(ask_for_ever(&app, 2000.0), Time::Unfinished);
        ended(&first).await;
        // And none at all.
        let second = flag(&app);
        assert_eq!(ask(core, None), Time::Unknown);
        ended(&second).await;
        app.close().await;
    }

    #[tokio::test]
    async fn an_answer_to_an_old_question_is_not_taken_for_one_to_the_present() {
        let (_root, app) = app().await;
        ask_for_ever(&app, 1000.0);
        let old = flag(&app);
        ask_for_ever(&app, 2000.0);
        // It was just done when the other one was asked.
        answer(&app, &old, Some(Duration::from_secs(60)));
        let now = || ask_for_ever(&app, 2000.0);
        assert_eq!(now(), Time::Unfinished);
        answer(&app, &flag(&app), Some(Duration::from_secs(90)));
        assert_eq!(now(), Time::About(Duration::from_secs(90)));
        app.close().await;
    }

    #[tokio::test]
    async fn nothing_is_begun_once_the_app_closes() {
        let (_root, app) = app().await;
        let core = app.core();
        ask_for_ever(&app, 1000.0);
        let running = flag(&app);
        close(core);
        ended(&running).await;
        assert_eq!(ask_for_ever(&app, 1000.0), Time::Unknown);
        assert!(lock(&core.race_times).asked.is_none());
        app.close().await;
    }
}
