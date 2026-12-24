//! What is known of a course besides its points.

use serde::{Deserialize, Serialize};

use super::{LINE, NOTE};
use crate::problem::{Report, Validate};

/// A course in the library. The points stay in its file and are read when it is
/// ridden (see [`crate::course`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CourseInfo {
    /// Its name.
    pub name: String,
    /// Its file, by its name in the directory of courses.
    pub file: String,
    /// Length in metres.
    pub length_m: f64,
    /// Metres climbed.
    pub ascent_m: f64,
    /// Whatever there is to say about it, such as where it came from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Validate for CourseInfo {
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LINE);
        // A bare name: it must not lead out of the directory.
        let is_name = !self.file.is_empty()
            && self.file != "."
            && self.file != ".."
            && !self.file.contains(['/', '\\', '\0']);
        report.ensure(is_name, "file", "must be the name of a file, not a path");
        report.text("file", &self.file, LINE);
        report.within("length_m", self.length_m, 1.0, 5_000_000.0);
        report.within("ascent_m", self.ascent_m, 0.0, 200_000.0);
        report.text("note", &self.note, NOTE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_stays_in_its_directory() {
        let course = |file: &str| CourseInfo {
            name: "Muur".to_owned(),
            file: file.to_owned(),
            length_m: 1000.0,
            ascent_m: 90.0,
            note: String::new(),
        };
        assert!(course("muur.gpx").validate().is_ok());
        for file in ["", "..", "../muur.gpx", "/etc/passwd"] {
            assert!(course(file).validate().is_err(), "{file}");
        }
    }
}
