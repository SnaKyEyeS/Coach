//! How long a race takes: ridden beforehand, on the side, for one race at a time. The answer
//! is kept for as long as the question is the same; the work on another one is dropped.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::RidingParameters;
use coach_core::race::estimate::estimate;
use coach_core::race::resolve::ResolvedRace;
use coach_core::units::Watts;
use tokio::runtime::Handle;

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
    /// Notes a time, if it is still that of the race that is prepared. Whether it was.
    fn take_answer(&mut self, is_dropped: &Arc<AtomicBool>, time: Option<Duration>) -> bool {
        let asked = self.asked.as_mut();
        let asked = asked.filter(|asked| Arc::ptr_eq(&asked.is_dropped, is_dropped));
        let is_awaited = asked.is_some();
        if let Some(asked) = asked {
            asked.time = time.map_or(Time::Unknown, Time::About);
        }
        is_awaited
    }

    fn close(&mut self) {
        self.is_closed = true;
        self.drop_asked();
    }

    fn drop_asked(&mut self) {
        if let Some(asked) = self.asked.take() {
            asked.is_dropped.store(true, Ordering::Relaxed);
        }
    }
}

/// How long that takes, as far as it is known. The first time it is asked, the work begins;
/// once it is done the state is shown again.
pub(super) fn ask(core: &Arc<Core>, question: Option<Question>) -> Time {
    let work = |question: &Question, is_waiting: &dyn Fn() -> bool| {
        estimate(
            &question.race,
            &question.course,
            question.riding,
            question.ftp,
            question.mass_kg,
            is_waiting,
        )
    };
    // The work does not keep the app alive.
    let app = Arc::downgrade(core);
    let show = move || {
        if let Some(core) = app.upgrade() {
            let shown = App::of(&core).submit(|core| {
                super::refresh(core);
                Ok(())
            });
            shown.forget();
        }
    };
    ask_by(&core.race_times, core.handle(), question, work, show)
}

/// The same, with the work given: it asks now and then whether somebody is still waiting, and
/// ends if nobody is. `show` is called once there is a time to show.
fn ask_by(
    times: &Arc<Mutex<Times>>,
    handle: &Handle,
    question: Option<Question>,
    work: impl FnOnce(&Question, &dyn Fn() -> bool) -> Option<Duration> + Send + 'static,
    show: impl FnOnce() + Send + 'static,
) -> Time {
    let mut known = lock(times);
    if let Some(asked) = &known.asked
        && Some(&asked.question) == question.as_ref()
    {
        return asked.time;
    }
    known.drop_asked();
    let Some(question) = question.filter(|_| !known.is_closed) else {
        return Time::Unknown;
    };
    let is_dropped = Arc::new(AtomicBool::new(false));
    known.asked = Some(Asked {
        question: question.clone(),
        time: Time::Unfinished,
        is_dropped: Arc::clone(&is_dropped),
    });
    drop(known);
    let times = Arc::downgrade(times);
    handle.spawn_blocking(move || {
        let is_waiting = || !is_dropped.load(Ordering::Relaxed) && times.strong_count() > 0;
        let time = work(&question, &is_waiting);
        if let Some(times) = times.upgrade()
            && lock(&times).take_answer(&is_dropped, time)
        {
            show();
        }
    });
    Time::Unfinished
}

/// Drops the work, as the app ends, and has none begun after it.
pub(crate) fn close(core: &Core) {
    lock(&core.race_times).close();
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use coach_core::race::laps::Laps;
    use coach_core::race::presets::{FieldLevel, Preset, Temper};
    use coach_core::units::{GradePercent, Metres};

    use super::*;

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
    fn ask_for_ever(times: &Arc<Mutex<Times>>, metres: f64) -> Time {
        let work = |_: &Question, is_waiting: &dyn Fn() -> bool| {
            while is_waiting() {
                std::thread::sleep(Duration::from_millis(1));
            }
            None
        };
        let question = Some(question(metres));
        ask_by(times, &Handle::current(), question, work, || {})
    }

    /// What says that the work asked for last is dropped.
    fn flag(times: &Mutex<Times>) -> Arc<AtomicBool> {
        Arc::clone(&lock(times).asked.as_ref().unwrap().is_dropped)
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
        let times = Arc::default();
        assert_eq!(ask_for_ever(&times, 1000.0), Time::Unfinished);
        let first = flag(&times);
        // Asked again it goes on.
        assert_eq!(ask_for_ever(&times, 1000.0), Time::Unfinished);
        assert!(Arc::ptr_eq(&first, &flag(&times)) && !first.load(Ordering::Relaxed));
        // Another one takes its place.
        assert_eq!(ask_for_ever(&times, 2000.0), Time::Unfinished);
        ended(&first).await;
        // And none at all.
        let second = flag(&times);
        let none = ask_by(&times, &Handle::current(), None, |_, _| None, || {});
        assert_eq!(none, Time::Unknown);
        ended(&second).await;
        // Nor does it outlive whoever asked.
        ask_for_ever(&times, 3000.0);
        let third = flag(&times);
        drop(times);
        ended(&third).await;
    }

    #[tokio::test]
    async fn an_answer_to_an_old_question_is_not_taken_for_one_to_the_present() {
        let times = Arc::default();
        ask_for_ever(&times, 1000.0);
        let old = flag(&times);
        ask_for_ever(&times, 2000.0);
        // It was just done when the other one was asked.
        assert!(!lock(&times).take_answer(&old, Some(Duration::from_secs(60))));
        assert_eq!(ask_for_ever(&times, 2000.0), Time::Unfinished);
        let now = flag(&times);
        assert!(lock(&times).take_answer(&now, Some(Duration::from_secs(90))));
        let about = Time::About(Duration::from_secs(90));
        assert_eq!(ask_for_ever(&times, 2000.0), about);
        lock(&times).close();
    }

    #[tokio::test]
    async fn a_time_is_shown_once_it_is_there() {
        let times = Arc::default();
        let (told, shown) = std::sync::mpsc::channel();
        let work = |_: &Question, _: &dyn Fn() -> bool| Some(Duration::from_secs(90));
        let show = move || told.send(()).unwrap();
        let handle = Handle::current();
        ask_by(&times, &handle, Some(question(1000.0)), work, show);
        let shown =
            tokio::task::spawn_blocking(move || shown.recv_timeout(Duration::from_secs(20)));
        shown.await.unwrap().unwrap();
        let about = Time::About(Duration::from_secs(90));
        assert_eq!(ask_for_ever(&times, 1000.0), about);
    }

    #[tokio::test]
    async fn nothing_is_begun_once_the_app_closes() {
        let times = Arc::default();
        ask_for_ever(&times, 1000.0);
        let running = flag(&times);
        lock(&times).close();
        ended(&running).await;
        assert_eq!(ask_for_ever(&times, 1000.0), Time::Unknown);
        assert!(lock(&times).asked.is_none());
    }
}
