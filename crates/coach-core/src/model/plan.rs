//! Plans, the library of workouts and the sessions in the calendar.

use core::time::Duration;
use std::borrow::Cow;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Id, LINE, NOTE, Record, Ride};
use crate::ftp_test::FtpProtocol;
use crate::problem::{Report, Validate};
use crate::workout::Workout;

/// Longest planned session.
const LONGEST_SESSION_S: f64 = 48.0 * 3600.0;

/// What a plan works towards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalEvent {
    /// Its name.
    pub name: String,
    /// The day.
    pub date: Date,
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
    /// First day.
    pub start: Date,
    /// Last day.
    pub end: Date,
    /// What it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// A training plan: what it is for and how it is divided. Its sessions are
/// entries of the calendar that name it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Its name.
    pub name: String,
    /// What it works towards, if anything in particular.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalEvent>,
    /// Its phases, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<Phase>,
    /// Everything else: rules, fuelling, what to do in a bad week.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// No longer followed, kept to look at.
    #[serde(default)]
    pub is_archived: bool,
}

impl Validate for Plan {
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LINE);
        report.text("notes", &self.notes, NOTE);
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
                    report.ensure(phase.start <= phase.end, "end", "is before the start");
                    let previous = index.checked_sub(1).map(|index| &self.phases[index]);
                    report.ensure(
                        previous.is_none_or(|previous| previous.end < phase.start),
                        "start",
                        "is not after the end of the phase before",
                    );
                });
            }
        });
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
}

impl PlannedSession {
    /// A session on a day, without a workout.
    #[must_use]
    pub fn new(date: Date, title: impl Into<String>) -> Self {
        Self {
            date,
            title: title.into(),
            plan: None,
            workout: None,
            test: None,
            duration_s: None,
            notes: String::new(),
            status: SessionStatus::Planned,
            ride: None,
            moved_from: None,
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

impl Validate for PlannedSession {
    fn check(&self, report: &mut Report) {
        report.title("title", &self.title, LINE);
        report.text("notes", &self.notes, NOTE);
        if let Some(planned) = &self.workout {
            report.field("workout", |report| {
                report.field("workout", |report| planned.workout.check(report));
            });
        }
        check_length(
            report,
            self.workout.is_some(),
            self.test,
            self.duration_s.is_some(),
        );
        if let Some(seconds) = self.duration_s {
            report.within("duration_s", seconds.into(), 60.0, LONGEST_SESSION_S);
        }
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
    fn phases_are_in_order_and_do_not_overlap() {
        let phase = |start, end| Phase {
            name: "p".to_owned(),
            start,
            end,
            notes: String::new(),
        };
        let plan = Plan {
            name: "Plan".to_owned(),
            phases: vec![
                phase(date(2026, 12, 7), date(2027, 1, 3)),
                phase(date(2027, 1, 3), date(2027, 1, 1)),
            ],
            ..Plan::default()
        };
        assert_eq!(
            plan.validate().map_err(|e| e.to_string()),
            Err("phases[1].end: is before the start; \
                 phases[1].start: is not after the end of the phase before"
                .to_owned())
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
