//! What is wrong with a piece of data, and where.
//!
//! Plans, workouts and profile values are written by people, by files and by a
//! coach that only learns from the answer it gets. So a check does not stop at
//! the first mistake: it collects [`Problems`], each with the path of the value
//! at fault. Paths are written as in JSON and count from 0:
//! `steps[1].steps[0].target.low`.

use core::fmt;

use serde::de::DeserializeOwned;

/// How many problems are written out in an error message.
const SHOWN: usize = 20;

/// One thing that is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where, from the outermost value inwards; empty for the value as a whole.
    pub path: String,
    /// What, as the rest of a sentence about that value.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

/// Everything that is wrong with a value. Never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problems(Vec<Problem>);

impl Problems {
    /// A single problem.
    #[must_use]
    pub fn one(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self(vec![Problem {
            path: path.into(),
            message: message.into(),
        }])
    }

    /// The problems, in document order.
    #[must_use]
    pub fn all(&self) -> &[Problem] {
        &self.0
    }
}

impl fmt::Display for Problems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, problem) in self.0.iter().take(SHOWN).enumerate() {
            if index > 0 {
                f.write_str("; ")?;
            }
            problem.fmt(f)?;
        }
        match self.0.len().saturating_sub(SHOWN) {
            0 => Ok(()),
            more => write!(f, "; and {more} more"),
        }
    }
}

impl core::error::Error for Problems {}

/// Collects problems while a value is walked through.
#[derive(Debug, Default)]
pub struct Report {
    path: String,
    problems: Vec<Problem>,
}

impl Report {
    /// Looks at the field `name` of the present value.
    pub fn field<R>(&mut self, name: &str, look: impl FnOnce(&mut Self) -> R) -> R {
        let parent = self.path.len();
        if parent > 0 {
            self.path.push('.');
        }
        self.path.push_str(name);
        let result = look(self);
        self.path.truncate(parent);
        result
    }

    /// Looks at element `index` of the present list.
    pub fn item<R>(&mut self, index: usize, look: impl FnOnce(&mut Self) -> R) -> R {
        let parent = self.path.len();
        self.path.push_str(&format!("[{index}]"));
        let result = look(self);
        self.path.truncate(parent);
        result
    }

    /// Notes a problem with the present value.
    pub fn problem(&mut self, message: impl Into<String>) {
        self.problems.push(Problem {
            path: self.path.clone(),
            message: message.into(),
        });
    }

    /// Notes a problem with the field `name` unless it is as it should be.
    pub fn ensure(&mut self, is_right: bool, name: &str, message: impl Into<String>) {
        if !is_right {
            self.field(name, |report| report.problem(message));
        }
    }

    /// Checks that the number in the field `name` is from `low` to `high`.
    pub fn within(&mut self, name: &str, value: f64, low: f64, high: f64) {
        // Written so that NaN fails.
        let is_within = value >= low && value <= high;
        self.ensure(
            is_within,
            name,
            format!("must be from {low} to {high}, not {value}"),
        );
    }

    /// Checks that the text in the field `name` says something and is no longer
    /// than `longest` characters.
    pub fn title(&mut self, name: &str, text: &str, longest: usize) {
        self.ensure(!text.trim().is_empty(), name, "must not be empty");
        self.text(name, text, longest);
    }

    /// Checks that the text in the field `name` is no longer than `longest`
    /// characters.
    pub fn text(&mut self, name: &str, text: &str, longest: usize) {
        let length = text.chars().count();
        self.ensure(
            length <= longest,
            name,
            format!("must have at most {longest} characters, not {length}"),
        );
    }

    /// Whether nothing was wrong so far.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.problems.is_empty()
    }

    /// The result of the walk.
    ///
    /// # Errors
    /// The [`Problems`] noted, if any.
    pub fn finish(self) -> Result<(), Problems> {
        if self.is_clean() {
            Ok(())
        } else {
            Err(Problems(self.problems))
        }
    }
}

/// A value that can be checked by itself, without looking anything up.
pub trait Validate {
    /// Notes everything that is wrong with it.
    fn check(&self, report: &mut Report);

    /// Checks it.
    ///
    /// # Errors
    /// Everything that is wrong with it.
    fn validate(&self) -> Result<(), Problems> {
        let mut report = Report::default();
        self.check(&mut report);
        report.finish()
    }
}

/// What to say of a document that is not of the version this app reads.
pub(crate) fn other_version(known: u32, found: u32) -> String {
    let remedy = if found > known {
        ": a newer app is needed to read it"
    } else {
        ""
    };
    format!("must be {known}, not {found}{remedy}")
}

/// Reads a value from JSON and checks it.
///
/// # Errors
/// What is wrong with it: the first thing if it does not have the right shape,
/// everything if it has the shape and not the right values.
pub fn from_json<T: DeserializeOwned + Validate>(json: &str) -> Result<T, Problems> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    let value: T = located(serde_path_to_error::deserialize(&mut deserializer))?;
    deserializer
        .end()
        .map_err(|error| Problems::one("", error.to_string()))?;
    value.validate()?;
    Ok(value)
}

/// As [`from_json`], from JSON that has been parsed already.
///
/// # Errors
/// As [`from_json`].
pub fn from_value<T: DeserializeOwned + Validate>(json: serde_json::Value) -> Result<T, Problems> {
    let value: T = located(serde_path_to_error::deserialize(json))?;
    value.validate()?;
    Ok(value)
}

fn located<T>(
    result: Result<T, serde_path_to_error::Error<serde_json::Error>>,
) -> Result<T, Problems> {
    result.map_err(|error| {
        let path = error.path().to_string();
        // The path of a whole document is ".", and unknown parts are "?".
        let path = if path == "." { String::new() } else { path };
        Problems::one(path, error.into_inner().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_say_where_they_are() {
        let mut report = Report::default();
        report.field("steps", |report| {
            report.item(1, |report| {
                report.within("low", f64::NAN, 0.0, 200.0);
                report.field("cue", |report| report.problem("is odd"));
            });
        });
        report.title("name", " ", 10);
        assert_eq!(
            report.finish().map_err(|problems| problems.to_string()),
            Err(
                "steps[1].low: must be from 0 to 200, not NaN; steps[1].cue: is odd; \
                 name: must not be empty"
                    .to_owned()
            )
        );
        assert_eq!(Report::default().finish(), Ok(()));
    }

    #[test]
    fn a_long_list_is_cut_short_in_the_message_only() {
        let mut report = Report::default();
        for _ in 0..SHOWN + 5 {
            report.problem("no");
        }
        let problems = report.finish();
        assert!(problems.as_ref().is_err_and(|p| p.all().len() == SHOWN + 5));
        assert!(problems.is_err_and(|p| p.to_string().ends_with("no; and 5 more")));
    }
}
