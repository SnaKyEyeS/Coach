//! Plans, the library of workouts and the sessions in the calendar.
//!
//! A [`Plan`] has a length in weeks, and its sessions ([`PlanSession`]) stand at a week and a
//! day. It has no dates until it is followed: then its sessions are put on the calendar as
//! [`PlannedSession`]s, which name the slot they came from. Where they fall is
//! [`place`](super::place).

use core::time::Duration;
use std::borrow::Cow;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::placing::monday_of;
use super::{Id, InWeeks, LINE, NOTE, PlanDay, Record, Ride};
use crate::ftp_test::FtpProtocol;
use crate::problem::{Report, Validate};
use crate::workout::Workout;

/// Longest planned session.
const LONGEST_SESSION_S: f64 = 48.0 * 3600.0;
/// Longest plan, in weeks.
pub(super) const MOST_WEEKS: u16 = 520;

/// What a plan works towards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalEvent {
    /// Its name.
    pub name: String,
    /// The day, if it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// Distance, climbing, what is hoped for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// A stretch of a plan with a purpose of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    /// Its name.
    pub name: String,
    /// First week of the plan it covers, from 1.
    pub first_week: u16,
    /// Last week it covers.
    pub last_week: u16,
    /// What it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// Whether a plan is on the calendar. Only following and stopping change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Standing {
    /// Written, and not on the calendar.
    #[default]
    NotFollowed,
    /// Its sessions are on the calendar.
    Followed {
        /// The Monday of the first week that was placed.
        starts: Date,
        /// Which week of the plan that is.
        from_week: u16,
    },
    /// Was followed, and stopped: what was ridden is on the calendar.
    Stopped {
        /// The last week in which a session of it was ridden.
        after_week: u16,
    },
}

/// A training plan: what it is for, how long it is and how it is divided. Its sessions
/// are [`PlanSession`]s that name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Its name.
    pub name: String,
    /// What it works towards, if anything in particular.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalEvent>,
    /// How many weeks it has.
    pub weeks: u16,
    /// Its phases, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<Phase>,
    /// Everything else: rules, fuelling, what to do in a bad week.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Whether it is followed.
    #[serde(default)]
    pub standing: Standing,
}

/// One week, with nothing in it yet.
impl Default for Plan {
    fn default() -> Self {
        Self {
            name: String::new(),
            goal: None,
            weeks: 1,
            phases: Vec::new(),
            notes: String::new(),
            standing: Standing::NotFollowed,
        }
    }
}

impl Validate for Plan {
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LINE);
        report.text("notes", &self.notes, NOTE);
        report.within("weeks", self.weeks.into(), 1.0, MOST_WEEKS.into());
        if let Some(goal) = &self.goal {
            report.field("goal", |report| {
                report.title("name", &goal.name, LINE);
                report.text("notes", &goal.notes, NOTE);
            });
        }
        report.field("phases", |report| {
            for (index, phase) in self.phases.iter().enumerate() {
                report.item(index, |report| {
                    report.title("name", &phase.name, LINE);
                    report.text("notes", &phase.notes, NOTE);
                    report.ensure(phase.first_week >= 1, "first_week", "weeks count from 1");
                    report.ensure(
                        phase.first_week <= phase.last_week,
                        "last_week",
                        "is before the first",
                    );
                    report.ensure(
                        phase.last_week <= self.weeks,
                        "last_week",
                        format!("is after the plan's {} weeks", self.weeks),
                    );
                    let previous = index.checked_sub(1).map(|index| &self.phases[index]);
                    report.ensure(
                        previous.is_none_or(|previous| previous.last_week < phase.first_week),
                        "first_week",
                        "is not after the end of the phase before",
                    );
                });
            }
        });
        report.field("standing", |report| match self.standing {
            Standing::NotFollowed => {}
            Standing::Followed { starts, from_week } => {
                report.ensure(monday_of(starts) == starts, "starts", "must be a Monday");
                report.ensure(from_week >= 1, "from_week", "weeks count from 1");
            }
            Standing::Stopped { after_week } => {
                report.within("after_week", after_week.into(), 1.0, MOST_WEEKS.into());
            }
        });
    }
}

/// A session of a plan: what is planned for a day of one of its weeks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSession {
    /// The plan.
    pub plan: Id<Plan>,
    /// The week, from 1.
    pub week: u16,
    /// The day of that week.
    pub day: PlanDay,
    /// What the calendar shows.
    pub title: String,
    /// What to ride.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<PlannedWorkout>,
    /// A test, in place of a workout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<PlannedTest>,
    /// How long it is meant to take, in seconds, if neither a workout nor a test says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u32>,
    /// Whatever there is to say about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

impl PlanSession {
    /// The entry of the calendar that stands for it on `date`, still to do. `slot` is
    /// what it is stored as, if it is.
    #[must_use]
    pub fn planned_on(&self, date: Date, slot: Option<Id<Self>>) -> PlannedSession {
        PlannedSession {
            plan: Some(self.plan),
            slot,
            workout: self.workout.clone(),
            test: self.test,
            duration_s: self.duration_s,
            notes: self.notes.clone(),
            ..PlannedSession::new(date, self.title.clone())
        }
    }
}

impl InWeeks for PlanSession {
    fn week(&self) -> u16 {
        self.week
    }

    fn day(&self) -> PlanDay {
        self.day
    }
}

impl Validate for PlanSession {
    fn check(&self, report: &mut Report) {
        report.title("title", &self.title, LINE);
        report.within("week", self.week.into(), 1.0, MOST_WEEKS.into());
        check_content(
            report,
            &self.notes,
            self.workout.as_ref(),
            self.test,
            self.duration_s,
        );
    }
}

/// Whether `text` can be a workout's code: 1 to 16 letters, digits and `+-_.`.
/// Upper and lower case count as the same.
#[must_use]
pub fn is_code(text: &str) -> bool {
    (1..=16).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+-_.".contains(&byte))
}

/// A workout of the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryWorkout {
    /// The short name it goes by, such as "SS1". Unique within its plan, or
    /// among the workouts of no plan. A plan's workout must have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The plan it was made for, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Id<Plan>>,
    /// The workout.
    pub workout: Workout,
}

impl Validate for LibraryWorkout {
    fn check(&self, report: &mut Report) {
        report.ensure(
            self.code.as_deref().is_none_or(is_code),
            "code",
            "must be 1 to 16 letters, digits and +-_.",
        );
        report.ensure(
            self.plan.is_none() || self.code.is_some(),
            "code",
            "is missing: the plan names its workouts by it",
        );
        report.field("workout", |report| self.workout.check(report));
    }
}

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    /// Still to do, or missed if the day is past.
    #[default]
    Planned,
    /// Done.
    Done,
    /// Left out on purpose.
    Skipped,
}

/// The workout of the library that a session's copy was taken from. It may have
/// changed since, or be gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkoutOrigin {
    /// Which.
    pub id: Id<LibraryWorkout>,
    /// As it was at this revision.
    pub revision: u32,
}

/// The workout of a session: a copy, so that what was planned, and what was
/// ridden, does not change when the library does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedWorkout {
    /// Where it was taken from, if from the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<WorkoutOrigin>,
    /// The copy.
    pub workout: Workout,
}

impl From<Workout> for PlannedWorkout {
    fn from(workout: Workout) -> Self {
        Self {
            origin: None,
            workout,
        }
    }
}

impl From<&Record<LibraryWorkout>> for PlannedWorkout {
    fn from(record: &Record<LibraryWorkout>) -> Self {
        Self {
            origin: Some(WorkoutOrigin {
                id: record.id,
                revision: record.revision,
            }),
            workout: record.data.workout.clone(),
        }
    }
}

/// A test that a session asks for. How it is ridden is the rider's choice, and may still
/// change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlannedTest {
    /// Of the FTP, by the protocol of the setting
    /// [`FTP_TEST`](super::settings::FTP_TEST).
    Ftp,
}

impl PlannedTest {
    /// Its name, for a session that has none of its own.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ftp => "FTP test",
        }
    }
}

/// A session in the calendar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedSession {
    /// The day, where the rider is.
    pub date: Date,
    /// What the calendar shows.
    pub title: String,
    /// The plan it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Id<Plan>>,
    /// The session of the plan that put it there, if following it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Id<PlanSession>>,
    /// What to ride. None for a session without a set course of things, such as
    /// a long ride outdoors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<PlannedWorkout>,
    /// A test, in place of a workout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<PlannedTest>,
    /// How long it is meant to take, in seconds, if neither a workout nor a test says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u32>,
    /// Whatever there is to say about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Where it stands.
    #[serde(default)]
    pub status: SessionStatus,
    /// The ride that fulfilled it. A ride fulfils one session at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<Id<Ride>>,
    /// The day it was first planned for, if it was moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<Date>,
    /// The day it was on until a ride from a file, of another day, was said to be it:
    /// where it goes back to if that ride stops fulfilling it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_before_ride: Option<Date>,
    /// A followed plan held it when a ride from a file was said to be it. Parted from
    /// that ride after the plan was stopped or deleted, it leaves the calendar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held_by_plan: bool,
}

impl PlannedSession {
    /// A session on a day, without a workout.
    #[must_use]
    pub fn new(date: Date, title: impl Into<String>) -> Self {
        Self {
            date,
            title: title.into(),
            plan: None,
            slot: None,
            workout: None,
            test: None,
            duration_s: None,
            notes: String::new(),
            status: SessionStatus::Planned,
            ride: None,
            moved_from: None,
            day_before_ride: None,
            held_by_plan: false,
        }
    }

    /// A session on a day with this workout, named after it.
    #[must_use]
    pub fn with_workout(date: Date, workout: impl Into<PlannedWorkout>) -> Self {
        let workout = workout.into();
        Self {
            workout: Some(workout.clone()),
            ..Self::new(date, workout.workout.name)
        }
    }

    /// The workout to ride, if there is one: its own, or that of the test it asks for,
    /// by the protocol the rider has chosen.
    #[must_use]
    pub fn workout_by(&self, protocol: FtpProtocol) -> Option<Cow<'_, Workout>> {
        match (&self.workout, self.test) {
            (Some(planned), _) => Some(Cow::Borrowed(&planned.workout)),
            (None, Some(PlannedTest::Ftp)) => Some(Cow::Owned(protocol.workout())),
            (None, None) => None,
        }
    }

    /// How long it is meant to take, if that is known.
    #[must_use]
    pub fn planned_duration(&self, protocol: FtpProtocol) -> Option<Duration> {
        self.workout_by(protocol)
            .map(|workout| workout.duration())
            .or_else(|| Some(Duration::from_secs(self.duration_s?.into())))
    }

    /// The same with the workout of the test in the place of the test, for whoever knows
    /// only workouts: another platform.
    #[must_use]
    pub fn with_test_as_workout(mut self, protocol: FtpProtocol) -> Self {
        if self.test.is_some() {
            let workout = self.workout_by(protocol).map(Cow::into_owned);
            self.workout = workout.map(PlannedWorkout::from);
            self.test = None;
        }
        self
    }

    /// Puts it on another day and remembers the first one.
    pub fn move_to(&mut self, date: Date) {
        let first = self.moved_from.unwrap_or(self.date);
        self.date = date;
        self.moved_from = Some(first).filter(|first| *first != date);
    }

    /// Has a ride of the day `on` fulfil it. It moves to that day: the calendar shows
    /// what was done when it was done. With no day, a ride that is not known, it stays.
    /// A ride from a file may turn out to be another: with one (`from_file`) the session
    /// remembers where it was.
    pub fn fulfil(&mut self, ride: Id<Ride>, on: Option<Date>, from_file: bool) {
        if let Some(on) = on.filter(|on| *on != self.date) {
            self.day_before_ride = from_file.then_some(self.date);
            self.move_to(on);
        }
        self.status = SessionStatus::Done;
        self.ride = Some(ride);
    }

    /// Has it to do again, on the day it was on before its ride moved it.
    pub fn release_ride(&mut self) {
        self.status = SessionStatus::Planned;
        self.ride = None;
        self.held_by_plan = false;
        if let Some(day) = self.day_before_ride.take() {
            self.move_to(day);
        }
    }
}

/// A session has a workout, a test or a length, or none of them.
pub(super) fn check_length(
    report: &mut Report,
    has_workout: bool,
    test: Option<PlannedTest>,
    has_length: bool,
) {
    report.ensure(
        !(has_workout && test.is_some()),
        "test",
        "must be left out: there is a workout",
    );
    report.ensure(
        !(has_workout && has_length),
        "duration_s",
        "must be left out: the workout says how long it takes",
    );
    report.ensure(
        !(test.is_some() && has_length),
        "duration_s",
        "must be left out: the test says how long it takes",
    );
}

/// The length of a session that says its own.
pub(super) fn check_duration(report: &mut Report, duration_s: Option<u32>) {
    if let Some(seconds) = duration_s {
        report.within("duration_s", seconds.into(), 60.0, LONGEST_SESSION_S);
    }
}

/// What a session of a plan and one of the calendar say alike.
fn check_content(
    report: &mut Report,
    notes: &str,
    workout: Option<&PlannedWorkout>,
    test: Option<PlannedTest>,
    duration_s: Option<u32>,
) {
    report.text("notes", notes, NOTE);
    if let Some(planned) = workout {
        report.field("workout", |report| {
            report.field("workout", |report| planned.workout.check(report));
        });
    }
    check_length(report, workout.is_some(), test, duration_s.is_some());
    check_duration(report, duration_s);
}

impl Validate for PlannedSession {
    fn check(&self, report: &mut Report) {
        report.title("title", &self.title, LINE);
        check_content(
            report,
            &self.notes,
            self.workout.as_ref(),
            self.test,
            self.duration_s,
        );
        report.ensure(
            self.slot.is_none() || self.plan.is_some(),
            "slot",
            "is of no plan",
        );
        report.ensure(
            self.ride.is_none() || self.status == SessionStatus::Done,
            "status",
            "must be done: there is a ride for it",
        );
        report.ensure(
            self.moved_from != Some(self.date),
            "moved_from",
            "is the day it is planned for",
        );
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_moved_session_remembers_its_first_day_only() {
        let mut session = PlannedSession::new(date(2026, 12, 22), "Long ride");
        session.move_to(date(2026, 12, 23));
        session.move_to(date(2026, 12, 24));
        assert_eq!(session.moved_from, Some(date(2026, 12, 22)));
        assert_eq!(session.validate(), Ok(()));
        session.move_to(date(2026, 12, 22));
        assert_eq!(session.moved_from, None);
    }

    #[test]
    fn phases_are_in_order_within_the_plan_and_do_not_overlap() {
        let phase = |first_week, last_week| Phase {
            name: "p".to_owned(),
            first_week,
            last_week,
            notes: String::new(),
        };
        let plan = Plan {
            name: "Plan".to_owned(),
            weeks: 8,
            phases: vec![phase(1, 4), phase(4, 3), phase(9, 9)],
            ..Plan::default()
        };
        assert_eq!(
            plan.validate().map_err(|e| e.to_string()),
            Err("phases[1].last_week: is before the first; \
                 phases[1].first_week: is not after the end of the phase before; \
                 phases[2].last_week: is after the plan's 8 weeks"
                .to_owned())
        );
    }

    #[test]
    fn a_standing_is_of_weeks_from_a_monday() {
        let with = |standing| {
            let plan = Plan {
                name: "Plan".to_owned(),
                standing,
                ..Plan::default()
            };
            plan.validate().map_err(|e| e.to_string())
        };
        assert_eq!(
            with(Standing::Followed {
                starts: date(2027, 1, 5),
                from_week: 0
            }),
            Err("standing.starts: must be a Monday; \
                 standing.from_week: weeks count from 1"
                .to_owned())
        );
        assert!(with(Standing::Stopped { after_week: 0 }).is_err());
    }

    #[test]
    fn a_slot_is_of_a_plan() {
        let session = PlannedSession {
            slot: Some(Id::derived(jiff::Timestamp::UNIX_EPOCH, "slot")),
            ..PlannedSession::new(date(2026, 12, 22), "Ride")
        };
        assert_eq!(
            session.validate().map_err(|e| e.to_string()),
            Err("slot: is of no plan".to_owned())
        );
    }

    #[test]
    fn codes_are_short_and_plain() {
        for code in ["E", "E+T", "SS1", "ou_2.b-3"] {
            assert!(is_code(code), "{code}");
        }
        for code in ["", "SS 1", "é", "#1", "12345678901234567"] {
            assert!(!is_code(code), "{code}");
        }
    }
}
