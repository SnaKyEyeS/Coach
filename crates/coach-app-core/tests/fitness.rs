//! Fitness, fatigue and form as the screens and the coach are told them: the averages, a
//! week's load and the days to come, on rides and plans whose figures are worked out by
//! hand.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::App;
use coach_app_core::fitness::{FitnessFigure, FitnessState};
use coach_core::units::Instant as Moment;
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
use coach_record::recover::finalise;
use common::{Bench, TODAY, home};
use jiff::civil::{Date, date};

/// Records an hour at 200 W on a day, at an FTP of 200 W: a load of 100. Without power,
/// only the heart is heard.
async fn an_hour(app: &App, day: Date, has_power: bool) {
    let athlete = Athlete {
        ftp_w: 200,
        weight_kg: Some(60.0),
    };
    let start = day
        .at(9, 0, 0, 0)
        .to_zoned(jiff::tz::TimeZone::UTC)
        .unwrap();
    let mut header = Header::new("test", start.timestamp(), athlete);
    header.utc_offset_s = Some(3600);
    let (dir, mut writer) = app.store().ride_store().create(&header).unwrap();
    writer.append(&Entry::new(Moment(0), Body::Start)).unwrap();
    for second in 0..3600 {
        let body = if has_power {
            Body::Power { src: 1, w: 200 }
        } else {
            Body::HeartRate { src: 1, bpm: 130 }
        };
        writer
            .append(&Entry::new(Moment(second * 1000 + 500), body))
            .unwrap();
    }
    let end = Body::Finished {
        reason: FinishCause::Stopped,
    };
    writer
        .append(&Entry::new(Moment(3600 * 1000), end))
        .unwrap();
    // The recording is let go of: it is finalised only once nothing writes it.
    drop(writer);
    finalise(&dir).unwrap();
    app.reindex_rides().await.unwrap();
}

async fn fitness(bench: &Bench) -> FitnessState {
    // Asked after whatever was asked before, so that the states are made.
    bench.app.show_this_week().await.unwrap();
    (*bench.app.fitness().latest()).clone()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn shown(figures: &[FitnessFigure]) -> Vec<(&str, &str)> {
    figures
        .iter()
        .map(|figure| (figure.value_text.as_str(), figure.note_text.as_str()))
        .collect()
}

/// A plan of one week from Monday 21 December, with its goal on Sunday 27: an hour at FTP
/// (load 100) on Tuesday and on Thursday, and a ride on Friday that only says how long it
/// is.
async fn follow_a_week(bench: &Bench) {
    let hour = r#"{"name": "Hour", "steps": [
        {"duration_s": 3600, "target": {"type": "steady", "value": 100, "unit": "percent_ftp"}}]}"#;
    let plan = format!(
        r#"{{"format": "coach-plan", "version": 2, "name": "One week",
            "goal": {{"name": "Hill", "date": "2026-12-27"}}, "weeks": 1, "sessions": [
            {{"week": 1, "day": "tuesday", "workout": {hour}}},
            {{"week": 1, "day": "thursday", "workout": {hour}}},
            {{"week": 1, "day": "friday", "title": "Long ride", "duration_s": 3600}}]}}"#
    );
    let imported = bench
        .app
        .import("week.json", plan.into_bytes())
        .await
        .unwrap();
    let plan = match imported {
        coach_app_core::library::FileImport::Plan { plan, .. } => plan,
        other => panic!("{other:?}"),
    };
    let monday = date(2026, 12, 21);
    bench
        .app
        .store()
        .write(|writer| writer.follow_from(plan, monday, 1, monday))
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn without_anything_to_show_it_says_why() {
    let bench = Bench::new();
    let state = fitness(&bench).await;
    assert_eq!(
        state.card.empty_text.as_deref(),
        Some("Set your FTP to see your fitness.")
    );
    assert!(state.card.figures.is_empty() && state.card.curve.is_none());
    assert!(state.line.is_none() && state.chart.is_none());

    bench.set_rider(200).await;
    assert_eq!(
        fitness(&bench).await.card.empty_text.as_deref(),
        Some("Your fitness shows here after your first ride.")
    );

    an_hour(&bench.app, TODAY, false).await;
    let state = fitness(&bench).await;
    assert_eq!(
        state.card.empty_text.as_deref(),
        Some("Fitness needs a ride with power: there is none yet.")
    );
    assert!(state.line.is_none() && state.chart.is_none());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_averages_are_as_worked_out_by_hand() {
    let bench = Bench::new();
    bench.set_rider(200).await;
    an_hour(&bench.app, date(2026, 12, 20), true).await;
    an_hour(&bench.app, TODAY, true).await;
    let state = fitness(&bench).await;

    // exp(-1/42) = 0.976472 and exp(-1/7) = 0.866878. A load of 100 on the 20th: fitness
    // 2.3528, fatigue 13.3122; a day of rest keeps 2.2975 and 11.5401; 100 again on the
    // 22nd: 4.5963 and 23.3159, a form of -18.72.
    let chart = state.chart.as_ref().unwrap();
    let expected = [
        (0.0, 0.0),
        (2.3528, 13.3122),
        (2.2975, 11.5401),
        (4.5963, 23.3159),
    ];
    assert_eq!(chart.fitness.len(), expected.len());
    for (day, (fit, fatigue)) in expected.into_iter().enumerate() {
        assert!(close(chart.fitness[day], fit), "{:?}", chart.fitness);
        assert!(close(chart.fatigue[day], fatigue), "{:?}", chart.fatigue);
    }
    assert_eq!((chart.today, chart.slots), (3, 4));
    assert!(chart.forecast.is_none());

    assert_eq!(
        shown(&state.card.figures),
        [("5", "6 weeks"), ("23", "7 days"), ("-19", "Optimal")]
    );
    assert_eq!(
        state.card.figures[2].colour.as_deref(),
        Some("form_optimal")
    );
    let line = state.line.as_ref().unwrap();
    assert_eq!(
        (line.text.as_str(), line.zone_name.as_str()),
        ("Fitness 5 · Form -19,", "Optimal")
    );
    let note = chart.periods[1].note_text.as_deref();
    assert_eq!(
        note,
        Some("Your rides start on 20 Dec 2026 here: early figures are low.")
    );
    // A line of form that goes from 0 to -11 crosses the grey zone into the optimal one.
    assert_eq!(chart.form_runs[0].colour, "form_grey");
    assert_eq!(chart.form_runs[1].colour, "form_optimal");
    assert_eq!(*chart.form_runs[0].form.last().unwrap(), -10.0);
    let limits: Vec<f64> = chart.form_marks.iter().map(|mark| mark.value).collect();
    assert_eq!(limits, [20.0, 5.0, -10.0, -30.0]);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_week_is_one_load_to_the_calendar_and_the_home_page() {
    let bench = Bench::new();
    bench.set_rider(200).await;
    follow_a_week(&bench).await;
    an_hour(&bench.app, date(2026, 12, 21), true).await;
    bench.app.show_this_week().await.unwrap();

    // Ridden on Monday 100; still planned: today's and Thursday's 100 each. The ride of
    // Friday has no load, and nothing is added for it.
    let calendar = bench.app.calendar().latest();
    let week = calendar
        .weeks
        .iter()
        .find(|week| week.monday == date(2026, 12, 21))
        .unwrap();
    let totals = &week.totals;
    assert!(close(totals.done_load, 100.0) && close(totals.to_come_load, 200.0));
    assert_eq!(totals.load_text.as_deref(), Some("Load 100 of 300"));
    let bar = totals.load_bar.unwrap();
    assert!(
        close(bar.done, 1.0 / 3.0) && close(bar.to_come, 2.0 / 3.0),
        "{bar:?}"
    );
    // A week with nothing has no bar.
    let empty = &calendar.weeks[0].totals;
    assert!(empty.load_text.is_none() && empty.load_bar.is_none());

    let home = home(&bench.app).await;
    let strip = home.week.as_ref().unwrap().totals_text.as_deref().unwrap();
    assert!(strip.ends_with(" · load 100 of 300"), "{strip}");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_days_to_come_follow_the_plan_as_written() {
    let bench = Bench::new();
    bench.set_rider(200).await;
    an_hour(&bench.app, date(2026, 12, 20), true).await;
    assert!(fitness(&bench).await.chart.unwrap().forecast.is_none());

    follow_a_week(&bench).await;
    bench.app.show_month(TODAY).await.unwrap();
    let state = fitness(&bench).await;
    let chart = state.chart.unwrap();
    let ahead = chart.forecast.as_ref().unwrap();

    // Today's session is still to ride, so the days to come begin from yesterday: place 2
    // of the 19th, 20th, 21st. They run to the evening before the goal of the 27th, which
    // is place 8.
    assert_eq!((ahead.start, chart.today, chart.slots), (2, 3, 9));
    // Only three days lie behind today, and every period still shows all that is ahead,
    // the goal with it.
    for period in &chart.periods {
        assert_eq!((period.first, period.last), (0, 8));
        let goals: Vec<(usize, &str)> = period
            .goals
            .iter()
            .map(|goal| (goal.at, goal.text.as_str()))
            .collect();
        assert_eq!(goals, [(8, "Hill · 27 Dec")]);
    }
    // From 2.2975 and 11.5401: 100 today, rest, 100 on Thursday, then rest.
    let fitness_of = [2.2975, 4.5963, 4.4881, 6.7351, 6.5767, 6.4219];
    let fatigue_of = [11.5401, 23.3159, 20.2121, 30.8337, 26.7291, 23.1708];
    assert_eq!(ahead.fitness.len(), fitness_of.len());
    for (day, (fit, fatigue)) in fitness_of.into_iter().zip(fatigue_of).enumerate() {
        assert!(close(ahead.fitness[day], fit), "{:?}", ahead.fitness);
        assert!(close(ahead.fatigue[day], fatigue), "{:?}", ahead.fatigue);
    }
    // Today's figures are those of what was ridden.
    assert!(close(*chart.fitness.last().unwrap(), 2.2435));
    assert_eq!(ahead.ahead_legend_text, "If you ride the plan as written");
    assert_eq!(
        ahead.note_text,
        "At today's FTP; rides outside the plan are not guessed. 1 session has no estimated \
         load: not counted."
    );

    // The coach reads the same days.
    let told = bench.app.fitness_between(TODAY, TODAY).await.unwrap();
    let forecast = told.forecast.unwrap();
    assert_eq!(forecast.sessions_without_load, 1);
    assert_eq!(forecast.days.len(), ahead.fitness.len() - 1);
    assert_eq!(forecast.days[0].date, TODAY);
    assert!(close(
        forecast.days.last().unwrap().fitness,
        ahead.fitness[5]
    ));
    bench.app.close().await;
}
