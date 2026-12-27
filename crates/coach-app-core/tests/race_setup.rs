//! The race before it is ridden: read as an interface reads it, and changed with the commands
//! it comes with.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use coach_app_core::App;
use coach_app_core::command::{Answer, Command, Failure};
use coach_app_core::prepare::RideChoice;
use coach_app_core::race_setup::{Amount, RaceSetup};
use coach_core::model::ProfileValue;
use common::{Bench, TODAY, clock, make_worlds, options};
use serde_json::{Value, json};

/// Three kilometres, with a climb of one from the first on.
const GPX: &str = r#"<gpx version="1.1"><trk><name>Up</name><trkseg>
    <trkpt lat="50.800" lon="3.60"><ele>20</ele></trkpt>
    <trkpt lat="50.809" lon="3.60"><ele>20</ele></trkpt>
    <trkpt lat="50.818" lon="3.60"><ele>70</ele></trkpt>
    <trkpt lat="50.827" lon="3.60"><ele>70</ele></trkpt></trkseg></trk></gpx>"#;

fn with_worlds() -> Bench {
    Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    })
}

/// A rider who has chosen a race round the hill: a loop of 942 m with one climb.
async fn ready() -> Bench {
    let bench = with_worlds();
    bench.set_rider(200).await;
    send(&bench.app, json!({"choose": {"ride": "race"}})).await;
    go_to(&bench.app, "round_hill", "main").await;
    bench
}

async fn try_send(app: &App, command: Value) -> Result<Answer, Failure> {
    let command: Command = serde_json::from_value(command).unwrap();
    app.dispatch(command).await.map_err(|error| (&error).into())
}

async fn send(app: &App, command: Value) -> Answer {
    try_send(app, command).await.unwrap()
}

/// Why a command is not carried out.
async fn refused(app: &App, command: Value) -> String {
    try_send(app, command).await.unwrap_err().message
}

async fn go_to(app: &App, world: impl serde::Serialize, route: &str) {
    send(
        app,
        json!({"choose_route": {"world_id": world, "route_id": route}}),
    )
    .await;
}

fn race(app: &App) -> RaceSetup {
    *app.race_setup().latest().race.clone().expect("no race")
}

/// The same as an interface gets it.
fn seen(app: &App) -> Value {
    serde_json::to_value(race(app)).unwrap()
}

/// The offer with this label.
fn offer(offers: &Value, label: &str) -> Value {
    let mut offers = offers.as_array().unwrap().iter();
    offers
        .find(|offer| offer["label"] == label)
        .unwrap()
        .clone()
}

async fn press(app: &App, offer: &Value) {
    assert_eq!(offer["refused_text"], Value::Null, "{offer}");
    send(app, offer["command"].clone()).await;
}

fn chosen(offers: &Value) -> Vec<&str> {
    let offers = offers.as_array().unwrap().iter();
    let chosen = offers.filter(|offer| offer["is_chosen"] == true);
    chosen
        .map(|offer| offer["label"].as_str().unwrap())
        .collect()
}

/// Waits until it is known how long the race takes.
async fn timed(app: &App) -> RaceSetup {
    let mut setup = app.race_setup();
    let is_known = |state: &coach_app_core::race_setup::RaceSetupState| {
        state
            .race
            .as_ref()
            .is_some_and(|race| race.duration.is_some())
    };
    let state = setup.until(is_known).await.unwrap();
    *state.race.clone().unwrap()
}

fn figure(race: &RaceSetup, key: &str) -> (Option<f64>, String) {
    let figure = race.figures.iter().find(|figure| figure.key == key);
    let figure = figure.unwrap();
    (figure.value, figure.text.clone())
}

fn laps(race: &RaceSetup) -> Amount {
    race.laps.clone().expect("no road")
}

/// What the rider of this name is known by.
fn id_of(app: &App, name: &str) -> String {
    let bots = race(app).bots;
    let bot = bots.into_iter().find(|bot| bot.name == name);
    bot.expect(name).id
}

fn labels(race: &RaceSetup) -> Vec<(&str, &str)> {
    let marks = race.marks.iter();
    marks.map(|m| (&*m.label, &*m.at_text)).collect()
}

#[tokio::test]
async fn a_race_is_shown_as_it_will_be_ridden() {
    let bench = ready().await;
    let app = &bench.app;
    let setup = seen(app);
    assert_eq!(
        setup["about_text"],
        "Race against 11 riders at 90 to 105 % of your FTP, a few planned attacks"
    );
    assert_eq!(
        setup["laps"],
        json!({"value": 2, "value_text": "2 laps", "min": 1, "max": 20, "unit": ""})
    );
    assert_eq!(setup["bot_count"]["value_text"], "11 riders");
    assert_eq!(chosen(&setup["levels"]), ["Even"]);
    assert_eq!(chosen(&setup["tempers"]), ["Mixed"]);
    assert_eq!(setup["attack_count"], 2);
    assert_eq!(setup["attack_count_text"], "2 planned");
    assert_eq!(
        (&setup["is_loop"], &setup["is_customized"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(setup["problem_text"], Value::Null);
    let strongest = &setup["bots"][0];
    assert_eq!(strongest["name"], "Anna");
    // 105 % of 200 W for 60 kg.
    assert_eq!(strongest["level"]["value_text"], "105 % · 3.5 W/kg");
    assert_eq!(strongest["ftp_w"], 210.0);
    assert_eq!(strongest["mass"]["value_text"], "as you");
    assert_eq!(
        chosen(&strongest["styles"]),
        [strongest["style_text"].as_str().unwrap()]
    );
    let words: Vec<_> = strongest["styles"].as_array().unwrap().iter().collect();
    assert_eq!(words[4]["label"], "Wheel sucker");

    // The figures are those of both laps; the time comes later.
    let first = race(app);
    let (length, _) = figure(&first, "distance");
    let length = length.unwrap();
    assert_eq!(first.length_m, Some(length));
    assert!((1870.0..1900.0).contains(&length));
    assert_eq!(figure(&first, "climbs"), (Some(2.0), "2".to_owned()));
    let timed = timed(app).await;
    let (seconds, text) = figure(&timed, "time");
    let duration = timed.duration.clone().unwrap();
    assert_eq!(
        (seconds, text),
        (Some(duration.s), format!("about {}", duration.text))
    );
    // Two kilometres on 200 W.
    assert!((120.0..=420.0).contains(&duration.s), "{}", duration.s);

    // Its marks: the second lap, and the two attacks, in the order of the road.
    let marks = &timed.marks;
    assert_eq!(marks.len(), 3);
    assert!(marks.is_sorted_by(|a, b| a.at_m <= b.at_m));
    let lap = marks.iter().find(|mark| mark.label == "Lap 2").unwrap();
    assert!((lap.at_m - length / 2.0).abs() < 1e-6 && !lap.is_movable);
    app.close().await;
}

/// What the rider sees and presses works: every offer in the state, once.
#[tokio::test]
async fn every_offer_can_be_sent() {
    fn offers(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(object) if object.contains_key("command") => found.push(value.clone()),
            Value::Object(object) => object.values().for_each(|value| offers(value, found)),
            Value::Array(items) => items.iter().for_each(|value| offers(value, found)),
            _ => {}
        }
    }
    let bench = ready().await;
    let app = &bench.app;
    let count = {
        let mut all = Vec::new();
        offers(&seen(app), &mut all);
        all.len()
    };
    assert!(count > 80, "{count}");
    // Each on the same race.
    for index in 0..count {
        send(app, json!({"choose_race_level": {"level": "even"}})).await;
        send(app, json!({"choose_race_temper": {"temper": "mixed"}})).await;
        send(app, json!({"set_race_bots": {"count": 11}})).await;
        let mut all = Vec::new();
        offers(&seen(app), &mut all);
        assert_eq!(all.len(), count);
        let offer = &all[index];
        if offer["command"].is_object() && offer["refused_text"].is_null() {
            press(app, offer).await;
            assert_eq!(race(app).problem_text, None, "{offer}");
        }
    }
    app.close().await;
}

#[tokio::test]
async fn a_race_changed_by_hand_asks_before_it_is_made_anew() {
    let bench = ready().await;
    let app = &bench.app;
    let harder = offer(&seen(app)["levels"], "Harder");
    assert_eq!(harder["confirm_text"], Value::Null);
    assert_eq!(harder["about_text"], "100 to 115 % of your FTP");
    press(app, &harder).await;
    assert_eq!(race(app).level_text, "100 to 115 % of your FTP");
    // What changes nothing is no change by hand.
    let style = race(app).bots[1].style;
    let id = id_of(app, "Ben");
    let same = json!({"edit_race_bot": {"bot_id": id, "change": {"style": style}}});
    send(app, same).await;
    assert!(!race(app).is_customized);

    let edit = |change: Value| json!({"edit_race_bot": {"bot_id": id, "change": change}});
    send(app, edit(json!({"style": "wheel_sucker"}))).await;
    send(app, edit(json!({"level_percent": 80}))).await;
    send(app, edit(json!({"mass_kg": 80}))).await;
    let after = race(app);
    let ben = &after.bots[1];
    assert_eq!(ben.style_text, "Wheel sucker");
    assert_eq!(ben.level.value_text, "80 % · 2.0 W/kg");
    assert_eq!(ben.mass.value_text, "80 kg");
    assert_eq!(after.level_text, "80 to 115 % of your FTP");
    assert!(after.is_customized);
    let state = seen(app);
    for list in ["levels", "tempers"] {
        assert_eq!(chosen(&state[list]), [""; 0]);
        assert!(state[list][0]["confirm_text"].is_string());
    }
    // Weight as the rider again: what is offered for it knows how.
    let as_you = |app: &App| seen(app)["bots"][1]["mass_as_you"].clone();
    assert_eq!(as_you(app)["is_chosen"], false);
    press(app, &as_you(app)).await;
    assert_eq!(race(app).bots[1].mass.value_text, "as you");
    assert_eq!(
        (&as_you(app)["is_chosen"], &as_you(app)["label"]),
        (&json!(true), &json!("As you"))
    );
    send(app, edit(json!({"mass_kg": 80}))).await;
    // More riders and fewer leave what was changed.
    send(app, json!({"set_race_bots": {"count": 14}})).await;
    let more = race(app);
    assert_eq!((more.bots.len(), &more.bots[1]), (14, ben));
    assert_eq!(more.bots[13].level.value, 108);
    send(app, json!({"set_race_bots": {"count": 2}})).await;
    // Whatever he is called, he is the same one.
    send(app, edit(json!({"name": " Bert "}))).await;
    let bert = race(app).bots[1].clone();
    assert_eq!((&*bert.name, &bert.id), ("Bert", &id));
    send(app, edit(json!({"mass_kg": null}))).await;
    assert_eq!(race(app).bots[1].mass.value_text, "as you");

    press(app, &offer(&seen(app)["levels"], "Easier")).await;
    let anew = race(app);
    assert!(!anew.is_customized);
    assert_eq!((anew.bots.len(), &*anew.bots[1].name), (2, "Ben"));
    assert_eq!(chosen(&seen(app)["levels"]), ["Easier"]);
    // The new one is another rider, also with the name of the old one.
    let gone = refused(app, edit(json!({"mass_kg": 90}))).await;
    assert_eq!(gone, "This rider is not there any more.");
    assert_eq!(race(app), anew);
    app.close().await;
}

#[tokio::test]
async fn an_attack_is_planned_moved_and_taken_out() {
    let bench = ready().await;
    let app = &bench.app;
    send(app, json!({"set_race_laps": {"laps": 12}})).await;
    send(app, json!({"choose_race_temper": {"temper": "calm"}})).await;
    let calm = race(app);
    assert_eq!(calm.attack_count_text.as_deref(), Some("None planned"));
    assert!(calm.about_text.ends_with(", no planned attacks"));
    assert_eq!(calm.marks.len(), 11);
    let lap_m = calm.length_m.unwrap() / 12.0;

    let place = async |command: Value| match send(app, command).await {
        Answer::PlacedAttack(mark) => mark,
        other => panic!("{other:?}"),
    };
    // Where the core thinks best: at the last climb.
    let carl = id_of(app, "Carl");
    let mark = place(json!({"add_race_attack": {"bot_id": carl, "at_m": null}})).await;
    assert_eq!(mark.at_text, "Lap 12, climb 1");
    let id = mark.id.clone();
    assert_eq!((&*mark.label, mark.is_movable), ("Carl", true));
    let shown = race(app);
    assert!(shown.marks.contains(&mark) && shown.is_customized);
    let foot = mark.at_m - 11.0 * lap_m;

    // Dragged near another climb it goes to its foot, else where it is dropped.
    let to = |at_m: f64| json!({"move_race_attack": {"attack_id": id, "at_m": at_m}});
    let mark = place(to(4.0 * lap_m + foot + 30.0)).await;
    assert_eq!((&*mark.at_text, &mark.id), ("Lap 5, climb 1", &id));
    assert!((mark.at_m - 4.0 * lap_m - foot).abs() < 1e-6);
    let mark = place(to(5.0 * lap_m - 100.0)).await;
    assert_eq!(mark.at_text, "After 4.6 km");
    assert_eq!(place(to(9900.0)).await.at_text, "1.4 km to go");
    // Neither in the rows of the start nor in the sprint.
    assert!(place(to(0.0)).await.at_m > 0.0);
    assert!(place(to(1e9)).await.at_m < shown.length_m.unwrap() - 200.0);

    let attack = &race(app).bots[2].attacks[0];
    assert_eq!(attack.strength_text, "160 % of Carl's own FTP");
    let edit = |change: Value| json!({"edit_race_attack": {"attack_id": id, "change": change}});
    send(app, edit(json!({"duration_s": 60}))).await;
    send(app, edit(json!({"strength_percent": 200}))).await;
    let attack = serde_json::to_value(&race(app).bots[2].attacks[0]).unwrap();
    assert!(attack["text"].as_str().unwrap().ends_with(" to go · 1 min"));
    assert_eq!(chosen(&attack["durations"]), ["1 min"]);
    assert_eq!(chosen(&attack["strengths"]), ["200 %"]);

    // Pressed twice, one goes, and the others stay what they are.
    let second = place(json!({"add_race_attack": {"bot_id": carl, "at_m": 2000}})).await;
    let third = place(json!({"add_race_attack": {"bot_id": carl, "at_m": 5000}})).await;
    let remove = offer(&attack["offers"], "Remove")["command"].clone();
    let (one, other) = tokio::join!(try_send(app, remove.clone()), try_send(app, remove.clone()));
    assert_eq!(one, Ok(Answer::Done));
    let gone = "This attack is not there any more.";
    assert_eq!(other.unwrap_err().message, gone);
    let left = || -> Vec<String> {
        let attacks = race(app).bots[2].attacks.clone().into_iter();
        attacks.map(|attack| attack.id).collect()
    };
    assert_eq!(left(), [&*second.id, &*third.id]);
    // One that comes later is another one.
    let fourth = place(json!({"add_race_attack": {"bot_id": carl, "at_m": null}})).await;
    for command in [remove, to(5000.0), edit(json!({"duration_s": 30}))] {
        assert_eq!(refused(app, command).await, gone);
    }
    assert_eq!(left(), [&*second.id, &*third.id, &*fourth.id]);

    // Five are enough.
    for _ in 0..2 {
        place(json!({"add_race_attack": {"bot_id": carl, "at_m": null}})).await;
    }
    let add = offer(&seen(app)["bots"][2]["offers"], "Add an attack");
    let enough = "A rider can have five attacks at most.";
    assert_eq!(add["refused_text"], enough);
    assert_eq!(refused(app, add["command"].clone()).await, enough);
    assert_eq!(left().len(), 5);
    app.close().await;
}

/// Two attacks of one rider that overlap make no sense: the later one goes beside.
#[tokio::test]
async fn the_attacks_of_a_rider_come_one_after_another() {
    let bench = ready().await;
    let app = &bench.app;
    send(app, json!({"choose_race_temper": {"temper": "calm"}})).await;
    go_to(app, None::<&str>, "flat").await;
    let carl = id_of(app, "Carl");
    let add = async |at: f64| {
        let command = json!({"add_race_attack": {"bot_id": carl, "at_m": at}});
        match send(app, command).await {
            Answer::PlacedAttack(mark) => mark,
            other => panic!("{other:?}"),
        }
    };
    let first = add(5000.0).await;
    assert!((first.at_m - 5000.0).abs() < 1.0);
    // At the same place: after it, or before it.
    let second = add(5000.0).await;
    let away = (second.at_m - 5000.0).abs();
    assert!((300.0..800.0).contains(&away), "{second:?}");
    // Moved onto the first one it does not cover it either, and the answer is where it is.
    let to = json!({"move_race_attack": {"attack_id": second.id, "at_m": 5010.0}});
    let Answer::PlacedAttack(moved) = send(app, to).await else {
        panic!("no mark");
    };
    assert!((moved.at_m - 5000.0).abs() > 300.0, "{moved:?}");
    assert!(race(app).marks.contains(&moved));
    // One that would last into the next is refused, and nothing is changed.
    let early = if moved.at_m < first.at_m {
        &moved
    } else {
        &first
    };
    let before = race(app);
    let longer =
        json!({"edit_race_attack": {"attack_id": early.id, "change": {"duration_s": 180}}});
    assert_eq!(
        refused(app, longer).await,
        "It would reach into another attack of Carl."
    );
    assert_eq!(race(app), before);
    // Another rider attacks where he likes.
    let dora = id_of(app, "Dora");
    let same = json!({"add_race_attack": {"bot_id": dora, "at_m": 5000.0}});
    send(app, same).await;
    assert!((race(app).bots[3].attacks[0].at_m.unwrap() - 5000.0).abs() < 1.0);

    // They are listed in the order of the road, whenever they were planned.
    add(9000.0).await;
    add(1000.0).await;
    let places: Vec<f64> = race(app).bots[2]
        .attacks
        .iter()
        .map(|attack| attack.at_m.unwrap())
        .collect();
    assert_eq!(places.len(), 4);
    assert!(places.is_sorted(), "{places:?}");

    // On a short road there is no room for five.
    go_to(app, "climb", "main").await;
    let emil = id_of(app, "Emil");
    let command = json!({"add_race_attack": {"bot_id": emil, "at_m": null}});
    let mut answer = try_send(app, command.clone()).await;
    while answer.is_ok() {
        answer = try_send(app, command.clone()).await;
    }
    let count = race(app).bots[4].attacks.len();
    assert!((1..5).contains(&count), "{count}");
    assert_eq!(
        answer.unwrap_err().message,
        "There is no room for it beside the other attacks of Emil."
    );
    app.close().await;
}

/// A rider who leaves takes his identifier along: whoever comes later with his name is not
/// changed by what was meant for him.
#[tokio::test]
async fn a_command_for_a_rider_who_is_gone_finds_nobody() {
    let bench = ready().await;
    let app = &bench.app;
    let anna = id_of(app, "Anna");
    send(app, json!({"remove_race_bot": {"bot_id": anna}})).await;
    send(app, json!("add_race_bot")).await;
    assert_ne!(id_of(app, "Anna"), anna);
    // Two swap their names; who was seen under an old one is still meant.
    let (ben, carl) = (id_of(app, "Ben"), id_of(app, "Carl"));
    for (id, name) in [(&ben, "Tmp"), (&carl, "Ben"), (&ben, "Carl")] {
        let change = json!({"edit_race_bot": {"bot_id": id, "change": {"name": name}}});
        send(app, change).await;
    }
    send(app, json!({"remove_race_bot": {"bot_id": ben}})).await;
    assert_eq!(id_of(app, "Ben"), carl);
    let before = race(app);
    for command in [
        json!({"remove_race_bot": {"bot_id": anna}}),
        json!({"remove_race_bot": {"bot_id": ben}}),
        json!({"edit_race_bot": {"bot_id": anna, "change": {"style": "steady"}}}),
        json!({"add_race_attack": {"bot_id": ben, "at_m": null}}),
    ] {
        let sentence = refused(app, command).await;
        assert_eq!(sentence, "This rider is not there any more.");
    }
    assert_eq!(race(app), before);
    app.close().await;
}

#[tokio::test]
async fn what_does_not_fit_the_road_waits_for_one_where_it_does() {
    let bench = ready().await;
    let app = &bench.app;
    send(app, json!({"set_race_laps": {"laps": 7}})).await;
    // As it was made, it is made anew for every road.
    go_to(app, None::<&str>, "flat").await;
    let flat = race(app);
    assert_eq!((flat.length_m, flat.is_loop), (Some(35_000.0), true));
    assert_eq!(flat.problem_text, None);
    let places: Vec<_> = flat.marks.iter().filter(|mark| mark.is_movable).collect();
    assert_eq!(places.len(), 2);
    assert!(places.iter().all(|mark| mark.at_text.ends_with(" to go")));

    go_to(app, "round_hill", "main").await;
    let dora = id_of(app, "Dora");
    let add = json!({"add_race_attack": {"bot_id": dora, "at_m": null}});
    send(app, add).await;
    let by_hand = race(app);
    assert_eq!(laps(&by_hand).value, 7);
    let dora = |race: &RaceSetup| race.bots[3].attacks.last().unwrap().clone();
    assert_eq!(dora(&by_hand).at_text, "Lap 7, climb 1");

    // A road that is no loop is ridden once.
    go_to(app, "climb", "main").await;
    let once = race(app);
    assert_eq!((laps(&once).value, laps(&once).max), (1, 1));
    assert_eq!(laps(&once).value_text, "Start to finish");
    assert_eq!(
        dora(&once).problem_text.as_deref(),
        Some("This race has only 1 climb: the attack is left out.")
    );
    assert_eq!(dora(&once).at_m, None);
    assert!(once.marks.iter().all(|mark| mark.label != "Dora"));
    let told = once.problem_text.as_ref().unwrap();
    assert!(told.contains("left out"), "{told}");
    // What is counted is what takes place.
    let there = once.marks.iter().filter(|mark| mark.is_movable).count();
    let planned: usize = once.bots.iter().map(|bot| bot.attacks.len()).sum();
    assert!(there < planned);
    assert_eq!(once.attack_count, Some(there as u32));
    assert_eq!(by_hand.attack_count, Some(3));
    assert!(by_hand.about_text.ends_with(", a few planned attacks"));
    let no_loop = refused(app, json!({"set_race_laps": {"laps": 3}})).await;
    assert!(no_loop.starts_with("This road is no loop"), "{no_loop}");
    // It is timed without them, and changed as anywhere.
    timed(app).await;
    send(
        app,
        json!({"remove_race_bot": {"bot_id": id_of(app, "Anna")}}),
    )
    .await;

    // Back on the first one everything is there again.
    go_to(app, "round_hill", "main").await;
    let back = race(app);
    assert_eq!((laps(&back).value, &back.problem_text), (7, &None));
    assert_eq!(back.bots[..], by_hand.bots[1..]);

    // With fewer laps some of it does not fit either.
    send(app, json!({"set_race_laps": {"laps": 1}})).await;
    assert!(race(app).problem_text.is_some());
    app.close().await;
}

/// A road of these stretches, each so many metres long and ending so high; it begins at 100 m.
fn gpx(stretches: &[(f64, f64)]) -> String {
    let point = |metres: f64, height: f64| {
        let lat = 50.8 + metres / 111_200.0;
        format!(r#"<trkpt lat="{lat:.6}" lon="3.60"><ele>{height}</ele></trkpt>"#)
    };
    let mut at_m = 0.0;
    let mut points = point(at_m, 100.0);
    for (length, height) in stretches {
        at_m += length;
        points += &point(at_m, *height);
    }
    format!(r#"<gpx version="1.1"><trk><name>Road</name><trkseg>{points}</trkseg></trk></gpx>"#)
}

/// Imports the road and races on it.
async fn race_on(bench: &Bench, name: &str, stretches: &[(f64, f64)]) {
    let app = &bench.app;
    let path = bench.root.path().join(name);
    std::fs::write(&path, gpx(stretches)).unwrap();
    send(app, json!({"import_file": {"path": path}})).await;
    let courses = app.library().latest().courses.clone();
    let id = courses.iter().map(|course| course.id).max().unwrap();
    go_to(app, Value::Null, &id.to_string()).await;
}

/// A road that is ridden once gives its first metres to the roll-out: the climbing, the climbs
/// and the steepest are those of what is left.
#[tokio::test]
async fn a_road_ridden_once_has_the_race_s_climbing() {
    let bench = ready().await;
    let app = &bench.app;
    // A short climb that the roll-out has all of.
    race_on(&bench, "first.gpx", &[(300.0, 124.0), (2700.0, 124.0)]).await;
    let figures = |app: &App| {
        let race = race(app);
        ["climbing", "climbs", "steepest"].map(|key| figure(&race, key).1)
    };
    assert_eq!(figures(app), ["0 m", "0", "0 %"]);
    send(app, json!({"set_race_roll_out": {"metres": 0}})).await;
    assert_eq!(figures(app), ["24 m", "1", "8 %"]);
    // One that goes on past the flag is a climb of the race, with what is left of it to climb.
    send(app, json!({"set_race_roll_out": {"metres": 500}})).await;
    race_on(&bench, "long.gpx", &[(1000.0, 180.0), (2000.0, 180.0)]).await;
    assert_eq!(figures(app), ["40 m", "1", "8 %"]);
    // One of which next to nothing is left is none.
    race_on(&bench, "almost.gpx", &[(520.0, 141.6), (2480.0, 141.6)]).await;
    assert_eq!(figures(app)[1], "0");
    app.close().await;
}

/// The line says where the roll-out is steep, and nothing of that where it is not.
#[tokio::test]
async fn a_steep_roll_out_is_told() {
    let bench = ready().await;
    let app = &bench.app;
    let told = |app: &App| {
        let text = race(app).roll_out.about_text;
        let (_, steep) = text.split_once("count from the flag.").unwrap();
        steep.to_owned()
    };
    for (name, height, steep) in [
        ("level.gpx", 100.0, ""),
        // 3 % down and 5 % up are within what is not told.
        ("gentle down.gpx", 70.0, ""),
        ("gentle up.gpx", 150.0, ""),
        (
            "down.gpx",
            0.0,
            " It runs downhill (10 % at its steepest): the gear on the trainer is not learned \
             there.",
        ),
        ("up.gpx", 180.0, " It climbs (8 % at its steepest)."),
    ] {
        race_on(&bench, name, &[(1000.0, height), (2000.0, height)]).await;
        assert_eq!(told(app), steep, "{name}");
    }
    // Round the whole lap of the hill it does both.
    go_to(app, "round_hill", "main").await;
    send(app, json!({"set_race_roll_out": {"metres": 1000}})).await;
    let steep = told(app);
    assert!(steep.starts_with(" It runs downhill (8 %"), "{steep}");
    assert!(
        steep.ends_with(" It climbs (8 % at its steepest)."),
        "{steep}"
    );
    app.close().await;
}

#[tokio::test]
async fn an_imported_route_is_raced_from_its_start_to_its_finish() {
    let bench = ready().await;
    let app = &bench.app;
    let file = bench.root.path().join("up.gpx");
    std::fs::write(&file, GPX).unwrap();
    send(app, json!({"import_file": {"path": file}})).await;
    let id = app.library().latest().courses[0].id.to_string();
    go_to(app, None::<&str>, &id).await;
    let race = race(app);
    assert!(!race.is_loop);
    assert_eq!(
        (race.end_text.as_deref(), race.problem_text.as_deref()),
        (Some("3.0 km"), None)
    );
    assert_eq!(race.marks.len(), 2);
    app.close().await;
}

#[tokio::test]
async fn a_road_that_cannot_be_raced_says_why() {
    let logged = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&logged);
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.log = Arc::new(move |line| log.lock().unwrap().push(line.to_owned()));
    });
    bench.set_rider(200).await;
    send(&bench.app, json!({"choose": {"ride": "race"}})).await;
    go_to(&bench.app, "round_hill", "main").await;
    let app = &bench.app;
    send(app, json!({"set_race_laps": {"laps": 3}})).await;
    // Twelve riders line up over a dozen metres.
    let short = json!({"course": {"made_up": [[10.0, 0.0]]}});
    send(app, json!({"choose_place": {"place": short}})).await;
    let short = race(app);
    let told = short.problem_text.unwrap();
    assert!(
        told.starts_with("This race is hardly longer than"),
        "{told}"
    );
    assert_eq!(
        (
            short.attack_count_text.as_deref().unwrap(),
            &*short.figures[2].text
        ),
        ("None planned", "–")
    );
    assert!(app.preparation().latest().missing.contains(&told));
    let add = offer(&seen(app)["bots"][0]["offers"], "Add an attack");
    let sentence = "This race is too short for an attack.";
    assert_eq!(add["refused_text"], sentence);
    assert_eq!(refused(app, add["command"].clone()).await, sentence);

    // One whose file is gone.
    let file = bench.root.path().join("up.gpx");
    std::fs::write(&file, GPX).unwrap();
    send(app, json!({"import_file": {"path": file}})).await;
    let course = app.library().latest().courses[0].id;
    let info = app.store().read(|reader| reader.get(course)).unwrap();
    std::fs::remove_file(app.store().data_dir().courses().join(info.data.file)).unwrap();
    go_to(app, None::<&str>, &course.to_string()).await;
    let gone = race(app);
    let told = gone.problem_text.unwrap();
    assert_eq!(told, "The file of this route cannot be read.");
    // The same everywhere, and once; the cause is for the log.
    let route = app.chosen_route().latest().route.clone().unwrap();
    assert_eq!(route.problem_text.as_ref(), Some(&told));
    let preparation = app.preparation().latest();
    let said = preparation.missing.iter().filter(|why| **why == told);
    assert_eq!(said.count(), 1);
    let start = preparation.start_offer.clone().unwrap();
    assert!(start.refused_text.unwrap().contains(&told));
    assert_eq!(
        (gone.figures.len(), gone.marks.len(), gone.length_m),
        (0, 0, None)
    );
    assert_eq!((&gone.laps, gone.is_loop), (&None, false));
    assert!(
        gone.bots
            .iter()
            .flat_map(|bot| &bot.attacks)
            .all(|a| a.at_m.is_none())
    );
    let reason = refused(app, json!({"set_race_laps": {"laps": 9}})).await;
    assert_eq!(reason, told);
    assert_eq!((gone.attack_count, gone.attack_count_text), (None, None));
    // Level, temper and number are chosen all the same.
    send(app, json!({"choose_race_temper": {"temper": "lively"}})).await;
    send(app, json!({"set_race_bots": {"count": 12}})).await;
    let lively = race(app);
    assert!(lively.bots.iter().all(|bot| bot.attacks.is_empty()));
    // However often it is looked at, the log has the cause once for the road, and once for its
    // preview.
    let lines = logged.lock().unwrap().clone();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|line| line.contains("os error 2")));
    // By hand nothing is changed: it would keep attacks that nobody sees, or none at all.
    let by_hand =
        format!("Riders and attacks can only be changed on a road that can be read. {told}");
    let state = seen(app);
    let bot = &state["bots"][0];
    for offers in [&state["offers"], &bot["offers"], &bot["styles"]] {
        assert_eq!(offers[0]["refused_text"], by_hand);
    }
    assert_eq!(bot["mass_as_you"]["refused_text"], by_hand);
    let id = &bot["id"];
    for command in [
        json!({"edit_race_bot": {"bot_id": id, "change": {"mass_kg": 80}}}),
        json!({"remove_race_bot": {"bot_id": id}}),
        json!("add_race_bot"),
        json!({"add_race_attack": {"bot_id": id, "at_m": null}}),
    ] {
        assert_eq!(refused(app, command).await, by_hand);
    }
    assert_eq!(race(app), lively);
    assert_eq!(lively.figures, []);
    go_to(app, "round_hill", "main").await;
    let there = race(app);
    assert_eq!((laps(&there).value, there.problem_text), (3, None));
    assert_eq!((there.bots.len(), there.is_customized), (12, false));
    let attacks = there.bots.iter().flat_map(|bot| &bot.attacks);
    assert_eq!(attacks.count(), 4);
    app.close().await;
}

/// Figures for a tool have the limits of the profile, or the race would be refused for them in
/// words that are not true.
#[tokio::test]
async fn figures_that_nobody_has_are_not_taken() {
    let bench = ready().await;
    let app = &bench.app;
    let before = race(app);
    for (figures, sentence) in [
        (
            json!({"ftp_w": 40}),
            "ftp_w: must be from 50 to 600, not 40.",
        ),
        (json!({"ftp_w": -5}), "ftp_w: must not be -5."),
        (
            json!({"ftp_w": 700}),
            "ftp_w: must be from 50 to 600, not 700.",
        ),
        (
            json!({"weight_kg": 25.0}),
            "weight_kg: must be from 30 to 200, not 25.",
        ),
    ] {
        let command = json!({"override_ride": {"overrides": figures}});
        assert_eq!(refused(app, command).await, sentence);
        assert_eq!(race(app).bots, before.bots);
    }
    let figures = json!({"ftp_w": 300, "weight_kg": 75.0});
    send(app, json!({"override_ride": {"overrides": figures}})).await;
    assert_eq!(race(app).bots[0].level.value_text, "105 % · 4.2 W/kg");
    assert_eq!(race(app).problem_text, None);
    app.close().await;
}

#[tokio::test]
async fn the_time_belongs_to_the_race_it_was_worked_out_for() {
    let bench = ready().await;
    let app = &bench.app;
    let first = timed(app).await;
    // A refresh that changes nothing does not ask again.
    send(app, json!({"choose_power_source": {"source": "trainer"}})).await;
    assert_eq!(race(app), first);
    // The answer to the change already says that it is not known.
    send(app, json!({"set_race_laps": {"laps": 6}})).await;
    let changed = race(app);
    assert_eq!(changed.duration, None);
    assert_eq!(figure(&changed, "time"), (None, "estimating…".to_owned()));
    let longer = timed(app).await;
    assert!(longer.duration.unwrap().s > first.duration.as_ref().unwrap().s);
    // The same race takes the same time.
    send(app, json!({"set_race_laps": {"laps": 2}})).await;
    assert_eq!(timed(app).await, first);
    // Another ride has none of it.
    app.choose(RideChoice::Free).await.unwrap();
    assert_eq!(app.race_setup().latest().race, None);
    let nothing = refused(app, json!({"set_race_laps": {"laps": 3}})).await;
    assert_eq!(nothing, "No race is chosen.");
    app.close().await;
}

#[tokio::test]
async fn a_race_is_prepared_like_any_ride() {
    let bench = ready().await;
    bench.connect().await;
    let app = &bench.app;
    go_to(app, None::<&str>, "flat").await;
    let state = serde_json::to_value(app.preparation().latest()).unwrap();
    assert_eq!(state["ride"]["title"], "Race");
    assert_eq!(state["ride"]["page"], "race");
    assert_eq!(state["ride"]["ride_kind"], "course");
    assert_eq!(state["chosen_place"]["route_name"], "Flat road");
    assert_eq!(state["devices"].as_array().unwrap().len(), 3);
    assert_eq!(state["start_offer"]["label"], "Start the race");
    assert_eq!(state["start_offer"]["refused_text"], Value::Null);
    let way = offer(&state["ride_offers"], "Race");
    assert_eq!(way["refused_text"], Value::Null);
    assert_eq!(way["command"], json!({"choose": {"ride": "race"}}));
    app.close().await;
}

#[tokio::test]
async fn without_an_ftp_it_is_said_what_to_do() {
    let bench = with_worlds();
    let app = &bench.app;
    send(app, json!({"choose": {"ride": "race"}})).await;
    let race = race(app);
    let told = race.problem_text.unwrap();
    assert!(told.starts_with("Your FTP is not set."), "{told}");
    assert_eq!(race.bots[0].ftp_w, None);
    assert_eq!(race.bots[0].level.value_text, "105 %");
    assert_eq!(race.figures[2].text, "–");
    let missing = app.preparation().latest().missing.clone();
    assert!(missing.contains(&told), "{missing:?}");
    let remarks = app.preparation().latest().remarks.clone();
    assert!(remarks.iter().all(|remark| !remark.contains("FTP")));
    app.set_figure(ProfileValue::Ftp(210), None).await.unwrap();
    assert_eq!(self::race(app).problem_text, None);
    app.close().await;
}

#[tokio::test]
async fn without_a_weight_nothing_is_said_that_rests_on_one() {
    let bench = with_worlds();
    let app = &bench.app;
    app.set_figure(ProfileValue::Ftp(210), None).await.unwrap();
    send(app, json!({"choose": {"ride": "race"}})).await;
    let level = |race: &RaceSetup| race.bots[0].level.value_text.clone();
    assert_eq!(level(&race(app)), "105 %");
    assert_eq!(race(app).bots[0].ftp_w, Some(220.5));
    // His own is known.
    let id = id_of(app, "Anna");
    let light = json!({"edit_race_bot": {"bot_id": id, "change": {"mass_kg": 49}}});
    send(app, light).await;
    assert_eq!(level(&race(app)), "105 % · 4.5 W/kg");
    app.close().await;
}

#[tokio::test]
async fn the_last_race_is_there_the_next_time() {
    let bench = ready().await;
    let app = &bench.app;
    send(app, json!({"choose_race_level": {"level": "harder"}})).await;
    send(app, json!({"set_race_bots": {"count": 5}})).await;
    let before = race(app);
    press(app, &offer(&seen(app)["offers"], "Shuffle")).await;
    let shuffled = timed(app).await;
    let who = |race: &RaceSetup| -> Vec<_> {
        let bots = race.bots.iter();
        bots.map(|bot| (bot.name.clone(), bot.style)).collect()
    };
    assert_eq!(who(&shuffled), who(&before));
    assert_ne!(labels(&shuffled), labels(&before));
    app.close().await;

    let mut options = options(&bench.root, &bench.sim, clock(TODAY));
    options.worlds = Some(bench.root.path().join("worlds"));
    let again = App::attach(options).unwrap();
    assert_eq!(again.race_setup().latest().race, None);
    send(&again, json!({"choose": {"ride": "race"}})).await;
    go_to(&again, "round_hill", "main").await;
    assert_eq!(timed(&again).await, shuffled);
    again.close().await;
}

#[tokio::test]
async fn what_cannot_be_is_said_in_words_and_changes_nothing() {
    let bench = ready().await;
    let app = &bench.app;
    let before = race(app);
    let id = id_of(app, "Ben");
    let ben = |change: Value| json!({"edit_race_bot": {"bot_id": id, "change": change}});
    for (command, sentence) in [
        (
            json!({"set_race_laps": {"laps": 0}}),
            "A race has 1 to 20 laps, not 0.",
        ),
        (
            json!({"set_race_bots": {"count": 21}}),
            "There can be 1 to 20 riders, not 21.",
        ),
        (
            ben(json!({"level_percent": 20})),
            "The level is 30 to 200 % of your FTP, not 20.",
        ),
        (
            ben(json!({"mass_kg": 20})),
            "The weight is 30 to 200 kg, not 20.",
        ),
        (
            ben(json!({"name": "ANNA"})),
            "Somebody else is called ANNA already.",
        ),
        (
            ben(json!({"name": "\u{200b}\u{200d}"})),
            "A name needs something to be seen, and no control characters.",
        ),
        (
            ben(json!({"name": "An\u{200b}na"})),
            "Somebody else is called An\u{200b}na already.",
        ),
        (
            ben(json!({"name": "A\nB"})),
            "A name needs something to be seen, and no control characters.",
        ),
        (
            ben(json!({"name": " "})),
            "A name has 1 to 40 characters, not 0.",
        ),
        (
            json!({"add_race_attack": {"bot_id": "Nobody", "at_m": 500}}),
            "This rider is not there any more.",
        ),
        (
            json!({"move_race_attack": {"attack_id": "Ben/9", "at_m": 500}}),
            "This attack is not there any more.",
        ),
    ] {
        assert_eq!(refused(app, command).await, sentence);
        assert_eq!(race(app).bots, before.bots);
    }
    // The last rider stays, and there is no twenty-first.
    send(app, json!({"set_race_bots": {"count": 1}})).await;
    let alone = seen(app);
    assert_eq!(
        alone["about_text"],
        "Race against one rider at 98 % of your FTP, one planned attack"
    );
    let sentence = "Somebody has to be there to race against.";
    let remove = offer(&alone["bots"][0]["offers"], "Remove");
    assert_eq!(remove["refused_text"], sentence);
    assert_eq!(refused(app, remove["command"].clone()).await, sentence);
    send(app, json!({"set_race_bots": {"count": 20}})).await;
    let add = offer(&seen(app)["offers"], "Add a rider");
    assert_eq!(add["refused_text"], "There can be 20 riders at most.");
    assert_eq!(
        refused(app, add["command"].clone()).await,
        "There can be 20 riders at most."
    );
    app.close().await;
}

/// The neutral metres before the race: chosen like the rest of it, kept with it, and what they are on
/// each kind of road.
#[tokio::test]
async fn a_race_has_a_neutral_roll_out() {
    let bench = ready().await;
    let app = &bench.app;
    let labels = |setup: &Value| -> Vec<String> {
        let offers = setup["roll_out"]["lengths"].as_array().unwrap().iter();
        let label = |offer: &Value| offer["label"].as_str().unwrap().to_owned();
        offers.map(label).collect()
    };
    let setup = seen(app);
    assert_eq!(labels(&setup), ["None", "250 m", "500 m", "1 km", "2 km"]);
    assert_eq!(chosen(&setup["roll_out"]["lengths"]), ["500 m"]);
    // On a loop it lies before the line, and nothing about the race is another.
    let told = |setup: &Value| {
        let roll_out = &setup["roll_out"];
        let length_m = roll_out["length_m"].as_f64().unwrap().round();
        let start_m = roll_out["start_m"].as_f64().unwrap().round();
        let text = roll_out["length_text"].as_str().unwrap().to_owned();
        (length_m, start_m, text)
    };
    assert_eq!(told(&setup), (500.0, 0.0, "500 m".to_owned()));
    // The end of the lap goes down the hill.
    let about = "Before the race: 500 m behind the lead car, about 1 min. Time and distance count \
                 from the flag. It runs downhill (8 % at its steepest): the gear on the trainer is \
                 not learned there.";
    assert_eq!(setup["roll_out"]["about_text"], about);
    assert_eq!(setup["roll_out"]["is_told"], true);
    let with = timed(app).await;
    press(app, &offer(&setup["roll_out"]["lengths"], "None")).await;
    let without = seen(app);
    assert_eq!(told(&without), (0.0, 0.0, "None".to_owned()));
    let about = "The race begins from a standstill.";
    assert_eq!(without["roll_out"]["about_text"], about);
    assert_eq!(without["roll_out"]["is_told"], false);
    for same in ["bots", "marks", "length_m", "is_customized", "attack_count"] {
        assert_eq!(setup[same], without[same], "{same}");
    }
    // Its time is that from the flag on.
    let standing = timed(app).await;
    let later = standing.duration.unwrap().s - with.duration.unwrap().s;
    assert!((-60.0..=60.0).contains(&later), "{later}");

    // An imported route is ridden once: its first metres are the roll-out.
    send(app, json!({"set_race_roll_out": {"metres": 500}})).await;
    let path = bench.root.path().join("up.gpx");
    std::fs::write(&path, GPX).unwrap();
    send(app, json!({"import_file": {"path": path}})).await;
    let id = app.library().latest().courses[0].id.to_string();
    go_to(app, Value::Null, &id).await;
    let once = seen(app);
    assert_eq!(told(&once), (500.0, 500.0, "500 m".to_owned()));
    let about = "Before the race: the road's first 500 m behind the lead car, about 1 min. Time, \
                 distance and climbing count from the flag.";
    assert_eq!(once["roll_out"]["about_text"], about);
    let (distance, text) = figure(&race(app), "distance");
    let length = race(app).length_m.unwrap();
    assert!((length - distance.unwrap() - 500.0).abs() < 1e-6);
    assert_eq!(text, "2.5 km");
    assert_eq!(race(app).start_text.as_deref(), Some("0 km"));
    // At most a quarter of it, less the rows.
    send(app, json!({"set_race_roll_out": {"metres": 2000}})).await;
    let quarter = seen(app);
    assert_eq!(chosen(&quarter["roll_out"]["lengths"]), ["2 km"]);
    let (length_m, start_m, _) = told(&quarter);
    assert_eq!(length_m, start_m);
    assert!((735.0..755.0).contains(&length_m), "{length_m}");

    // An attack that was put there has no place while the field rolls out.
    send(app, json!({"set_race_roll_out": {"metres": 0}})).await;
    let anna = id_of(app, "Anna");
    let added = send(
        app,
        json!({"add_race_attack": {"bot_id": anna, "at_m": 300.0}}),
    )
    .await;
    assert!(matches!(added, Answer::PlacedAttack(_)), "{added:?}");
    send(app, json!({"set_race_roll_out": {"metres": 500}})).await;
    let bots = race(app).bots;
    let left_out = bots.iter().flat_map(|bot| &bot.attacks);
    let why: Vec<_> = left_out
        .filter_map(|attack| attack.problem_text.clone())
        .collect();
    let words = "The race begins only after the first 500 m: the attack is left out.";
    assert_eq!(why, [words]);

    // Only what is offered, and it is there the next time.
    let why = refused(app, json!({"set_race_roll_out": {"metres": 300}})).await;
    assert_eq!(
        why,
        "A neutral roll-out has none, 250, 500, 1000 or 2000 m, not 300."
    );
    send(app, json!({"set_race_roll_out": {"metres": 1000}})).await;
    send(app, json!({"choose": {"ride": "free"}})).await;
    send(app, json!({"choose": {"ride": "race"}})).await;
    assert_eq!(chosen(&seen(app)["roll_out"]["lengths"]), ["1 km"]);
    app.close().await;
}
