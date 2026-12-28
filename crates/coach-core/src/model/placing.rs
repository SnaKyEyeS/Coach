//! Where the sessions of a plan fall on the calendar.
//!
//! A plan is written in weeks and days and has no dates. Following it gives the Monday of
//! the first week that is ridden, which need not be week 1. [`place`] is the one rule from
//! there to dates: following, its preview and whoever shows what a change would do to the
//! calendar use it.

use jiff::civil::{Date, Weekday};
use jiff::{Span, ToSpan as _};
use serde::{Deserialize, Serialize};

use super::Record;
use crate::problem::{Report, Validate};

/// A day of a plan's week, Monday first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanDay {
    /// The first.
    Monday,
    /// The second.
    Tuesday,
    /// The third.
    Wednesday,
    /// The fourth.
    Thursday,
    /// The fifth.
    Friday,
    /// The sixth.
    Saturday,
    /// The last.
    Sunday,
}

impl PlanDay {
    /// Every day, in order.
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// The day of this date.
    #[must_use]
    pub fn of(date: Date) -> Self {
        Self::from(date.weekday())
    }

    /// How many days after Monday it is.
    #[must_use]
    pub fn after_monday(self) -> i64 {
        self as i64
    }
}

impl From<Weekday> for PlanDay {
    fn from(day: Weekday) -> Self {
        Self::ALL[usize::from(day.to_monday_zero_offset().unsigned_abs())]
    }
}

/// The Monday of the week that holds `date`.
#[must_use]
pub fn monday_of(date: Date) -> Date {
    let after = date.weekday().to_monday_zero_offset();
    date.saturating_sub(i64::from(after).days())
}

/// Which week `date` is in, counted from 1 for the week of the Monday `first`. None if it
/// is before that.
#[must_use]
pub fn week_number(first: Date, date: Date) -> Option<u16> {
    let days = first.until(date).ok()?.get_days();
    u16::try_from(days.div_euclid(7) + 1)
        .ok()
        .filter(|week| *week > 0)
}

/// What stands at a week and a day of a plan.
pub trait InWeeks {
    /// The week, from 1.
    fn week(&self) -> u16;
    /// The day.
    fn day(&self) -> PlanDay;
}

impl<T: InWeeks> InWeeks for Record<T> {
    fn week(&self) -> u16 {
        self.data.week()
    }

    fn day(&self) -> PlanDay {
        self.data.day()
    }
}

/// The date of a week and a day of a plan whose week `from_week` is that of the Monday
/// `starts`. None for a week before `from_week`: it is not placed.
#[must_use]
pub fn date_of(starts: Date, from_week: u16, week: u16, day: PlanDay) -> Option<Date> {
    let weeks = i64::from(week.checked_sub(from_week)?);
    let days = Span::new().try_days(weeks * 7 + day.after_monday()).ok()?;
    starts.checked_add(days).ok()
}

/// The dates of what a plan has, when week `from_week` is that of the Monday `starts`, by
/// date; things of one day keep their order. Left out are the weeks before `from_week` and
/// the days before `not_before`.
#[must_use]
pub fn place<'a, S: InWeeks>(
    sessions: impl IntoIterator<Item = &'a S>,
    starts: Date,
    from_week: u16,
    not_before: Date,
) -> Vec<(Date, &'a S)> {
    let mut placed: Vec<(Date, &S)> = sessions
        .into_iter()
        .filter_map(|session| {
            let date = date_of(starts, from_week, session.week(), session.day())?;
            (date >= not_before).then_some((date, session))
        })
        .collect();
    placed.sort_by_key(|(date, _)| *date);
    placed
}

/// Where a following begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    /// The Monday of the first week that is placed.
    pub starts: Date,
    /// Which week of the plan that is. Those before it are left out.
    pub from_week: u16,
}

/// The start with which the last week of a plan of `weeks` weeks is the one that holds
/// `goal`. `from_week` is the first week that is wished for. If its Monday would lie before
/// that of this week, the first week is the one whose Monday is this week's.
///
/// None if the goal's week is over, or there is no week `from_week`.
#[must_use]
pub fn ending_on(weeks: u16, goal: Date, today: Date, from_week: u16) -> Option<Start> {
    let (last, this) = (monday_of(goal), monday_of(today));
    if last < this || from_week == 0 || from_week > weeks {
        return None;
    }
    let before = i64::from(weeks - from_week);
    let starts = last.checked_sub(Span::new().try_weeks(before).ok()?).ok()?;
    if starts >= this {
        return Some(Start { starts, from_week });
    }
    // Fewer weeks are left than were wished for.
    let left = week_number(this, last)?;
    Some(Start {
        starts: this,
        from_week: weeks - (left - 1),
    })
}

/// How a plan is to be followed, as it is proposed: from a Monday, or so that it ends on
/// its goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    /// The Monday of the first week that is placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Date>,
    /// In the place of `starts`: the last week is the goal's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_on_goal: bool,
    /// The first week of the plan that is ridden. Default: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_week: Option<u16>,
}

impl Follow {
    /// Where it begins for a plan of `weeks` weeks with this goal day, seen on `today`.
    ///
    /// # Errors
    /// What stands in the way, in words.
    pub fn start(&self, weeks: u16, goal: Option<Date>, today: Date) -> Result<Start, String> {
        let from_week = self.from_week.unwrap_or(1);
        if !(1..=weeks).contains(&from_week) {
            return Err(format!(
                "there is no week {from_week}: the plan has {weeks}"
            ));
        }
        match (self.starts, self.ends_on_goal) {
            (Some(starts), false) => Ok(Start { starts, from_week }),
            (None, true) => {
                let goal = goal.ok_or("the plan has no goal with a date to end on")?;
                if goal < today {
                    return Err("the goal's day has passed".to_owned());
                }
                ending_on(weeks, goal, today, from_week)
                    .ok_or_else(|| "the week of the goal is over".to_owned())
            }
            _ => Err("needs either `starts` or `ends_on_goal`".to_owned()),
        }
    }
}

impl Validate for Follow {
    fn check(&self, report: &mut Report) {
        report.ensure(
            self.starts.is_some() != self.ends_on_goal,
            "starts",
            "or `ends_on_goal` is needed, one of the two",
        );
        report.ensure(
            self.starts.is_none_or(|starts| monday_of(starts) == starts),
            "starts",
            "must be a Monday",
        );
        report.ensure(self.from_week != Some(0), "from_week", "weeks count from 1");
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    struct At(u16, PlanDay);

    impl InWeeks for At {
        fn week(&self) -> u16 {
            self.0
        }

        fn day(&self) -> PlanDay {
            self.1
        }
    }

    use PlanDay::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};

    /// The dates of the sessions that are placed.
    fn dates(sessions: &[At], starts: Date, from_week: u16, not_before: Date) -> Vec<Date> {
        let placed = place(sessions, starts, from_week, not_before);
        placed.into_iter().map(|(date, _)| date).collect()
    }

    /// 2027-01-04 is a Monday.
    const START: Date = date(2027, 1, 4);

    #[test]
    fn a_plain_start_gives_each_session_its_date_in_order() {
        // Not in the order of the days.
        let sessions = [At(2, Monday), At(1, Sunday), At(1, Tuesday), At(3, Friday)];
        assert_eq!(
            dates(&sessions, START, 1, START),
            [
                date(2027, 1, 5),
                date(2027, 1, 10),
                date(2027, 1, 11),
                date(2027, 1, 22)
            ]
        );
    }

    #[test]
    fn a_later_first_week_leaves_the_earlier_ones_out() {
        let sessions = [At(1, Sunday), At(2, Sunday), At(3, Monday), At(4, Thursday)];
        assert_eq!(
            dates(&sessions, START, 3, START),
            [date(2027, 1, 4), date(2027, 1, 14)]
        );
    }

    #[test]
    fn days_before_today_are_not_placed() {
        let sessions = [At(1, Monday), At(1, Wednesday), At(1, Thursday)];
        let wednesday = date(2027, 1, 6);
        assert_eq!(
            dates(&sessions, START, 1, wednesday),
            [wednesday, date(2027, 1, 7)]
        );
    }

    #[test]
    fn ending_on_the_goal_makes_its_week_the_last() {
        // A Wednesday goal in the week of the 1st of March: eight weeks before it.
        let goal = date(2027, 3, 3);
        let start = ending_on(8, goal, date(2026, 12, 24), 1);
        assert_eq!(
            start,
            Some(Start {
                starts: date(2027, 1, 11),
                from_week: 1
            })
        );
        // What is after the goal's day in its week is placed as written.
        let sessions = [At(8, Monday), At(8, Saturday), At(8, Sunday)];
        assert_eq!(
            dates(&sessions, date(2027, 1, 11), 1, START),
            [date(2027, 3, 1), date(2027, 3, 6), date(2027, 3, 7)]
        );
    }

    #[test]
    fn ending_on_the_goal_leaves_out_the_weeks_that_are_past() {
        let goal = date(2027, 3, 3);
        // Today is the Thursday of the week of the 1st of February: five weeks are left.
        let today = date(2027, 2, 4);
        let start = Start {
            starts: date(2027, 2, 1),
            from_week: 4,
        };
        assert_eq!(ending_on(8, goal, today, 1), Some(start));
        // A wish for a week that still fits is taken, one for an earlier one is not.
        assert_eq!(
            ending_on(8, goal, today, 6),
            Some(Start {
                starts: date(2027, 2, 15),
                from_week: 6
            })
        );
        assert_eq!(ending_on(8, goal, today, 2), Some(start));
        // In the goal's own week only the last is left, and after it none.
        assert_eq!(
            ending_on(8, goal, date(2027, 3, 7), 1),
            Some(Start {
                starts: date(2027, 3, 1),
                from_week: 8
            })
        );
        assert_eq!(ending_on(8, goal, date(2027, 3, 8), 1), None);
        assert_eq!(ending_on(8, goal, today, 9), None);
    }

    #[test]
    fn a_wish_to_follow_is_resolved_or_told_why_not() {
        let today = date(2027, 2, 4);
        let on_goal = Follow {
            ends_on_goal: true,
            ..Follow::default()
        };
        let goal = Some(date(2027, 3, 3));
        assert_eq!(on_goal.start(8, goal, today).map(|s| s.from_week), Ok(4));
        assert!(on_goal.start(8, None, today).is_err());
        let from = Follow {
            starts: Some(START),
            from_week: Some(9),
            ..Follow::default()
        };
        assert!(from.start(8, None, today).is_err());
        assert_eq!(
            Follow::default().validate().map_err(|e| e.to_string()),
            Err("starts: or `ends_on_goal` is needed, one of the two".to_owned())
        );
        let tuesday = Follow {
            starts: Some(date(2027, 1, 5)),
            from_week: Some(0),
            ..Follow::default()
        };
        assert_eq!(
            tuesday.validate().map_err(|e| e.to_string()),
            Err("starts: must be a Monday; from_week: weeks count from 1".to_owned())
        );
    }

    #[test]
    fn weeks_and_days_count_from_a_monday() {
        assert_eq!(monday_of(date(2027, 1, 10)), START);
        assert_eq!(monday_of(START), START);
        assert_eq!(week_number(START, date(2027, 1, 10)), Some(1));
        assert_eq!(week_number(START, date(2027, 1, 11)), Some(2));
        assert_eq!(week_number(START, date(2027, 1, 3)), None);
        assert_eq!(PlanDay::of(date(2027, 1, 10)), Sunday);
        for (day, offset) in PlanDay::ALL.into_iter().zip(0..) {
            assert_eq!(day.after_monday(), offset);
        }
    }
}
