//! A week's load, in one place: the calendar's weeks, the home page's line and what the
//! coach is told all read it.

use crate::view::format::whole;

/// The load of a week: what was ridden, and what is still planned. Every ride of its days
/// counts, of a plan or not, and every session still to ride, of all plans together. A
/// session that was missed or skipped counts for nothing, and one whose load is unknown
/// (a length only, no FTP) cannot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct WeekLoad {
    /// Of the rides.
    pub(crate) done: f64,
    /// Estimated, of the sessions of today and later that are not ridden.
    pub(crate) to_come: f64,
}

impl WeekLoad {
    pub(crate) fn total(self) -> f64 {
        self.done + self.to_come
    }

    /// It in words, after `lead`: "Load 222", "Load 375", and with both "Load 123 of 373".
    /// None where there is none to tell.
    pub(crate) fn words(self, lead: &str) -> Option<String> {
        let shown = |load: f64| load.round() > 0.0;
        if !shown(self.total()) {
            return None;
        }
        let total = whole(self.total());
        Some(if shown(self.done) && shown(self.to_come) {
            format!("{lead} {} of {total}", whole(self.done))
        } else {
            format!("{lead} {total}")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(done: f64, to_come: f64) -> Option<String> {
        WeekLoad { done, to_come }.words("Load")
    }

    #[test]
    fn a_week_is_told_by_what_is_in_it() {
        assert_eq!(words(222.0, 0.0).as_deref(), Some("Load 222"));
        assert_eq!(words(0.0, 374.6).as_deref(), Some("Load 375"));
        assert_eq!(words(123.0, 250.4).as_deref(), Some("Load 123 of 373"));
        assert_eq!(words(0.0, 0.0), None);
        assert_eq!(words(0.2, 0.2), None);
    }
}
