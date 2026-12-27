//! A race from the page before it to the ride in the calendar, in simulated time: ridden by a
//! simulated rider with real devices' ways, read as an interface reads it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::command::{Answer, Command, Failure};
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{
    DistanceMark, LiveRace, LiveRide, RaceNoticeKind, RaceStageWord, RideAction, RideRace,
    StanceWord,
};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::{PEDALS, SimTransport, TRAINER};
use coach_session::SleepMeter;
use common::{Bench, clock, make_worlds, options};
use serde_json::{Value, json};

/// A rider before a race of one lap on the flat road, 5 km, against so many.
async fn ready(bots: u32) -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    prepare(&bench.app, bots).await;
    bench
}

/// Without a neutral roll-out: the race begins from the standstill.
async fn prepare(app: &App, bots: u32) {
    send(app, json!({"choose": {"ride": "race"}})).await;
    send(app, json!({"set_race_roll_out": {"metres": 0}})).await;
    send(app, json!({"set_race_laps": {"laps": 1}})).await;
    send(app, json!({"set_race_bots": {"count": bots}})).await;
}

async fn try_send(app: &App, command: Value) -> Result<Answer, Failure> {
    let command: Command = serde_json::from_value(command).unwrap();
    app.dispatch(command).await.map_err(|error| (&error).into())
}

async fn send(app: &App, command: Value) -> Answer {
    try_send(app, command).await.unwrap()
}

fn live(app: &App) -> LiveRide {
    app.live_ride().latest().ride.clone().expect("no ride")
}

fn my_race(app: &App) -> LiveRace {
    *live(app).race.expect("no race")
}

fn race(app: &App) -> RideRace {
    *app.ride_race().latest().race.clone().expect("no race")
}

/// The power that holds the wheel, if one is told.
fn hold(race: &LiveRace) -> Option<u32> {
    race.wheel.as_ref().and_then(|wheel| wheel.hold_power_w)
}

/// Rides on until the race is like this.
async fn until(app: &App, is_so: impl Fn(&LiveRace) -> bool) -> LiveRace {
    let limit = Duration::from_secs(3 * 3600);
    let mut states = app.live_ride();
    let wait = states.until(|state| {
        let race = state.ride.as_ref().and_then(|ride| ride.race.as_ref());
        race.is_some_and(|race| is_so(race))
    });
    let state = tokio::time::timeout(limit, wait).await.unwrap().unwrap();
    *state.ride.clone().unwrap().race.unwrap()
}

/// The offer with this action in the ride.
fn offer(app: &App, action: &str) -> Value {
    let setup = serde_json::to_value(app.ride_setup().latest()).unwrap();
    let offers = setup["ride"]["offers"].as_array().unwrap().clone();
    let mut offers = offers.into_iter();
    offers
        .find(|offer| offer["action"] == action)
        .expect("no such offer")
}

fn area(app: &App, area: &str) -> Value {
    serde_json::to_value(app.snapshot(serde_json::from_value(json!(area)).unwrap())).unwrap()
        ["state"][area]
        .clone()
}

#[tokio::test(start_paused = true)]
async fn a_race_is_ridden_from_its_page_to_the_calendar() {
    let bench = ready(5).await;
    let app = &bench.app;
    let start = area(app, "preparation")["start_offer"].clone();
    assert_eq!(start["label"], "Start the race");
    assert_eq!(start["refused_text"], Value::Null);
    bench.sim.set_cadence(0.0);
    send(app, start["command"].clone()).await;

    // On the grid: everybody stands in rows, and the clock waits for him.
    let grid = my_race(app);
    assert_eq!((grid.rider_count, &*grid.rider_count_text), (6, "of 6"));
    assert_eq!(
        (&*grid.lap_text, &*grid.left_text),
        ("Start to finish", "5.0 km to go")
    );
    assert_eq!(grid.change, None);
    // Nobody has a place yet: the field is counted, and only the wheel ahead may be named.
    assert_eq!(
        (&*grid.standing_number_text, &*grid.standing_word_text),
        ("6", "riders")
    );
    assert!(grid.name_tags.iter().all(|tag| !tag.is_attacking));
    assert_eq!(
        live(app).standstill.unwrap().text,
        "Start pedalling. The race starts with your first strokes."
    );
    let field = app.race_field().latest();
    assert_eq!(field.road_width_m, Some(6.0));
    assert_eq!(field.riders.len(), 6);
    assert!(field.riders.iter().all(|rider| rider.speed_mps == 0.0));
    assert!(field.riders.iter().any(|rider| rider.id == "me"));
    assert_eq!((hold(&grid), live(app).target_mark), (None, None));
    let end_question = area(app, "ride_setup")["ride"]["end_question"].clone();
    assert_eq!(
        end_question,
        json!({"title": "End the ride?", "explanation": "Saving keeps what you have ridden."})
    );
    // How far the others are, bicycle from bicycle.
    let me = field.riders.iter().find(|rider| rider.id == "me").unwrap();
    assert_eq!((me.gap_m, me.gap_text.as_deref()), (None, None));
    for rider in field.riders.iter().filter(|rider| rider.id != "me") {
        let gap = (rider.along_m - me.along_m).abs() - 1.7;
        // Told to a centimetre in the places.
        if gap > 0.02 {
            let words = rider.gap_text.as_deref().unwrap();
            let said: f64 = words.strip_suffix(" m").unwrap().parse().unwrap();
            assert!((said - gap).abs() < 0.07, "{words}, {gap}");
        } else if gap < -0.02 {
            assert_eq!(rider.gap_text, None);
        }
    }
    let before = race(app);
    assert_eq!((before.laps, before.length_m), (1, 5000.0));
    let me = &before.riders[0];
    assert_eq!(
        (&*me.id, &*me.name, me.colour, me.is_me),
        ("me", "You", 0, true)
    );
    assert_eq!(
        (&*before.riders[1].name, before.riders[1].colour),
        ("Anna", 1)
    );
    assert!(before.events.is_empty() && before.result.is_empty());
    assert_eq!(before.riding_count_text.as_deref(), Some("6 still riding"));

    // Under way. The place on the road is ahead of the distance by where he stood.
    bench.sim.set_cadence(88.0);
    bench.ride_for(Duration::from_secs(120)).await;
    let (ride, now) = (live(app), my_race(app));
    assert_eq!(
        (&now.standing_number_text, &now.standing_word_text),
        (&now.rank_text, &now.rider_count_text)
    );
    let start_m = grid.place_m;
    let ahead = now.place_m - ride.distance_m.unwrap();
    assert!((ahead - start_m).abs() < 1e-6, "{ahead} {start_m}");
    let road = ride.road.as_ref().unwrap();
    assert!((road.lap_distance_m - now.place_m).abs() < 1.0);
    assert!((now.left_m + now.place_m - 5000.0).abs() < 1e-6);
    let sizes: u32 = now.groups.iter().map(|group| group.size).sum();
    assert_eq!(sizes, 6);
    assert_eq!(now.groups.iter().filter(|group| group.has_me).count(), 1);
    for group in &now.groups {
        assert_eq!(group.rider_id.is_some(), group.size == 1, "{group:?}");
        assert_eq!(group.gap_text.is_none(), group.has_me, "{group:?}");
    }
    assert!(
        app.race_field()
            .latest()
            .riders
            .iter()
            .all(|rider| rider.speed_mps > 3.0)
    );

    // A pause by hand: everybody waits, and no speed is told.
    send(app, json!({"act": {"action": "pause"}})).await;
    let (waiting, at) = (app.race_field().latest(), my_race(app));
    assert!(
        waiting
            .riders
            .iter()
            .all(|rider| rider.speed_mps == 0.0 && rider.power_w == 0)
    );
    assert_eq!(
        live(app).standstill.unwrap().text,
        "Race paused. Everybody waits where they are until you carry on."
    );
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(app.race_field().latest(), waiting);
    assert_eq!(my_race(app), at);
    // Ending it now is asked about, once.
    let save = offer(app, "save");
    assert_eq!(save["label"], "End the race");
    assert_eq!(save["confirm_text"], Value::Null);
    assert_eq!(
        area(app, "ride_setup")["ride"]["end_question"],
        json!({
            "title": "End the race here?",
            "explanation": "You are not at the finish: the ride is saved, and the race as not \
                            finished.",
        })
    );
    send(app, json!({"act": {"action": "resume"}})).await;

    // Over the line the ride goes on.
    let home = until(app, |race| race.result.is_some()).await;
    let result = home.result.clone().unwrap();
    assert!(result.is_me && result.time.is_some());
    assert_eq!(result.rank, home.rank);
    assert_eq!(
        home.finish_text.as_deref(),
        Some("Finished. Ride on as long as you like.")
    );
    assert_eq!(offer(app, "save")["label"], "Save ride");
    assert_eq!(offer(app, "save")["confirm_text"], Value::Null);
    let end_question = area(app, "ride_setup")["ride"]["end_question"].clone();
    assert_eq!(
        end_question,
        json!({"title": "End the ride?", "explanation": "Saving keeps what you have ridden."})
    );
    let elapsed = live(app).elapsed.time();
    until(app, |race| race.place_m > 6000.0).await;
    assert!(live(app).elapsed.time() > elapsed);
    assert_eq!(my_race(app).rank, home.rank);
    assert_eq!((my_race(app).left_m, my_race(app).lap), (0.0, 1));
    let whole = race(app);
    assert!(whole.result.iter().any(|line| line.is_me));
    let first = &whole.result[0];
    assert_eq!((first.rank, first.gap_text.as_deref()), (1, None));
    assert!(whole.result[1].gap_text.as_ref().unwrap().starts_with('+'));
    // What happened has its time and its words.
    assert!(whole.events.is_sorted_by(|a, b| a.at.s <= b.at.s));
    let mut mine = whole.events.iter().filter(|news| news.rider_id == "me");
    let finish = mine.next_back().unwrap();
    assert_eq!(finish.text, format!("You finish {}", home.rank_text));

    let distance = live(app).distance_m.unwrap();
    send(app, json!({"act": {"action": "save"}})).await;
    let end = bench.end().await;
    let id = end.ride.unwrap();
    assert_eq!(area(app, "ride_race")["race"], Value::Null);
    assert_eq!(area(app, "race_field")["riders"], json!([]));

    // Looked at afterwards.
    let review = area(app, "ride_review")["ride"].clone();
    assert_eq!(review["page"], "race");
    assert_eq!(review["title"], "Race");
    let raced = &review["race"];
    let words = format!("Race, {} of 6", home.rank_text);
    assert_eq!(raced["about_text"], words);
    assert_eq!(raced["is_finished"], true);
    assert_eq!(
        raced["setup_text"],
        "5 riders at 90 to 105 % of your FTP · 5.0 km"
    );
    assert_eq!(raced["race"]["stage"], "over");
    assert_eq!(raced["race"]["result"].as_array().unwrap().len(), 6);
    let events = serde_json::to_value(&whole.events).unwrap();
    let told = raced["race"]["events"].as_array().unwrap();
    assert_eq!(&told[..whole.events.len()], events.as_array().unwrap());
    // The ride is as long as he rode, not as far as he came.
    let figure = review["figures"]["distance_m"].as_f64().unwrap();
    assert!((figure - distance).abs() < 15.0, "{figure} {distance}");
    // Its card says what came of it; a name of its own does not take that away.
    let card = |app: &App| {
        let calendar = area(app, "calendar").to_string();
        calendar.matches(&words).count()
    };
    assert!(card(app) > 0);
    let name = json!({"annotate_ride": {"id": id, "annotation": {"title": "Before lunch"}}});
    send(app, name).await;
    assert!(card(app) > 0);
    // Nothing of the rank goes into a post.
    send(app, json!({"prepare_strava_post": {"ride_id": id}})).await;
    let post = area(app, "strava_post")["post"].clone();
    for text in ["title", "description"] {
        let words = post[text].as_str().unwrap();
        assert!(
            !words.contains(&home.rank_text) && !words.contains("Coach"),
            "{words}"
        );
    }
    app.close().await;
}

/// He ends it on the way: the ride is kept, and the race is one that was not finished.
#[tokio::test(start_paused = true)]
async fn a_race_ended_on_the_way_is_not_finished() {
    let bench = ready(3).await;
    let app = &bench.app;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(100)).await;
    app.act(RideAction::Save);
    bench.end().await;
    let raced = area(app, "ride_review")["ride"]["race"].clone();
    assert_eq!(raced["about_text"], "Race, not finished");
    assert_eq!(raced["is_finished"], false);
    let result = raced["race"]["result"].as_array().unwrap().clone();
    assert_eq!(result.len(), 4);
    for line in result {
        assert_eq!(
            (&line["time"], &line["gap_text"]),
            (&Value::Null, &Value::Null)
        );
        assert_eq!(line["unfinished_text"], "Not finished");
    }
    // The same race is there the next time.
    prepare(app, 3).await;
    app.close().await;
}

/// The pedals fall silent and the trainer tells no power either: everybody waits, and he is
/// not told that he has stopped pedalling.
#[tokio::test(start_paused = true)]
async fn a_race_waits_with_a_reason() {
    let bench = ready(3).await;
    let app = &bench.app;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(60)).await;
    let mut states = app.live_ride();
    for name in [TRAINER, PEDALS] {
        bench.sim.mute(name, true);
    }
    let waits = states.until(|state| state.ride.as_ref().is_some_and(|ride| ride.is_paused));
    let state = tokio::time::timeout(Duration::from_secs(60), waits).await;
    let ride = state.unwrap().unwrap().ride.clone().unwrap();
    let ride = serde_json::to_value(ride).unwrap();
    assert_eq!(ride["pause"], "power_lost");
    assert_eq!(ride["progress"], "paused_power_lost");
    let why = ride["standstill"]["text"].as_str().unwrap();
    assert!(
        why.starts_with("Race paused. Nothing tells your power"),
        "{why}"
    );
    let at = my_race(app).place_m;
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert_eq!(my_race(app).place_m, at);
    for name in [TRAINER, PEDALS] {
        bench.sim.mute(name, false);
    }
    until(app, |race| race.place_m > at + 100.0).await;
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

/// A race is ridden on hills as on the flat road: nothing about the road refuses its start.
#[tokio::test(start_paused = true)]
async fn hills_are_raced_on() {
    let bench = ready(3).await;
    let app = &bench.app;
    let hill = json!({"choose_route": {"world_id": "round_hill", "route_id": "main"}});
    send(app, hill).await;
    let start = area(app, "preparation")["start_offer"].clone();
    assert_eq!(start["refused_text"], Value::Null);
    assert_eq!(area(app, "race_setup")["race"]["problem_text"], Value::Null);
    send(app, json!("start_ride")).await;
    let race = area(app, "live_ride")["ride"]["race"].clone();
    assert_ne!(race, Value::Null, "the ride on the hill is a race");
    app.close().await;
}

/// A computer that sleeps when a test says so.
#[derive(Default)]
struct Sleep(AtomicU64);

impl SleepMeter for Sleep {
    fn slept(&self) -> Duration {
        Duration::from_secs(self.0.load(Ordering::Relaxed))
    }
}

/// What has stopped the clock and what is said of it.
fn standstill(app: &App) -> (Value, String) {
    let ride = serde_json::to_value(live(app)).unwrap();
    let text = ride["standstill"]["text"].as_str().unwrap_or_default();
    (ride["pause"].clone(), text.to_owned())
}

/// A pause is told by what has caused it, and not by what is lost while it lasts.
#[tokio::test(start_paused = true)]
async fn a_sleep_is_told_until_he_rides_again() {
    let sleep = Arc::new(Sleep::default());
    let meter = Arc::clone(&sleep);
    let bench = Bench::with(|_, options| options.sleep = meter);
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    prepare(app, 3).await;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(30)).await;
    let told = || standstill(app);
    let wait = |seconds| tokio::time::sleep(Duration::from_secs(seconds));

    // It wakes up, and nothing else does.
    let asleep = |text: &str| {
        (
            json!("slept"),
            format!("Race paused. The computer slept{text}"),
        )
    };
    bench.sim.set_cadence(0.0);
    for name in [TRAINER, PEDALS] {
        bench.sim.mute(name, true);
    }
    sleep.0.fetch_add(600, Ordering::Relaxed);
    let no_power = ", and nothing tells your power yet. Everybody waits where they are. Turn the \
                    cranks to wake the power meter: the race goes on when it is back and you \
                    pedal.";
    for _ in 0..4 {
        wait(4).await;
        assert_eq!(told(), asleep(no_power));
    }
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    wait(1).await;
    let neither = ". The trainer is not back yet, and nothing tells your power. Everybody waits \
                   where they are. Turn the cranks to wake the power meter: the race goes on when \
                   both are back and you pedal.";
    assert_eq!(told(), asleep(neither));
    // He pedals, and the pedals wake up. The trainer takes its time.
    bench.sim.mute(PEDALS, false);
    bench.sim.set_cadence(88.0);
    let no_trainer = ", and the trainer is not back yet. Everybody waits where they are until it \
                      is back and you pedal.";
    for _ in 0..4 {
        wait(5).await;
        assert_eq!(told(), asleep(no_trainer));
    }
    // It comes while his legs rest: now they are all that is missing.
    bench.sim.set_cadence(0.0);
    wait(5).await;
    bench.sim.mute(TRAINER, false);
    bench.sim.fail_connects(TRAINER, 0);
    wait(120).await;
    assert_eq!(
        told(),
        asleep(". Everybody waits where they are. Pedal to carry on.")
    );
    bench.sim.set_cadence(88.0);
    wait(5).await;
    assert_eq!(told(), (Value::Null, String::new()));

    // Asked for, it stays so, whatever the computer does.
    send(app, json!({"act": {"action": "pause"}})).await;
    let words = "Race paused. Everybody waits where they are until you carry on.";
    sleep.0.fetch_add(600, Ordering::Relaxed);
    wait(3).await;
    assert_eq!(told(), (json!("asked"), words.to_owned()));
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

/// The same by himself, where only the trainer is waited for.
#[tokio::test(start_paused = true)]
async fn a_sleep_without_the_trainer_says_so_in_every_ride() {
    let workout = {
        let mut workout = Workout::new("Steady");
        let step = Step::new(Duration::from_secs(1200), Target::percent(70.0));
        workout.steps.push(step.into());
        RideChoice::Given(Box::new(workout))
    };
    for choice in [RideChoice::Slope(0.0), workout] {
        let sleep = Arc::new(Sleep::default());
        let meter = Arc::clone(&sleep);
        let bench = Bench::with(|_, options| options.sleep = meter);
        bench.set_rider(190).await;
        bench.connect().await;
        let app = &bench.app;
        app.choose(choice).await.unwrap();
        send(app, json!("start_ride")).await;
        bench.ride_for(Duration::from_secs(30)).await;
        let wait = |seconds| tokio::time::sleep(Duration::from_secs(seconds));
        bench.sim.fail_connects(TRAINER, 1000);
        bench.sim.drop_link(TRAINER);
        sleep.0.fetch_add(600, Ordering::Relaxed);
        // He pedals all the while.
        let words = "Paused. The computer slept, and the trainer is not back yet. The clock waits \
                     for it.";
        for _ in 0..5 {
            wait(5).await;
            assert_eq!(standstill(app), (json!("slept"), words.to_owned()));
        }
        bench.sim.set_cadence(0.0);
        wait(5).await;
        bench.sim.fail_connects(TRAINER, 0);
        wait(120).await;
        let words = "Paused. The computer slept. Pedal to carry on.";
        assert_eq!(standstill(app), (json!("slept"), words.to_owned()));
        bench.sim.set_cadence(88.0);
        wait(8).await;
        assert_eq!(standstill(app), (Value::Null, String::new()));
        app.act(RideAction::Discard);
        bench.end().await;
        app.close().await;
    }
}

/// A wheel is told while there is one to hold: in front of him, and not beside him or on the
/// way past. In whole races, as weak and as strong as the others.
#[tokio::test(start_paused = true)]
async fn a_wheel_is_told_while_it_can_be_held() {
    let (mut held, mut passed, mut marked) = (0, 0, 0);
    for ftp in [140, 200] {
        let bench = Bench::new();
        bench.set_rider(ftp).await;
        bench.connect().await;
        let app = &bench.app;
        prepare(app, 20).await;
        send(app, json!("start_ride")).await;
        let mut states = app.live_ride();
        loop {
            states.changed().await.unwrap();
            let ride = live(app);
            let race = *ride.race.unwrap();
            if race.stage != RaceStageWord::Racing {
                break;
            }
            // The mark on the zone bar is there with the power to hold, on the needle's scale.
            let hold = hold(&race);
            assert_eq!(ride.target_mark.is_some(), hold.is_some(), "{race:?}");
            if let Some((mark, watts)) = ride.target_mark.zip(hold) {
                let zones = app.ride_setup().latest().ride.clone().unwrap().zone_bar;
                let top = f64::from(zones[zones.len() - 2].upper_w.unwrap())
                    / f64::from(zones[zones.len() - 2].end);
                let at = (f64::from(watts) / top).min(1.0);
                assert!((f64::from(mark) - at).abs() < 0.01, "{mark} {watts} {at}");
                assert_eq!(race.stance, StanceWord::Holding);
                marked += 1;
            }
            let Some(wheel) = race.wheel else {
                passed += u32::from(race.stance == StanceWord::Passing);
                continue;
            };
            assert_ne!(race.stance, StanceWord::Passing, "{wheel:?}");
            held += u32::from(race.stance == StanceWord::Holding);
            let field = app.race_field().latest();
            let at = |id: &str| field.riders.iter().find(|r| r.id == id).unwrap().along_m;
            // Farther ahead than a bicycle is long, by the gap that is told.
            let ahead = at(&wheel.rider_id) - at("me") - wheel.gap_m;
            assert!(
                wheel.gap_m > 0.0 && (1.5..2.0).contains(&ahead),
                "{wheel:?}, {ahead}"
            );
        }
        app.act(RideAction::Discard);
        bench.end().await;
        app.close().await;
    }
    assert!(held > 100 && passed > 10, "{held} {passed}");
    assert!(marked > 100, "{marked}");
}

/// He wins and gets off his bicycle: the others come in all the same, and nobody speaks of
/// them after that. Then his ride stops with him.
#[tokio::test(start_paused = true)]
async fn he_wins_and_the_others_come_in() {
    let bench = Bench::new();
    // They are as weak as he says that he is.
    bench.set_rider(80).await;
    bench.connect().await;
    let app = &bench.app;
    prepare(app, 3).await;
    send(app, json!("start_ride")).await;
    let told = || standstill(app);
    let wait = |seconds| tokio::time::sleep(Duration::from_secs(seconds));
    let home = until(app, |race| race.result.is_some()).await;
    assert_eq!(home.stage, RaceStageWord::Finished);
    let mine = home.result.unwrap();
    let words = (&*home.rank_text, &*mine.rank_text, mine.gap_text);
    assert_eq!(words, ("1st", "1st", None));
    assert_eq!(home.name_tags, []);
    assert_eq!(home.news.unwrap().text, "You finish 1st");
    let whole = race(app);
    assert_eq!(whole.result.len(), 1);
    assert_eq!(whole.riding_count_text.as_deref(), Some("3 still riding"));
    // Those who are still on the road are behind him.
    for group in home.groups {
        assert!(group.gap_text.unwrap().ends_with(" behind"));
    }

    bench.sim.set_cadence(0.0);
    let mut seconds = 0;
    while my_race(app).stage == RaceStageWord::Finished {
        assert_eq!(told(), (Value::Null, String::new()));
        wait(1).await;
        seconds += 1;
    }
    assert!((10..1800).contains(&seconds), "{seconds} s");
    wait(120).await;
    let words = "Paused. You stopped pedalling. Pedal to carry on.";
    assert_eq!(told(), (json!("not_pedalling"), words.to_owned()));
    assert_eq!(race(app).result.len(), 4);
    bench.sim.set_cadence(88.0);
    wait(5).await;
    send(app, json!({"act": {"action": "pause"}})).await;
    let words = "Paused. The clock waits until you carry on.";
    assert_eq!(told(), (json!("asked"), words.to_owned()));
    app.act(RideAction::Save);
    bench.end().await;
    let raced = area(app, "ride_review")["ride"]["race"].clone();
    assert_eq!(raced["about_text"], "Race, 1st of 4");
    assert_eq!(raced["placing_text"], "1st of 4");
    app.close().await;
}

/// A world with a loop of 942 m that goes up and down by so many metres.
fn make_oval(worlds: &Path, height: f64) {
    let world = worlds.join("oval");
    std::fs::create_dir_all(&world).unwrap();
    let points: Vec<[f64; 3]> = (0..48)
        .map(|point| {
            let turn = f64::from(point) * std::f64::consts::TAU / 48.0;
            let up = height / 2.0 * (1.0 - turn.cos());
            [150.0 * turn.cos(), 150.0 * turn.sin(), up]
        })
        .collect();
    let route = json!({"loop": true, "points": points});
    std::fs::write(world.join("route.json"), route.to_string()).unwrap();
    let descriptor = json!({"id": "oval", "name": "The Oval", "description": "Level",
        "route": "route.json", "length_m": 942, "climb_m": 0});
    std::fs::write(world.join("world.json"), descriptor.to_string()).unwrap();
}

/// The road of a world has been changed since: the others would not come out where they were.
#[tokio::test(start_paused = true)]
async fn a_race_on_a_road_that_has_changed_says_so() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_oval(&worlds, 0.0);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    prepare(app, 3).await;
    let oval = json!({"choose_route": {"world_id": "oval", "route_id": "main"}});
    send(app, oval).await;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(30)).await;
    // By a hand's breadth, and by more than is raced on.
    let changed = [(0.4, bench.crashed()), (60.0, bench.crashed())];
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
    for (height, root) in changed {
        make_oval(&root.path().join("worlds"), height);
        let sim = SimTransport::new(3);
        let mut options = options(&root, &sim, clock(common::TODAY));
        options.worlds = Some(root.path().join("worlds"));
        let app = App::attach(options).unwrap();
        let mut launch = app.launched();
        let state = launch
            .until(|state| {
                let ride = state.unfinished.first();
                let on = ride.and_then(|ride| ride.carrying_on.as_ref());
                on.is_some_and(|on| on.missing.is_empty())
            })
            .await
            .unwrap();
        let go_on = serde_json::to_value(&state.unfinished[0].offers[0]).unwrap();
        let refused = try_send(&app, go_on["command"].clone()).await.unwrap_err();
        let why = "This race cannot be carried on: its road has changed since. What you rode \
                   is there and can be saved.";
        assert_eq!(refused.message, why);
        let offers = serde_json::to_value(&app.launched().latest().unfinished[0].offers).unwrap();
        assert_eq!(offers[0]["refused_text"], why);
        let saved = send(&app, offers[1]["command"].clone()).await;
        assert!(matches!(saved, Answer::SavedRide(_)), "{saved:?}");
        assert!(app.launched().latest().unfinished.is_empty());
        app.close().await;
    }
}

/// The journal of an interrupted race that does not lead to where it stopped, or that has the
/// result already.
#[tokio::test(start_paused = true)]
async fn what_cannot_be_carried_on_says_so_and_can_be_saved() {
    let bench = ready(4).await;
    let app = &bench.app;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(150)).await;
    let (damaged, over) = (bench.crashed(), bench.crashed());
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
    let change = |root: &tempfile::TempDir, change: &dyn Fn(Vec<String>) -> Vec<String>| {
        let mut rides = std::fs::read_dir(root.path().join("data/rides")).unwrap();
        let path = rides.next().unwrap().unwrap().path().join("journal.jsonl");
        let lines = std::fs::read_to_string(&path).unwrap();
        let lines = change(lines.lines().map(str::to_owned).collect());
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    };

    // One of the powers it was ridden at is missing.
    change(&damaged, &|lines| {
        let is_power = |line: &&String| line.contains("race_power");
        let gone = lines.iter().filter(is_power).nth(20).unwrap().clone();
        lines.into_iter().filter(|line| *line != gone).collect()
    });
    let sim = SimTransport::new(3);
    let other = App::attach(options(&damaged, &sim, clock(common::TODAY))).unwrap();
    let mut launch = other.launched();
    let is_ready = |state: &coach_app_core::launch::LaunchState| {
        let on = state
            .unfinished
            .first()
            .and_then(|ride| ride.carrying_on.as_ref());
        on.is_some_and(|on| on.missing.is_empty())
    };
    let state = launch.until(is_ready).await.unwrap();
    let go_on = serde_json::to_value(&state.unfinished[0].offers[0]).unwrap();
    let refused = try_send(&other, go_on["command"].clone())
        .await
        .unwrap_err();
    let why = "This race cannot be carried on: played again from its recording, it does not \
               come out as it was. What you rode is there and can be saved.";
    assert_eq!(refused.message, why);
    let offers = serde_json::to_value(&other.launched().latest().unfinished[0].offers).unwrap();
    assert_eq!(
        (&offers[0]["label"], &offers[0]["refused_text"]),
        (&json!("Carry on"), &json!(why))
    );
    let Answer::SavedRide(id) = send(&other, offers[1]["command"].clone()).await else {
        panic!("not saved");
    };
    send(&other, json!({"open_ride": {"id": id}})).await;
    // Only what is known of it: himself, and who was home.
    let raced = area(&other, "ride_review")["ride"]["race"].clone();
    assert_eq!(raced["about_text"], "Race, not finished");
    let result = raced["race"]["result"].as_array().unwrap().clone();
    assert_eq!((result.len(), &result[0]["is_me"]), (1, &json!(true)));
    other.close().await;

    // He had ended it, and only the end itself is missing: it is saved, and nobody races on.
    change(&over, &|mut lines| {
        let at = serde_json::from_str::<Value>(lines.last().unwrap()).unwrap()["t"].clone();
        let person = json!({"rider": 0, "rank": 3, "place_m": 1234.0});
        lines.push(json!({"t": at, "k": "race_result", "riders": [person]}).to_string());
        lines
    });
    let sim = SimTransport::new(3);
    let other = App::attach(options(&over, &sim, clock(common::TODAY))).unwrap();
    let mut calendar = other.calendar();
    let is_there = |state: &coach_app_core::calendar::CalendarState| {
        let text = serde_json::to_string(state).unwrap();
        text.contains("Race, not finished")
    };
    let limit = Duration::from_secs(600);
    let saved = tokio::time::timeout(limit, calendar.until(is_there)).await;
    assert!(saved.is_ok(), "{:?}", other.launched().latest().unfinished);
    assert!(other.launched().latest().unfinished.is_empty());
    other.close().await;
}

/// The app dies in the middle of a race: the next one offers it, and it goes on from the same
/// place with the same riders.
#[tokio::test(start_paused = true)]
async fn an_interrupted_race_is_carried_on() {
    let bench = ready(4).await;
    let app = &bench.app;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(150)).await;
    let (root, before) = (bench.crashed(), my_race(app));
    let names: Vec<_> = race(app)
        .riders
        .into_iter()
        .map(|rider| rider.name)
        .collect();
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;

    let sim = SimTransport::new(3);
    let other = App::attach(options(&root, &sim, clock(common::TODAY))).unwrap();
    let mut launch = other.launched();
    let state = launch
        .until(|state| {
            let ride = state.unfinished.first();
            let on = ride.and_then(|ride| ride.carrying_on.as_ref());
            on.is_some_and(|on| on.missing.is_empty())
        })
        .await
        .unwrap();
    let found = &state.unfinished[0];
    assert_eq!(found.title, "Race");
    let go_on = serde_json::to_value(&found.offers[0]).unwrap();
    assert_eq!(go_on["refused_text"], Value::Null);
    sim.set_cadence(0.0);
    send(&other, go_on["command"].clone()).await;
    let after = my_race(&other);
    // The last of the journal may not have been on the disk.
    assert!(
        (after.place_m - before.place_m).abs() < 60.0,
        "{after:?} {before:?}"
    );
    let again: Vec<_> = race(&other)
        .riders
        .into_iter()
        .map(|rider| rider.name)
        .collect();
    assert_eq!(again, names);
    // Under way, and not waiting on the grid: an interface counts the riders there instead of
    // telling his place.
    let progress = serde_json::to_value(live(&other).progress).unwrap();
    assert_eq!(progress, "paused_not_pedalling");
    let standstill = live(&other).standstill.unwrap();
    assert_eq!(standstill.title, "Race paused");
    sim.set_cadence(88.0);
    send(&other, json!({"act": {"action": "resume"}})).await;
    until(&other, |race| race.result.is_some()).await;
    other.act(RideAction::Save);
    let mut ride = other.ride();
    ride.until(|stage| !stage.is_active()).await.unwrap();
    let raced = area(&other, "ride_review")["ride"]["race"].clone();
    assert_eq!(raced["is_finished"], true);
    other.close().await;
}

/// How far from the middle of the road the bots of a race on the oval come in its first two
/// minutes, if its `world.json` has this width; and what is reported about the worlds.
async fn farthest_aside(road_width_m: Value) -> (f64, Vec<String>) {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_oval(&worlds, 0.0);
        let file = worlds.join("oval/world.json");
        let mut descriptor: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        if !road_width_m.is_null() {
            descriptor["road_width_m"] = road_width_m;
        }
        std::fs::write(file, descriptor.to_string()).unwrap();
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    prepare(app, 11).await;
    let oval = json!({"choose_route": {"world_id": "oval", "route_id": "main"}});
    send(app, oval).await;
    send(app, json!("start_ride")).await;
    let mut farthest = 0.0_f64;
    for seconds in 1..=120 {
        bench.ride_for(Duration::from_secs(seconds)).await;
        let riders = app.race_field().latest().riders.clone();
        let aside = riders.iter().map(|rider| rider.aside_m.abs());
        farthest = aside.fold(farthest, f64::max);
    }
    let problems = app.worlds().latest().problems.clone();
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
    (farthest, problems)
}

/// A race is ridden on the road as the world draws it, from its file to the places on the wire.
#[tokio::test(start_paused = true)]
async fn a_race_is_ridden_on_the_width_of_its_road() {
    // A lane of 3 m: a quarter of a metre is left at its edge.
    let (lane, problems) = farthest_aside(json!(3.0)).await;
    assert!((1.0..=1.25).contains(&lane), "{lane}");
    assert_eq!(problems, [""; 0]);
    // Without a width it is an ordinary road.
    let (road, problems) = farthest_aside(Value::Null).await;
    assert!((1.3..=2.5).contains(&road), "{road}");
    assert_eq!(problems, [""; 0]);
    // So it is if the width is none.
    for (said, words) in [(json!(0), "0 m wide"), (json!(3000.0), "3000 m wide")] {
        let (same, problems) = farthest_aside(said).await;
        assert_eq!(same, road);
        assert!(
            problems.len() == 1 && problems[0].contains(words),
            "{problems:?}"
        );
    }
}

/// The same race with its neutral roll-out: from the grid behind the car to the flag, and what is
/// left of it in the calendar.
#[tokio::test(start_paused = true)]
async fn a_race_rolls_out_behind_a_lead_car() {
    let bench = ready(5).await;
    let app = &bench.app;
    send(app, json!({"set_race_roll_out": {"metres": 1000}})).await;
    bench.sim.set_cadence(0.0);
    send(app, json!("start_ride")).await;
    let grid = my_race(app);
    let car = grid.roll_out.clone().unwrap();
    assert_eq!(
        (
            &*car.left_number_text,
            &*car.left_word_text,
            car.left_m,
            car.waits
        ),
        ("1.0", "km to the start", 1000.0, false)
    );
    assert_eq!(
        live(app).standstill.unwrap().text,
        "Start pedalling. The field rolls out behind the lead car with your first strokes, and the \
         race starts after 1.0 km."
    );
    assert!(
        (-1000.0..-980.0).contains(&grid.place_m),
        "{}",
        grid.place_m
    );
    assert!((grid.left_m - 4990.0).abs() < 12.0, "{}", grid.left_m);
    assert_eq!(race(app).start_m, 0.0);
    // The car stands ahead, and nothing is said of a pace before his first stroke.
    let (car, pace) = (grid.car.unwrap(), grid.pace.unwrap());
    assert!((car.rear_m - grid.place_m - car.ahead_m).abs() < 0.02 && car.ahead_m > 0.69);
    assert_eq!((car.speed_mps, car.is_leaving), (0.0, false));
    assert_eq!((pace.value, pace.state_text), (0.0, None));

    // Under way: nobody has a place or a gap, and nothing happens.
    bench.sim.set_cadence(88.0);
    bench.ride_for(Duration::from_secs(40)).await;
    let (ride, now) = (live(app), my_race(app));
    let car = now.roll_out.clone().unwrap();
    assert!((600.0..950.0).contains(&car.left_m), "{}", car.left_m);
    assert_eq!(car.left_word_text, "m to the start");
    let number: f64 = car.left_number_text.parse().unwrap();
    assert!((number - car.left_m).abs() <= 10.0, "{number}");
    assert_eq!(car.waits_text, None);
    let (ahead, pace) = (now.car.clone().unwrap(), now.pace.clone().unwrap());
    assert!(
        ahead.speed_mps > 3.0 && !ahead.is_leaving && ahead.ahead_m > 0.0,
        "{ahead:?}"
    );
    assert!((pace.on_pace_from..=1.0).contains(&pace.value), "{pace:?}");
    assert_eq!(
        (&*now.lap_text, &*car.title_text),
        ("Neutral start", "Neutral start")
    );
    assert_eq!(now.stage, RaceStageWord::Racing);
    assert_eq!(
        (&*now.standing_number_text, &*now.standing_word_text),
        ("6", "riders")
    );
    assert_eq!((now.change, now.news, now.notice), (None, None, None));
    assert!(now.groups.is_empty());
    let field = app.race_field().latest();
    assert!(field.riders.iter().all(|rider| rider.gap_text.is_none()));
    assert!(field.riders.iter().all(|rider| rider.speed_mps > 3.0));
    // Before the line he is on the last metres of the lap before.
    let road = ride.road.unwrap();
    assert!((road.lap_distance_m - now.place_m).abs() < 1.0 && now.place_m < 0.0);
    assert_eq!(road.lap_text.as_deref(), Some("before the start"));
    assert_eq!(road.lap_distance_word_text, "before the start");
    assert!((0.8..0.9).contains(&road.position), "{}", road.position);
    let graph = ride.graph.unwrap();
    assert!((graph.from..graph.to).contains(&now.place_m), "{graph:?}");

    // He stops: all wait for him, for a minute and longer, and the clock of the ride goes on.
    bench.sim.set_cadence(0.0);
    let waiting = until(app, |race| {
        race.roll_out.as_ref().is_some_and(|car| car.waits)
    })
    .await;
    let text = waiting.roll_out.unwrap().waits_text;
    assert_eq!(text.as_deref(), Some("The field waits for you"));
    let pace = waiting.pace.unwrap();
    assert!(pace.value < pace.on_pace_from, "{pace:?}");
    assert_eq!(pace.state_text, text);
    let before = live(app).elapsed.s;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(live(app).elapsed.s > before + 55.0);
    assert!(
        app.race_field()
            .latest()
            .riders
            .iter()
            .all(|rider| rider.speed_mps < 0.1)
    );
    bench.sim.set_cadence(88.0);

    // The flag.
    let racing = until(app, |race| race.notice.is_some()).await;
    assert_eq!(
        (racing.notice.unwrap().text, racing.roll_out),
        ("Racing".to_owned(), None)
    );
    assert_eq!(racing.pace, None);
    let car = racing.car.unwrap();
    assert!(car.is_leaving && car.speed_mps > 5.0, "{car:?}");
    let began = live(app).elapsed.s;
    let gone = until(app, |race| race.car.is_none()).await;
    assert!(gone.result.is_none() && live(app).elapsed.s < began + 100.0);
    let home = until(app, |race| race.result.is_some()).await;
    let time = home.result.clone().unwrap().time.unwrap().s;
    let ridden = live(app).elapsed.s;
    // The time of the race is that from the flag on; the ride has all of it.
    assert!(
        (ridden - began - time).abs() < 3.0,
        "{ridden} {began} {time}"
    );
    let distance = live(app).distance_m.unwrap();
    assert!((5990.0..6050.0).contains(&distance), "{distance}");
    assert!(
        race(app)
            .events
            .iter()
            .all(|news| news.at.s <= time + 200.0)
    );
    app.act(RideAction::Save);
    bench.end().await;
    let review = area(app, "ride_review")["ride"].clone();
    let raced = &review["race"];
    assert_eq!(
        raced["about_text"],
        format!("Race, {} of 6", home.rank_text)
    );
    assert_eq!(
        raced["setup_text"],
        "5 riders at 90 to 105 % of your FTP · 5.0 km · 1.0 km neutral before it"
    );
    let lines = raced["race"]["result"].as_array().unwrap();
    let mine = lines.iter().find(|line| line["is_me"] == true).unwrap();
    assert_eq!(mine["time"]["s"], json!(time));
    let figure = review["figures"]["distance_m"].as_f64().unwrap();
    assert!(figure > 5950.0, "{figure}");
    app.close().await;
}

/// Two laps to the line: what the card says on the way, and where the graph and the banners
/// are put.
#[tokio::test(start_paused = true)]
async fn the_finish_of_a_race_is_told_as_it_comes() {
    let bench = ready(3).await;
    let app = &bench.app;
    send(app, json!({"set_race_laps": {"laps": 2}})).await;
    send(app, json!("start_ride")).await;
    bench.sim.set_cadence(88.0);
    bench.ride_for(Duration::from_secs(5)).await;
    let whole = race(app);
    assert_eq!(
        (whole.length_m, whole.flamme_m, whole.zero_m),
        (10_000.0, Some(9_000.0), None)
    );
    let notice = |race: &LiveRace| race.notice.as_ref().map(|n| (n.kind, n.text.clone()));
    assert_eq!(notice(&my_race(app)), None);

    let last = until(app, |race| race.lap == 2).await;
    let told = Some((RaceNoticeKind::LapsToGo, "Last lap".to_owned()));
    assert_eq!((notice(&last), last.left_mark), (told, None));
    let kilometre = until(app, |race| race.left_m <= 1000.0).await;
    let told = Some((RaceNoticeKind::LastKilometre, "Last kilometre".to_owned()));
    assert_eq!(notice(&kilometre), told);
    assert_eq!(kilometre.left_text, "1 km to go");
    assert_eq!(kilometre.left_mark, Some(DistanceMark::LastKilometre));
    let near = until(app, |race| race.left_m < 700.0).await;
    assert_eq!((notice(&near), &*near.left_text), (None, "700 m to go"));
    let sight = until(app, |race| race.left_m < 90.0).await;
    assert_eq!(sight.left_mark, Some(DistanceMark::Finish));
    let home = until(app, |race| race.result.is_some()).await;
    assert_eq!((home.notice, home.left_mark), (None, None));
    app.close().await;
}

/// The app dies while the field rolls out, before the line of a loop. The next one offers the race, and
/// it goes on behind the car from the same place, to the flag and over the line.
#[tokio::test(start_paused = true)]
async fn an_interrupted_roll_out_is_carried_on() {
    let bench = ready(4).await;
    let app = &bench.app;
    send(app, json!({"set_race_roll_out": {"metres": 1000}})).await;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(60)).await;
    let (root, before) = (bench.crashed(), my_race(app));
    assert!(before.roll_out.is_some() && before.place_m < -300.0);
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;

    let sim = SimTransport::new(3);
    let other = App::attach(options(&root, &sim, clock(common::TODAY))).unwrap();
    let mut launch = other.launched();
    let state = launch
        .until(|state| {
            let ride = state.unfinished.first();
            let on = ride.and_then(|ride| ride.carrying_on.as_ref());
            on.is_some_and(|on| on.missing.is_empty())
        })
        .await
        .unwrap();
    let go_on = serde_json::to_value(&state.unfinished[0].offers[0]).unwrap();
    assert_eq!(go_on["refused_text"], Value::Null);
    sim.set_cadence(0.0);
    send(&other, go_on["command"].clone()).await;
    let after = my_race(&other);
    // The last of the journal may not have been on the disk.
    assert!((after.place_m - before.place_m).abs() < 60.0, "{after:?}");
    let left_m = after.roll_out.unwrap().left_m;
    assert!((left_m + after.place_m).abs() < 25.0, "{left_m}");
    sim.set_cadence(88.0);
    send(&other, json!({"act": {"action": "resume"}})).await;
    let racing = until(&other, |race| race.notice.is_some()).await;
    assert_eq!(racing.roll_out, None);
    until(&other, |race| race.result.is_some()).await;
    other.act(RideAction::Save);
    let mut ride = other.ride();
    ride.until(|stage| !stage.is_active()).await.unwrap();
    let raced = area(&other, "ride_review")["ride"]["race"].clone();
    assert_eq!(raced["is_finished"], true);
    other.close().await;
}

/// He ends the ride while the field still rolls out: it is kept, as a race that nobody has finished.
#[tokio::test(start_paused = true)]
async fn a_race_that_never_began_is_kept() {
    let bench = ready(4).await;
    let app = &bench.app;
    send(app, json!({"set_race_roll_out": {"metres": 1000}})).await;
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(90)).await;
    assert!(my_race(app).roll_out.is_some());
    app.act(RideAction::Save);
    bench.end().await;
    let review = area(app, "ride_review")["ride"].clone();
    let raced = &review["race"];
    assert_eq!(raced["about_text"], "Race, not finished");
    assert_eq!(raced["race"]["events"], json!([]));
    let lines = raced["race"]["result"].as_array().unwrap();
    assert!(lines.iter().all(|line| line["time"] == Value::Null));
    assert!(review["figures"]["distance_m"].as_f64().unwrap() > 300.0);
    app.close().await;
}

/// Round a small loop with a hill, whose lap is shorter than the roll-out: whatever is told of the road
/// before the line is a number, and the graph holds him.
#[tokio::test(start_paused = true)]
async fn a_roll_out_longer_than_the_lap_is_told_in_numbers() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_oval(&worlds, 20.0);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    prepare(app, 3).await;
    let oval = json!({"choose_route": {"world_id": "oval", "route_id": "main"}});
    send(app, oval).await;
    send(app, json!({"set_race_laps": {"laps": 2}})).await;
    send(app, json!({"set_race_roll_out": {"metres": 2000}})).await;
    send(app, json!("start_ride")).await;
    let mut seconds = 0;
    while my_race(app).roll_out.is_some() {
        seconds += 1;
        bench.ride_for(Duration::from_secs(seconds)).await;
        let (ride, now) = (live(app), my_race(app));
        let (road, graph) = (ride.road.unwrap(), ride.graph.unwrap());
        assert!((0.0..=1.0).contains(&road.position), "{}", road.position);
        assert!((-0.1..=20.1).contains(&road.altitude_m), "{road:?}");
        assert!(graph.from <= now.place_m + 1.0 && now.place_m <= graph.to + 1.0);
        assert!(seconds < 900);
    }
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}
