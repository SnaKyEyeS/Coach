//! Stored data that cannot be read: the rest is there, and the rider is told.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::wire::Area;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_devices::transport::sim::SimTransport;
use common::{TODAY, clock, open};
use rusqlite::Connection;

/// The scenario of the review: a round of work renames a field, and the owner opens
/// the app. Tried with one row of each kind in turn, on data with everything in it.
#[tokio::test(start_paused = true)]
async fn one_row_that_cannot_be_read_empties_no_screen() {
    let root = tempfile::tempdir().unwrap();
    let options = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Simulated { seed: 3 },
    );
    let app = App::attach(Options {
        clock: clock(TODAY),
        ..options
    })
    .unwrap();
    app.fill_with_demo().await.unwrap();
    app.close().await;
    drop(app);

    let tables = [
        "profile_entry",
        "bike",
        "device",
        "plan",
        "workout",
        "course",
        "ride",
        "planned_session",
        "proposal",
        "log_entry",
    ];
    for table in tables {
        let damaged = tempfile::tempdir().unwrap();
        common::copy(&root.path().join("data"), &damaged.path().join("data"));
        let database = Connection::open(damaged.path().join("data/coach.db")).unwrap();
        let count = |table: &str| -> usize {
            let sql = format!("SELECT count(*) FROM {table}");
            database
                .query_row(&sql, [], |row| row.get::<_, u32>(0))
                .unwrap() as usize
        };
        // What a type of the next round calls otherwise.
        let sql = format!(
            "UPDATE {table} SET data = json_set(data, '$.title', 'Renamed away', '$.name', null,
             '$.date', json('{{}}'), '$.value', null, '$.draft', null, '$.workout', null, '$.facts.date', null)
             WHERE seq = (SELECT min(seq) FROM {table})"
        );
        assert_eq!(database.execute(&sql, []).unwrap(), 1, "{table}");

        let app = open(&damaged, &SimTransport::new(3), clock(TODAY));
        // A ride is read where it is shown: by the card of the session it fulfilled,
        // as an opened plan has them.
        if table == "ride" {
            let plan = app.plan().latest().plans[0].id;
            app.open_plan(plan).await.unwrap();
            for week in 1..=2 {
                app.open_plan_week(week).await.unwrap();
            }
        }
        let notices = app.notices().latest().notices.clone();
        let is_told = notices.iter().any(|n| n.text.contains("cannot be read"));
        assert!(is_told, "{table}: {notices:#?}");
        // Every state was made: one that could not be is as at the very beginning.
        for area in [
            Area::Calendar,
            Area::Library,
            Area::Plan,
            Area::Rider,
            Area::Fitness,
        ] {
            let revision = app.snapshot(area).revision;
            assert!(revision > 1, "{table} takes {area:?} along");
        }
        // The error of a whole state reads like this.
        let is_lost = notices.iter().any(|n| n.text.contains("the stored"));
        assert!(!is_lost, "{table}: {notices:#?}");
        let calendar = app.calendar().latest();
        let cards: usize = calendar
            .weeks
            .iter()
            .flat_map(|w| &w.days)
            .map(|d| d.cards.len())
            .sum();
        assert!(cards > 5, "{table}: {cards} cards");
        assert!(count(table) > 0, "{table}: the row is gone");
        app.close().await;
    }
}

/// The settings page says when the data was last copied.
#[tokio::test(start_paused = true)]
async fn the_rider_can_see_when_his_data_was_copied() {
    let root = tempfile::tempdir().unwrap();
    let start = || open(&root, &SimTransport::new(3), clock(TODAY));
    let app = start();
    let system = app.system().latest();
    assert_eq!(system.backed_up_at_unix_ms, None);
    assert!(
        system.backup_text.contains("no copy"),
        "{}",
        system.backup_text
    );
    app.close().await;
    drop(app);
    let app = start();
    let system = app.system().latest();
    assert!(system.backed_up_at_unix_ms.is_some());
    assert_eq!(
        system.backup_text,
        "Your data was last copied on Tue 22 Dec 2026, 17:30."
    );
    app.close().await;
}

/// A plan or a session of one with figures that nothing of the app writes is told as a row
/// that cannot be read: nothing is worked out from it.
#[tokio::test(start_paused = true)]
async fn a_plan_with_damaged_figures_is_refused_as_it_is_read() {
    let root = tempfile::tempdir().unwrap();
    let options = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Simulated { seed: 3 },
    );
    let app = App::attach(Options {
        clock: clock(TODAY),
        ..options
    })
    .unwrap();
    let plan = common::follow_example(&app).await;
    app.close().await;
    drop(app);

    for damage in [
        "UPDATE plan SET data = json_set(data, '$.weeks', 0)",
        "UPDATE plan SET data = json_set(data, '$.weeks', 65535)",
        "UPDATE plan SET data = json_set(data, '$.standing.followed.from_week', 0)",
        "UPDATE plan SET data = json_set(data, '$.standing',
             json('{\"stopped\": {\"after_week\": 65535}}'))",
        "UPDATE plan_session SET data = json_set(data, '$.week', 0)",
    ] {
        let damaged = tempfile::tempdir().unwrap();
        common::copy(&root.path().join("data"), &damaged.path().join("data"));
        let database = Connection::open(damaged.path().join("data/coach.db")).unwrap();
        assert!(database.execute(damage, []).unwrap() > 0, "{damage}");

        let app = open(&damaged, &SimTransport::new(3), clock(TODAY));
        let opened = app.open_plan(plan).await;
        if damage.starts_with("UPDATE plan SET") {
            let error = opened.unwrap_err().to_string();
            assert!(error.contains("plan"), "{damage}: {error}");
            assert!(app.plan().latest().plans.is_empty(), "{damage}");
            app.preview_follow(plan, None, false, None)
                .await
                .unwrap_err();
        } else {
            opened.unwrap();
        }
        let notices = app.notices().latest().notices.clone();
        let is_told = notices.iter().any(|n| n.text.contains("cannot be read"));
        assert!(is_told, "{damage}: {notices:#?}");
        app.close().await;
    }
}
