//! Independent review of following and stopping plans: the edges, a preview that leaves no
//! trace, and long rows of changes in any order after which what was ridden is as it was.
//!
//! The clock stands on Thursday 24 December 2026.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use coach_core::model::{
    Change, Draft, Follow, Id, Plan, PlanDay, PlanFile, PlanSession, PlannedSession, Proposal,
    Record, SessionStatus, Source, Standing, date_of,
};
use coach_store::{DataDir, Error, Store, Writer};
use common::{Bench, plan_file};
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use rusqlite::Connection;

use PlanDay::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday};

const THIS_WEEK: Date = date(2026, 12, 21);
const NEXT_WEEK: Date = date(2026, 12, 28);

fn import(store: &Store, name: &str, sessions: &[(u16, PlanDay, &str)]) -> Id<Plan> {
    let file = plan_file(name, sessions);
    let made = store.write(|w| w.import_plan(Source::User, &file));
    made.unwrap().plan
}

fn entries(store: &Store) -> Vec<Record<PlannedSession>> {
    store.read(|r| r.all::<PlannedSession>()).unwrap()
}

fn entry(store: &Store, title: &str) -> Record<PlannedSession> {
    let mut found = entries(store).into_iter();
    found.find(|entry| entry.data.title == title).unwrap()
}

fn slot(store: &Store, plan: Id<Plan>, title: &str) -> Record<PlanSession> {
    let sessions = store.read(|r| r.plan_sessions_of(plan)).unwrap();
    sessions
        .into_iter()
        .find(|s| s.data.title == title)
        .unwrap()
}

fn days(store: &Store) -> Vec<(Date, String)> {
    let mut days: Vec<_> = entries(store)
        .into_iter()
        .map(|entry| (entry.data.date, entry.data.title))
        .collect();
    days.sort();
    days
}

fn set_done(store: &Store, id: Id<PlannedSession>) {
    let done = |session: &mut PlannedSession| session.status = SessionStatus::Done;
    store.write(|w| w.edit(id, done)).unwrap();
}

fn draft(changes: Vec<Change>) -> Draft {
    Draft {
        changes,
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// A rider who has ridden this week begins the plan again, from its first week and this
/// week's Monday. All of its sessions are to come once more: that of week 3 was ridden in
/// the following of before, not in this one.
#[test]
fn a_plan_begun_again_in_the_same_week_has_all_of_its_sessions() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(
        store,
        "P",
        &[
            (1, Friday, "one"),
            (2, Friday, "two"),
            (3, Thursday, "three"),
            (3, Sunday, "last"),
        ],
    );
    store.write(|w| w.follow(plan, THIS_WEEK, 3)).unwrap();
    set_done(store, entry(store, "three").id);
    store.write(|w| w.stop(plan)).unwrap();
    store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();

    let three = slot(store, plan, "three").id;
    let ridden = store.read(|r| r.is_ridden(three));
    let expected = [
        (date(2026, 12, 24), "three"),
        (date(2026, 12, 25), "one"),
        (date(2027, 1, 1), "two"),
        (date(2027, 1, 7), "three"),
        (date(2027, 1, 10), "last"),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|(d, t)| (*d, (*t).to_owned()))
        .collect();
    assert_eq!(days(store), expected);
    assert!(!ridden.unwrap(), "not in this following");
}

/// The rider has changed the plan after a new content for it was proposed: what he sees in
/// the proposal is not what he would lose.
#[test]
fn a_rewriting_is_not_carried_out_over_what_was_changed_since() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "one"), (2, Friday, "two")]);
    store.write(|w| w.follow(plan, NEXT_WEEK, 1)).unwrap();
    let rewrite = Change::RewritePlan {
        id: plan,
        revision: None,
        plan: plan_file("P", &[(1, Monday, "new")]),
        follow: None,
    };
    let made = store.write(|w| w.propose(Source::Coach, draft(vec![rewrite])));
    let proposal = made.unwrap().id;
    bench.wait(Duration::from_secs(60));
    let two = slot(store, plan, "two");
    let mine = PlanSession {
        notes: "With my club, meet at nine.".to_owned(),
        day: Sunday,
        ..two.data
    };
    let changed = store.write(|w| w.change_plan_session(two.id, mine, None));
    changed.unwrap();
    let before = days(store);
    let accepted = store.write(|w| w.accept(proposal, ""));
    assert!(
        matches!(accepted, Err(Error::Stale { .. })),
        "his change is gone: {:?}",
        days(store)
    );
    assert_eq!(days(store), before);
}

/// A proposal made for an entry that was ridden since changes nothing of it.
#[test]
fn a_proposal_made_before_the_ride_does_not_touch_what_was_ridden() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "one"), (2, Friday, "two")]);
    store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    let one = entry(store, "one");
    let other = PlannedSession {
        title: "Another".to_owned(),
        ..one.data.clone()
    };
    let changes = [
        Change::ReplaceSession {
            id: one.id,
            revision: None,
            session: other,
        },
        Change::MoveSession {
            id: one.id,
            revision: None,
            to: date(2027, 1, 3),
        },
        Change::RemoveSession {
            id: one.id,
            revision: None,
        },
        Change::RemovePlanSession {
            id: slot(store, plan, "one").id,
            revision: None,
        },
    ];
    let proposals = changes.map(|change| {
        let made = store.write(|w| w.propose(Source::Coach, draft(vec![change])));
        made.unwrap().id
    });
    set_done(store, one.id);
    let ridden = entry(store, "one");
    for proposal in proposals {
        store.write(|w| w.accept(proposal, "")).unwrap_err();
        assert_eq!(entry(store, "one"), ridden);
    }
}

/// Everything in the database as text, row by row.
fn dump(store: &Store) -> Vec<String> {
    let connection = Connection::open(store.data_dir().database()).unwrap();
    let tables: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut dump = Vec::new();
    for table in tables {
        let mut statement = connection
            .prepare(&format!("SELECT * FROM {table}"))
            .unwrap();
        let columns = statement.column_count();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values: Vec<String> = (0..columns)
                .map(|at| format!("{:?}", row.get_ref(at).unwrap()))
                .collect();
            dump.push(format!("{table}: {}", values.join(" | ")));
        }
    }
    dump
}

#[test]
fn a_rehearsal_leaves_no_trace_whether_it_works_or_not() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "one"), (2, Friday, "two")]);
    let stop = |w: &mut Writer<'_>| w.stop(plan);
    let told = Arc::new(AtomicUsize::new(0));
    let heard = Arc::clone(&told);
    store.on_change(move |_| {
        heard.fetch_add(1, Ordering::Relaxed);
    });
    let before = dump(store);
    store
        .rehearse(|w| {
            w.follow(plan, THIS_WEEK, 1)?;
            assert_eq!(w.sessions_of(plan)?.len(), 2);
            stop(w)?;
            w.follow(plan, NEXT_WEEK, 2)?;
            w.delete(plan)
        })
        .unwrap();
    // It fails after it has written.
    store
        .rehearse(|w| {
            w.follow(plan, THIS_WEEK, 1)?;
            w.follow(plan, THIS_WEEK, 1)
        })
        .unwrap_err();
    // The same by a proposal, whose second change cannot be done.
    let follow = Change::FollowPlan {
        id: plan,
        revision: None,
        follow: Follow {
            starts: Some(NEXT_WEEK),
            ..Follow::default()
        },
    };
    let twice = draft(vec![follow.clone(), follow]);
    store
        .write(|w| Ok(w.propose(Source::Coach, twice).is_err()))
        .unwrap();
    assert_eq!(dump(store), before);
    assert_eq!(told.load(Ordering::Relaxed), 0);
    assert!(store.poll().unwrap().is_empty());
}

/// Which day is today is the rider's, not that of the clock in London; and a plan that goes
/// over the change to summer time keeps its weekdays.
#[test]
fn today_is_the_riders_and_summer_time_moves_no_session() {
    for (zone, first) in [
        ("Pacific/Auckland", date(2027, 3, 26)),
        ("Europe/Brussels", date(2027, 3, 25)),
        ("Pacific/Honolulu", date(2027, 3, 25)),
    ] {
        let root = tempfile::tempdir().unwrap();
        // Thursday noon in London is Friday in New Zealand.
        let now: Timestamp = "2027-03-25T12:30:00Z".parse().unwrap();
        let zone = TimeZone::get(zone).unwrap();
        let store = Store::open_in(DataDir::at(root.path()), Arc::new(move || now), zone).unwrap();
        let sessions = [
            (1, Thursday, "thu"),
            (1, Friday, "fri"),
            (1, Sunday, "sun"),
            (2, Monday, "mon"),
            (3, Sunday, "end"),
        ];
        let plan = import(&store, "P", &sessions);
        let monday = date(2027, 3, 22);
        store.write(|w| w.follow(plan, monday, 1)).unwrap();
        let days: Vec<Date> = days(&store).into_iter().map(|(day, _)| day).collect();
        assert_eq!(days[0], first);
        let rest = &days[days.len() - 3..];
        assert_eq!(
            rest,
            [date(2027, 3, 28), date(2027, 3, 29), date(2027, 4, 11)]
        );
    }
}

/// Numbers in a fixed order that looks like none.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from((self.0 >> 33) % limit as u64).unwrap()
    }
}

const TITLES: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

fn some_file(dice: &mut Dice) -> PlanFile {
    let count = 1 + dice.below(6);
    let sessions: Vec<(u16, PlanDay, &str)> = TITLES[..count]
        .iter()
        .map(|title| {
            let week = 1 + u16::try_from(dice.below(3)).unwrap();
            (week, PlanDay::ALL[dice.below(7)], *title)
        })
        .collect();
    let mut file = plan_file("P", &sessions);
    file.weeks = 3 + u16::try_from(dice.below(2)).unwrap();
    file
}

/// One change of any kind, as the rider or the coach could make it. Whether it was done.
fn any_change(bench: &Bench, dice: &mut Dice, proposals: &mut Vec<Id<Proposal>>) -> bool {
    let store = &bench.store;
    let plans = store.read(|r| r.all::<Plan>()).unwrap();
    if plans.is_empty() || (plans.len() < 3 && dice.below(12) == 0) {
        let file = some_file(dice);
        store.write(|w| w.import_plan(Source::User, &file)).unwrap();
        return true;
    }
    let plan = plans[dice.below(plans.len())].id;
    let slots = store.read(|r| r.plan_sessions_of(plan)).unwrap();
    let slot = (!slots.is_empty()).then(|| slots[dice.below(slots.len())].clone());
    let open: Vec<_> = entries(store)
        .into_iter()
        .filter(|entry| entry.data.status != SessionStatus::Done)
        .collect();
    let open = (!open.is_empty()).then(|| open[dice.below(open.len())].clone());
    let monday = THIS_WEEK.saturating_add(i64::try_from(dice.below(3)).unwrap().weeks());
    let from_week = 1 + u16::try_from(dice.below(3)).unwrap();
    let moved = |slot: &Record<PlanSession>, dice: &mut Dice| PlanSession {
        week: 1 + u16::try_from(dice.below(3)).unwrap(),
        day: PlanDay::ALL[dice.below(7)],
        ..slot.data.clone()
    };
    let by_proposal = |change: Change, proposals: &mut Vec<Id<Proposal>>| {
        let made = store.write(|w| {
            let made = w.propose(Source::Coach, draft(vec![change]))?;
            w.accept(made.id, "")
        });
        if let Ok(made) = &made {
            proposals.push(made.id);
        }
        made.is_ok()
    };
    match dice.below(15) {
        0 | 1 => store.write(|w| w.follow(plan, monday, from_week)).is_ok(),
        2 => store.write(|w| w.stop(plan)).is_ok(),
        3 => store.write(|w| w.delete(plan)).is_ok() && dice.below(3) == 0,
        4 => {
            let follow = Follow {
                starts: Some(monday),
                ends_on_goal: false,
                from_week: Some(from_week),
            };
            let change = Change::FollowPlan {
                id: plan,
                revision: None,
                follow,
            };
            by_proposal(change, proposals)
        }
        5 => {
            let change = Change::StopPlan {
                id: plan,
                revision: None,
            };
            by_proposal(change, proposals)
        }
        6 => {
            let change = Change::RewritePlan {
                id: plan,
                revision: None,
                plan: some_file(dice),
                follow: None,
            };
            by_proposal(change, proposals)
        }
        7 => {
            let change = Change::RemovePlan {
                id: plan,
                revision: None,
            };
            by_proposal(change, proposals)
        }
        8 => slot.is_some_and(|slot| {
            let session = moved(&slot, dice);
            let change = Change::ChangePlanSession {
                id: slot.id,
                revision: None,
                session,
            };
            by_proposal(change, proposals)
        }),
        9 => slot.is_some_and(|slot| {
            let session = moved(&slot, dice);
            store
                .write(|w| w.change_plan_session(slot.id, session, None))
                .is_ok()
        }),
        10 => slot.is_some_and(|slot| store.write(|w| w.remove_plan_session(slot.id)).is_ok()),
        11 => open.is_some_and(|open| {
            let to = THIS_WEEK.saturating_add(i64::try_from(dice.below(28)).unwrap().days());
            store.write(|w| w.move_session(open.id, to)).is_ok()
        }),
        12 => open.is_some_and(|open| {
            let skip = |s: &mut PlannedSession| s.status = SessionStatus::Skipped;
            store.write(|w| w.edit(open.id, skip)).is_ok()
        }),
        13 => open.is_some_and(|open| {
            set_done(store, open.id);
            true
        }),
        _ => {
            if proposals.is_empty() {
                return false;
            }
            let id = proposals.remove(dice.below(proposals.len()));
            let before = dump(store);
            let undone = store.write(|w| w.undo(id));
            if undone.is_err() {
                assert_eq!(dump(store), before, "half of it was taken back");
            }
            undone.is_ok()
        }
    }
}

type Ridden = BTreeMap<Id<PlannedSession>, (Date, String, Option<u32>)>;

fn ridden(store: &Store) -> Ridden {
    let done = entries(store)
        .into_iter()
        .filter(|entry| entry.data.status == SessionStatus::Done);
    done.map(|entry| {
        let data = entry.data;
        (entry.id, (data.date, data.title, data.duration_s))
    })
    .collect()
}

/// What has to hold after every change.
fn holds(store: &Store, before: &Ridden, seed: u64) {
    let after = ridden(store);
    for (id, was) in before {
        assert_eq!(
            after.get(id),
            Some(was),
            "seed {seed}: a ridden one was touched"
        );
    }
    let plans = store.read(|r| r.all::<Plan>()).unwrap();
    let standings: BTreeMap<_, _> = plans.iter().map(|p| (p.id, p.data.standing)).collect();
    let mut open = BTreeSet::new();
    for entry in entries(store) {
        let Some(plan) = entry.data.plan else {
            assert_eq!(entry.data.status, SessionStatus::Done, "seed {seed}");
            continue;
        };
        let standing = standings[&plan];
        if entry.data.status == SessionStatus::Done {
            continue;
        }
        let Standing::Followed { starts, from_week } = standing else {
            panic!("seed {seed}: {entry:?} is left of a plan that is {standing:?}");
        };
        let slot = entry.data.slot.expect("an open entry names its session");
        assert!(
            open.insert(slot),
            "seed {seed}: two open entries of one session"
        );
        let session = store.read(|r| r.get(slot)).unwrap().data;
        assert_eq!(session.plan, plan, "seed {seed}");
        // It is where the plan says, or remembers that it was.
        let planned_for = entry.data.moved_from.unwrap_or(entry.data.date);
        let placed = date_of(starts, from_week, session.week, session.day);
        assert_eq!(placed, Some(planned_for), "seed {seed}: {}", session.title);
        assert_eq!(entry.data.title, session.title, "seed {seed}");
    }
}

#[test]
fn whatever_is_done_in_whatever_order_what_was_ridden_stays() {
    let mut done = 0;
    let mut undone_to = 0;
    for seed in 0..60 {
        let bench = Bench::new();
        let mut dice = Dice(seed * 7919 + 1);
        let mut proposals = Vec::new();
        for _ in 0..60 {
            bench.wait(Duration::from_secs(60));
            let before = ridden(&bench.store);
            let held = proposals.len();
            if any_change(&bench, &mut dice, &mut proposals) {
                done += 1;
                undone_to += usize::from(proposals.len() < held);
            }
            holds(&bench.store, &before, seed);
        }
    }
    // It has done something, and taken some of it back.
    assert!(done > 1000 && undone_to > 50, "{done}, {undone_to}");
}

/// The Saturday after today is not lost when a plan is followed so late that its first days
/// are over, and those days are not placed.
#[test]
fn a_plan_longer_than_the_time_to_its_goal_begins_this_week_with_a_later_one() {
    let bench = Bench::new();
    let store = &bench.store;
    let sessions = [
        (1, Saturday, "w1"),
        (2, Tuesday, "w2 tue"),
        (2, Saturday, "w2 sat"),
        (3, Sunday, "w3"),
    ];
    let mut file = plan_file("P", &sessions);
    file.goal = Some(coach_core::model::GoalEvent {
        name: "Race".to_owned(),
        date: Some(date(2027, 1, 3)),
        notes: String::new(),
    });
    let plan = store.write(|w| w.import_plan(Source::User, &file));
    let change = Change::FollowPlan {
        id: plan.unwrap().plan,
        revision: None,
        follow: Follow {
            ends_on_goal: true,
            ..Follow::default()
        },
    };
    let followed = store.write(|w| {
        let made = w.propose(Source::Coach, draft(vec![change]))?;
        w.accept(made.id, "")
    });
    followed.unwrap();
    let expected = vec![
        (date(2026, 12, 26), "w2 sat".to_owned()),
        (date(2027, 1, 3), "w3".to_owned()),
    ];
    assert_eq!(days(store), expected);
}

fn removal(plan: Id<Plan>) -> Draft {
    draft(vec![Change::RemovePlan {
        id: plan,
        revision: None,
    }])
}

/// What a removal was made for is the same after the app was started again, and whatever
/// is done about another plan on the same days.
#[test]
fn a_removal_holds_over_a_start_of_the_app_and_changes_of_another_plan() {
    let bench = Bench::new();
    let store = &bench.store;
    let days = [(1, Friday, "one"), (2, Friday, "two")];
    let (plan, other) = (import(store, "P", &days), import(store, "Q", &days));
    store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    let made = store.write(|w| w.propose(Source::Coach, removal(plan)));
    store.write(|w| w.follow(other, THIS_WEEK, 1)).unwrap();
    let moved = slot(store, other, "two").id;
    store.write(|w| w.remove_plan_session(moved)).unwrap();
    let again = bench.another();
    again.write(|w| w.accept(made.unwrap().id, "")).unwrap();
}

/// Removing or rewriting a plan deletes its workouts too: one that was changed or added since
/// is of the plan as much as a session is.
#[test]
fn a_removal_is_not_carried_out_over_a_workout_changed_since() {
    for is_new in [false, true] {
        let bench = Bench::new();
        let store = &bench.store;
        let mut file = plan_file("P", &[(1, Friday, "one")]);
        file.workouts = vec![coach_core::model::PlanWorkout {
            code: "W".to_owned(),
            workout: common::workout("Before"),
        }];
        let plan = store.write(|w| w.import_plan(Source::User, &file));
        let plan = plan.unwrap().plan;
        let made = store.write(|w| w.propose(Source::Coach, removal(plan)));
        let mine = common::workout("Mine");
        let changed = store.write(|w| {
            let known = w.workouts_of(plan)?.remove(0);
            if is_new {
                let code = Some("NEW".to_owned());
                let new = coach_core::model::LibraryWorkout {
                    code,
                    workout: mine,
                    ..known.data
                };
                w.insert(Source::User, new)
            } else {
                w.edit(known.id, |known| known.workout = mine)
            }
        });
        changed.unwrap();
        let accepted = store.write(|w| w.accept(made.unwrap().id, ""));
        assert!(
            matches!(accepted, Err(Error::Stale { .. })),
            "his workout is gone with the plan (new: {is_new})"
        );
    }
}

/// A rewriting deletes the plan's workouts, so one changed since makes it stale. A stop
/// leaves them, and a workout of the library that is not the plan's is nothing to either.
#[test]
fn only_what_deletes_a_plans_workouts_looks_at_them() {
    let bench = Bench::new();
    let store = &bench.store;
    let mut file = plan_file("P", &[(1, Friday, "one")]);
    file.workouts = vec![coach_core::model::PlanWorkout {
        code: "W".to_owned(),
        workout: common::workout("Before"),
    }];
    let plan = store.write(|w| w.import_plan(Source::User, &file));
    let plan = plan.unwrap().plan;
    store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    let propose = |change| store.write(|w| w.propose(Source::Coach, draft(vec![change])));
    let rewrite = propose(Change::RewritePlan {
        id: plan,
        revision: None,
        plan: file.clone(),
        follow: None,
    });
    let stop = propose(Change::StopPlan {
        id: plan,
        revision: None,
    });
    let gone = propose(Change::RemovePlan {
        id: plan,
        revision: None,
    });
    let other = store.write(|w| {
        let known = w.workouts_of(plan)?.remove(0);
        let loose = coach_core::model::LibraryWorkout {
            plan: None,
            code: None,
            ..known.data
        };
        w.insert(Source::User, loose)
    });
    other.unwrap();
    let accept = |id| store.write(|w| w.rehearse(|w| w.accept(id, "").map(|_| ())));
    let (rewrite, stop, gone) = (rewrite.unwrap().id, stop.unwrap().id, gone.unwrap().id);
    for id in [rewrite, stop, gone] {
        accept(id).unwrap();
    }
    let changed = store.write(|w| {
        let known = w.workouts_of(plan)?.remove(0);
        w.edit(known.id, |known| known.workout = common::workout("Mine"))
    });
    changed.unwrap();
    for id in [rewrite, gone] {
        assert!(matches!(accept(id), Err(Error::Stale { .. })));
    }
    accept(stop).unwrap();
}
