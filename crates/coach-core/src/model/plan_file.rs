//! Plans as files, to be shared, kept under version control and used in tests.
//!
//! ```json
//! {
//!   "format": "coach-plan",
//!   "version": 2,
//!   "name": "Spring",
//!   "goal": {"name": "Gran Fondo", "date": "2027-04-03", "notes": "160 km"},
//!   "weeks": 13,
//!   "phases": [{"name": "Base", "first_week": 1, "last_week": 4}],
//!   "notes": "Rest when ill.",
//!   "workouts": [
//!     {"code": "SS1", "workout": {"name": "Sweet spot 3 × 10", "steps": [
//!       {"duration_s": 600, "target": {"type": "steady", "value": 90, "unit": "percent_ftp"}}
//!     ]}}
//!   ],
//!   "sessions": [
//!     {"week": 1, "day": "tuesday", "workout": "SS1"},
//!     {"week": 1, "day": "saturday", "title": "Long ride", "duration_s": 9900, "notes": "Outdoors."},
//!     {"week": 4, "day": "thursday", "test": "ftp"}
//!   ]
//! }
//! ```
//!
//! A workout is written as in [`crate::workout::json`]. A session names its
//! workout by code; where it differs from the library's, the whole workout
//! stands in place of the code. A session that is an FTP test says so and leaves the
//! protocol, and with it the length, to the rider. One with neither needs a title.
//!
//! The file holds what is planned, in weeks and days, not dates: the goal's day is the
//! one date it may have. It holds neither identifiers nor what became of the plan:
//! whether it is followed, what was done, moved or skipped. As with workouts, unknown fields are
//! errors and a version higher than ours is refused.

use std::collections::BTreeSet;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::plan::{MOST_WEEKS, check_duration, check_length};
use super::{GoalEvent, InWeeks, LINE, NOTE, Phase, Plan, PlanDay, PlannedTest, Standing, is_code};
use crate::problem::{Problems, Report, Validate};
use crate::workout::{Workout, json as workout_json};

/// Value of a plan file's `format` field.
pub const PLAN_FORMAT: &str = "coach-plan";
/// Newest version of the format this code reads, and the one it writes.
pub const PLAN_VERSION: u32 = 2;

/// Most sessions in one plan.
const MOST_SESSIONS: usize = 2000;
/// Most workouts in one plan.
const MOST_WORKOUTS: usize = 500;

/// The mark of a plan file: written always, checked when it is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Format;

impl Serialize for Format {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(PLAN_FORMAT)
    }
}

impl<'de> Deserialize<'de> for Format {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let format = String::deserialize(deserializer)?;
        if format == PLAN_FORMAT {
            Ok(Self)
        } else {
            Err(D::Error::custom(format!(
                "must be \"{PLAN_FORMAT}\", not \"{format}\""
            )))
        }
    }
}

/// The version of a plan file, likewise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Version;

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(PLAN_VERSION)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let version = u32::deserialize(deserializer)?;
        if version == PLAN_VERSION {
            Ok(Self)
        } else {
            Err(D::Error::custom(refused_version(version)))
        }
    }
}

/// Why a plan file of `version` is not read.
fn refused_version(version: u32) -> String {
    let refused = crate::problem::other_version(PLAN_VERSION, version);
    if version < PLAN_VERSION {
        format!("{refused}: this file is of an earlier version of the app, which wrote dates")
    } else {
        refused
    }
}

/// A plan with its workouts and sessions, on its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanFile {
    /// [`PLAN_FORMAT`].
    #[serde(default)]
    pub format: Format,
    /// [`PLAN_VERSION`].
    #[serde(default)]
    pub version: Version,
    /// The plan's name.
    pub name: String,
    /// What it works towards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalEvent>,
    /// How many weeks it has.
    pub weeks: u16,
    /// Its phases, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<Phase>,
    /// Everything else there is to say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Its workouts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workouts: Vec<PlanWorkout>,
    /// Its sessions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<FileSession>,
}

/// A workout of a plan file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanWorkout {
    /// The code it goes by.
    pub code: String,
    /// The workout.
    pub workout: Workout,
}

/// A session of a plan file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSession {
    /// The week, from 1.
    pub week: u16,
    /// The day of that week.
    pub day: PlanDay,
    /// What the calendar shows. Default: the name of the workout or the test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What to ride.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<WorkoutRef>,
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

impl InWeeks for FileSession {
    fn week(&self) -> u16 {
        self.week
    }

    fn day(&self) -> PlanDay {
        self.day
    }
}

/// The workout of a session: a workout of the file, or one of its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum WorkoutRef {
    /// By its code.
    Code(String),
    /// In full.
    Inline(Workout),
}

impl<'de> Deserialize<'de> for WorkoutRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // By hand: an untagged enum forgets what was wrong with the workout.
        match Value::deserialize(deserializer)? {
            Value::String(code) => Ok(Self::Code(code)),
            workout => serde_json::from_value(workout)
                .map(Self::Inline)
                .map_err(D::Error::custom),
        }
    }
}

impl PlanFile {
    /// The plan itself.
    #[must_use]
    pub fn plan(&self) -> Plan {
        Plan {
            name: self.name.clone(),
            goal: self.goal.clone(),
            weeks: self.weeks,
            phases: self.phases.clone(),
            notes: self.notes.clone(),
            standing: Standing::NotFollowed,
        }
    }

    /// The workout with this code, in upper or lower case.
    #[must_use]
    pub fn workout(&self, code: &str) -> Option<&Workout> {
        self.workouts
            .iter()
            .find(|workout| workout.code.eq_ignore_ascii_case(code))
            .map(|workout| &workout.workout)
    }

    /// Reads and checks a plan file.
    ///
    /// # Errors
    /// What is wrong with it.
    pub fn from_json(json: &str) -> Result<Self, Problems> {
        // Before the rest: an earlier version is told as such, not by its first field
        // that is another's.
        let version = serde_json::from_str::<Value>(json)
            .ok()
            .and_then(|value| value.get("version")?.as_u64())
            .and_then(|version| u32::try_from(version).ok())
            .filter(|version| *version != PLAN_VERSION);
        if let Some(version) = version {
            return Err(Problems::one("version", refused_version(version)));
        }
        crate::problem::from_json(json)
    }

    /// Writes it as a file.
    #[must_use]
    pub fn to_json(&self) -> String {
        // Strings, numbers and lists of them: there is nothing to fail.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

impl Validate for PlanFile {
    fn check(&self, report: &mut Report) {
        self.plan().check(report);
        for (name, count, most) in [
            ("workouts", self.workouts.len(), MOST_WORKOUTS),
            ("sessions", self.sessions.len(), MOST_SESSIONS),
        ] {
            report.ensure(
                count <= most,
                name,
                format!("must be at most {most}, not {count}"),
            );
        }
        let mut codes = BTreeSet::new();
        report.field("workouts", |report| {
            for (index, workout) in self.workouts.iter().enumerate() {
                report.item(index, |report| {
                    report.ensure(
                        is_code(&workout.code),
                        "code",
                        "must be 1 to 16 letters, digits and +-_.",
                    );
                    report.ensure(
                        codes.insert(workout.code.to_ascii_lowercase()),
                        "code",
                        format!("\"{}\" is there twice", workout.code),
                    );
                    report.field("workout", |report| workout.workout.check(report));
                });
            }
        });
        report.field("sessions", |report| {
            for (index, session) in self.sessions.iter().enumerate() {
                report.item(index, |report| self.check_session(session, report));
            }
        });
    }
}

impl PlanFile {
    fn check_session(&self, session: &FileSession, report: &mut Report) {
        report.text("notes", &session.notes, NOTE);
        report.within(
            "week",
            session.week.into(),
            1.0,
            self.weeks.min(MOST_WEEKS).into(),
        );
        match &session.title {
            Some(title) => report.title("title", title, LINE),
            None => report.ensure(
                session.workout.is_some() || session.test.is_some(),
                "title",
                "is missing, and there is no workout to name the session after",
            ),
        }
        match &session.workout {
            Some(WorkoutRef::Code(code)) => report.ensure(
                self.workout(code).is_some(),
                "workout",
                format!("\"{code}\" is not the code of a workout of this plan"),
            ),
            Some(WorkoutRef::Inline(workout)) => {
                report.field("workout", |report| workout.check(report));
            }
            None => {}
        }
        check_length(
            report,
            session.workout.is_some(),
            session.test,
            session.duration_s.is_some(),
        );
        check_duration(report, session.duration_s);
    }
}

/// A file of ours that can be imported.
#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    /// A plan with its workouts and sessions.
    Plan(Box<PlanFile>),
    /// A single workout.
    Workout(Workout),
}

impl Document {
    /// Reads and checks a file, whichever kind it is.
    ///
    /// # Errors
    /// What is wrong with it. Without a `format` that is ours there is only that
    /// to say.
    pub fn from_json(json: &str) -> Result<Self, Problems> {
        let value: Value =
            serde_json::from_str(json).map_err(|error| Problems::one("", error.to_string()))?;
        match value.get("format").and_then(Value::as_str) {
            Some(PLAN_FORMAT) => PlanFile::from_json(json).map(Box::new).map(Self::Plan),
            Some(workout_json::FORMAT) => Workout::from_json(json).map(Self::Workout),
            _ => Err(Problems::one(
                "format",
                format!("must be \"{PLAN_FORMAT}\" or \"{}\"", workout_json::FORMAT),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::workout::json::tests::workouts;

    /// The example of the module's documentation.
    fn documented() -> String {
        include_str!("plan_file.rs")
            .lines()
            .skip_while(|line| *line != "//! ```json")
            .skip(1)
            .take_while(|line| *line != "//! ```")
            .map(|line| line.trim_start_matches("//!"))
            .collect()
    }

    #[test]
    fn the_documented_example_is_read_and_written() -> Result<(), Problems> {
        let plan = PlanFile::from_json(&documented())?;
        assert!(plan.workout("ss1").is_some() && plan.workout("SS2").is_none());
        assert_eq!(plan.sessions.len(), 3);
        let value = |text: &str| serde_json::from_str::<Value>(text).ok();
        assert_eq!(value(&plan.to_json()), value(&documented()));
        assert_eq!(
            Document::from_json(&documented()),
            Ok(Document::Plan(Box::new(plan)))
        );
        Ok(())
    }

    #[test]
    fn a_file_of_version_1_is_refused_in_so_many_words() {
        // As version 1 wrote it, with the version after what it cannot read any more.
        let old = r#"{"format": "coach-plan", "name": "Old",
            "phases": [{"name": "Base", "start": "2027-01-04", "end": "2027-01-31"}],
            "sessions": [{"date": "2027-01-05", "title": "Ride"}], "version": 1}"#;
        let refused = "version: must be 2, not 1: this file is of an earlier version of \
                       the app, which wrote dates";
        assert_eq!(
            PlanFile::from_json(old).map_err(|e| e.to_string()),
            Err(refused.to_owned())
        );
        assert_eq!(
            Document::from_json(old).map_err(|e| e.to_string()),
            Err(refused.to_owned())
        );
    }

    #[test]
    fn a_file_is_told_by_its_format() {
        let workout = r#"{"format": "coach-workout", "version": 1, "name": "w", "steps": [
            {"duration_s": 60, "target": {"type": "free_ride"}}]}"#;
        assert!(matches!(
            Document::from_json(workout),
            Ok(Document::Workout(_))
        ));
        for other in ["{}", "[]", r#"{"format": "zwo"}"#] {
            assert_eq!(
                Document::from_json(other).map_err(|e| e.to_string()),
                Err("format: must be \"coach-plan\" or \"coach-workout\"".to_owned())
            );
        }
    }

    #[test]
    fn mistakes_are_reported_with_their_place() {
        let with = |old: &str, new: &str| {
            assert!(documented().contains(old), "{old}");
            PlanFile::from_json(&documented().replace(old, new))
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        for (old, new, problem) in [
            (
                r#""workout": "SS1""#,
                r#""workout": "SS9""#,
                "sessions[0].workout: \"SS9\" is not the code of a workout of this plan",
            ),
            (
                r#""title": "Long ride", "#,
                "",
                "sessions[1].title: is missing, and there is no workout to name the session after",
            ),
            (
                r#""code": "SS1""#,
                r#""code": "SS 1""#,
                "workouts[0].code: must be 1 to 16 letters, digits and +-_.; \
                 sessions[0].workout: \"SS1\" is not the code of a workout of this plan",
            ),
            (
                r#""test": "ftp""#,
                r#""test": "ftp", "duration_s": 2700"#,
                "sessions[2].duration_s: must be left out: the test says how long it takes",
            ),
            (
                r#""test": "ftp""#,
                r#""test": "ftp", "workout": "SS1""#,
                "sessions[2].test: must be left out: there is a workout",
            ),
            ("2027-04-03", "2027-04-31", "goal.date: "),
            (
                r#""week": 4"#,
                r#""week": 14"#,
                "sessions[2].week: must be from 1 to 13, not 14",
            ),
            (
                r#""day": "tuesday""#,
                r#""day": "tue""#,
                "sessions[0].day: ",
            ),
            (
                r#""last_week": 4"#,
                r#""last_week": 14"#,
                "phases[0].last_week: is after the plan's 13 weeks",
            ),
            (
                r#""value": 90"#,
                r#""valeu": 90"#,
                "workouts[0].workout: steps[0].target.valeu: is not a known field",
            ),
            (
                r#""value": 90"#,
                r#""value": 900"#,
                "workouts[0].workout.steps[0].target: asks for 900 % of FTP",
            ),
            (
                r#""version": 2"#,
                r#""version": 3"#,
                "version: must be 2, not 3: a newer app is needed",
            ),
            (
                r#""notes": "Rest"#,
                r#""note": "Rest"#,
                "note: unknown field `note`",
            ),
        ] {
            let found = with(old, new);
            assert!(
                found
                    .as_ref()
                    .is_err_and(|found| found.starts_with(problem)),
                "{found:?} is not {problem}"
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn what_is_written_reads_back_the_same(
            name in "[^\\s].{0,20}",
            notes in ".{0,40}",
            workouts in proptest::collection::vec(workouts(), 1..4),
            sessions in proptest::collection::vec(
                (1_u16..30, 0_usize..7, proptest::option::of(".{1,10}"), 0_usize..8, 60_u32..9999),
                0..12),
        ) {
            let sessions = sessions.into_iter().map(|(week, day, title, which, duration)| {
                // Some by code, some in full, some without a workout.
                let workout = match which {
                    0..4 => workouts.get(which).map(|_| WorkoutRef::Code(format!("w{which}"))),
                    4..6 => workouts.first().cloned().map(WorkoutRef::Inline),
                    _ => None,
                };
                let test = (which == 7).then_some(PlannedTest::Ftp);
                FileSession {
                    week,
                    day: PlanDay::ALL[day],
                    title,
                    duration_s: (workout.is_none() && test.is_none()).then_some(duration),
                    workout,
                    test,
                    notes: notes.clone(),
                }
            }).collect();
            let workouts = workouts.into_iter().enumerate().map(|(index, workout)| PlanWorkout {
                code: format!("W{index}"),
                workout,
            }).collect();
            let plan = PlanFile {
                name, notes, weeks: 30, workouts, sessions, ..PlanFile::default()
            };
            let read: Result<PlanFile, _> = serde_json::from_str(&plan.to_json());
            prop_assert_eq!(read.map_err(|e| e.to_string()), Ok(plan));
        }
    }
}
