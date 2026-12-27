//! A ride made ready for Strava: the file, the words, and what the rider says of it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_core::model::settings::SettingValue;
use coach_core::model::{EntityLink, Id, Ride};
use common::{Bench, TODAY, clock, make_worlds, open};
use serde_json::{Value, json};

/// Two efforts of 40 s.
const WORKOUT: &str = r#"<workout_file><name>Two short ones</name><workout>
    <SteadyState Duration="20" Power="0.5"/>
    <IntervalsT Repeat="2" OnDuration="40" OffDuration="20" OnPower="0.9" OffPower="0.5"/>
    <SteadyState Duration="600" Power="0.5"/></workout></workout_file>"#;
const GPX: &str = r#"<gpx version="1.1"><trk><name>Up / down: a test</name><trkseg>
    <trkpt lat="50.8000" lon="3.6000"><ele>20</ele></trkpt>
    <trkpt lat="50.8200" lon="3.6000"><ele>90</ele></trkpt></trkseg></trk></gpx>"#;

async fn ready() -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        let downloads = root.path().join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        options.downloads = Some(downloads);
    });
    bench.set_rider(200).await;
    bench.connect().await;
    send(&bench, &json!({"choose": {"ride": "free"}}))
        .await
        .unwrap();
    bench
}

async fn send(bench: &Bench, command: &Value) -> Result<(), String> {
    let command: Command =
        serde_json::from_value(command.clone()).map_err(|error| error.to_string())?;
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

/// Rides what is chosen, and saves it.
async fn ride(bench: &Bench, seconds: u64) -> Id<Ride> {
    send(bench, &json!({"start_ride": null})).await.unwrap();
    bench.ride_for(Duration::from_secs(seconds)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

/// An area as the interface has it.
fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).expect("there is no such area");
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn post(bench: &Bench) -> Value {
    area(bench, "strava_post")["post"].clone()
}

fn review(bench: &Bench) -> Value {
    area(bench, "ride_review")["ride"].clone()
}

fn offer(offers: &Value, action: &str) -> Value {
    let offers = offers.as_array().unwrap().iter();
    let mut offers = offers.filter(|offer| offer["action"] == action);
    offers.next().cloned().unwrap_or_default()
}

async fn press(bench: &Bench, offers: &Value, action: &str) {
    let command = offer(offers, action)["command"].clone();
    send(bench, &command).await.unwrap();
}

fn downloads(bench: &Bench) -> Vec<String> {
    let folder = std::fs::read_dir(bench.root.path().join("Downloads")).unwrap();
    let names = folder.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

/// Of the file: how the ride is called, and the places in it, in degrees.
fn read(file: &str) -> (String, Vec<(f64, f64)>) {
    use rustyfit::profile::mesgdef::{Record, Session};
    use rustyfit::profile::typedef::{MesgNum, SubSport};
    let bytes = std::fs::read(file).unwrap();
    for name in ["Coach", "coach", "COACH"] {
        assert!(
            !bytes
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        );
    }
    let mut rest = &*bytes;
    let fit = rustyfit::Decoder::new().decode(&mut rest).unwrap().unwrap();
    let mut kind = String::new();
    let mut places = Vec::new();
    for message in &fit.messages {
        if message.num == MesgNum::SESSION {
            kind = match Session::from(message).sub_sport {
                SubSport::VIRTUAL_ACTIVITY => "virtual".to_owned(),
                SubSport::INDOOR_CYCLING => "indoor".to_owned(),
                other => format!("{other:?}"),
            };
        } else if message.num == MesgNum::RECORD {
            let record = Record::from(message);
            let degrees = |value: i32| f64::from(value) * 180.0 / f64::from(1_u32 << 31);
            if record.position_lat != i32::MAX {
                places.push((degrees(record.position_lat), degrees(record.position_long)));
            }
        }
    }
    (kind, places)
}

#[tokio::test(start_paused = true)]
async fn a_ride_in_a_world_is_made_ready_and_nothing_is_said_of_it_before() {
    let bench = ready().await;
    let app = &bench.app;
    app.import("two.zwo", WORKOUT.into()).await.unwrap();
    let workout = app.library().latest().workouts[0].id;
    send(&bench, &json!({"choose": {"ride": {"workout": workout}}}))
        .await
        .unwrap();
    send(
        &bench,
        &json!({"choose_place": {"place": {"world": "round_hill"}}}),
    )
    .await
    .unwrap();
    let id = ride(&bench, 150).await;

    // It is asked, once the ride is saved, and no is chosen already.
    let question = review(&bench)["publication_question"].clone();
    assert_eq!(question["text"], "Publish to Strava?");
    assert_eq!(question["offers"][0]["label"], "Do not publish");
    assert_eq!(question["offers"][0]["is_chosen"], true);
    assert_eq!(question["offers"][1]["label"], "Prepare for Strava");
    assert_eq!(question["offers"][1]["is_chosen"], false);
    assert_eq!(post(&bench), Value::Null);
    assert_eq!(downloads(&bench), [""; 0]);

    press(&bench, &question["offers"], "publish").await;
    let made = post(&bench);
    assert_eq!(made["ride_id"], json!(id));
    assert_eq!(made["title"], "The Round Hill · Two short ones");
    let text = made["description"].as_str().unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "Indoor ride at Muziekberg, Flemish Ardennes");
    assert!(
        lines[1].starts_with("2:3") && lines[1].contains(" km · "),
        "{text}"
    );
    assert!(lines[1].ends_with(" m climbed"), "{text}");
    assert_eq!(
        lines[2],
        "Workout: 2 × 40 s at 180 W with 20 s easy between"
    );
    assert!(
        lines[3].starts_with("Average ") && lines[3].contains(" W, normalized "),
        "{text}"
    );
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(made["upload_url"], "https://www.strava.com/upload/select");

    let name = "2026-12-22 The Round Hill.fit";
    assert_eq!(
        (downloads(&bench), &made["file_name"]),
        (vec![name.to_owned()], &json!(name))
    );
    let path = made["file_path"].as_str().unwrap();
    assert_eq!(
        PathBuf::from(path),
        bench.root.path().join("Downloads").join(name)
    );
    let (kind, places) = read(path);
    assert_eq!(kind, "virtual");
    assert!(places.len() > 140, "{}", places.len());
    // The start of the lap lies at the anchor. It goes down on the plan: to the south.
    let (lat, lon) = places[0];
    assert!(
        (lat - 50.766).abs() < 3e-4 && (lon - 3.644).abs() < 3e-4,
        "{lat} {lon}"
    );
    assert!(places[20].0 < places[0].0 - 5e-5, "{:?}", &places[..21]);
    // It is drawn as he rode it: a little over half a lap of the hill.
    let preview = &made["preview"];
    let ridden = preview["length_m"].as_f64().unwrap();
    assert!((400.0..942.0).contains(&ridden), "{ridden}");
    assert_eq!(preview["figures"][0]["name"], "distance");
    assert!(!preview["bands"].as_array().unwrap().is_empty());
    assert_eq!(preview["slices"].as_array().unwrap().len(), 200);
    assert!(preview["map"].as_array().unwrap().len() > 50);
    let named = |preview: &Value| -> Vec<String> {
        let all = preview["landmarks"].as_array().unwrap().iter();
        all.map(|one| {
            format!(
                "{} {}",
                one["name"].as_str().unwrap(),
                one["at_text"].as_str().unwrap()
            )
        })
        .collect()
    };
    let expected: &[&str] = if ridden >= 470.0 {
        &["The top 470 m"]
    } else {
        &[]
    };
    assert_eq!(named(preview), expected);
    // Strava has a map of its own.
    assert_eq!(
        (&preview["backdrop"], &preview["track"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&made["map"], &made["altitudes_m"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(made["notes"].as_array().unwrap().len(), 2);

    // Nothing waits to be sent, and nobody has said that it is there.
    let entity = EntityLink::Ride(id);
    let state = app
        .store()
        .read(|reader| reader.sync_state("Strava", entity))
        .unwrap();
    assert!(state.is_none());
    assert_eq!(review(&bench)["publication_state"], "open");
    assert_eq!(offer(&made["offers"], "keep_here")["is_chosen"], true);

    // Once more, the same file: not another beside it.
    send(&bench, &json!({"prepare_strava_post": {"ride_id": id}}))
        .await
        .unwrap();
    assert_eq!(downloads(&bench), [name]);

    press(&bench, &made["offers"], "yes").await;
    assert_eq!(review(&bench)["publication_state"], "published");
    assert_eq!(review(&bench)["publication_text"], "Published to Strava");
    assert_eq!(offer(&post(&bench)["offers"], "yes")["is_chosen"], true);
    assert_eq!(review(&bench)["publication_question"], Value::Null);
    let state = app
        .store()
        .read(|reader| reader.sync_state("Strava", entity))
        .unwrap();
    assert!(state.unwrap().data.pending.is_none());
    // A slip of the finger is taken back.
    press(&bench, &post(&bench)["offers"], "keep_here").await;
    assert_eq!(review(&bench)["publication_state"], "declined");
    send(&bench, &json!({"close_strava_post": null}))
        .await
        .unwrap();
    assert_eq!(post(&bench), Value::Null);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn it_is_asked_after_the_ride_and_not_again() {
    let bench = ready().await;
    let id = ride(&bench, 30).await;
    assert_eq!(
        review(&bench)["publication_question"]["text"],
        "Publish to Strava?"
    );
    // He goes on without a word.
    bench.app.close_ride().await.unwrap();
    bench.app.open_ride(id).await.unwrap();
    assert_eq!(review(&bench)["publication_question"], Value::Null);
    assert_eq!(review(&bench)["publication_state"], "open");
    // He can still do it.
    assert_eq!(
        offer(&review(&bench)["offers"], "publish")["label"],
        "Prepare for Strava"
    );
    // Said no at once, it is gone at once.
    let next = ride(&bench, 30).await;
    press(
        &bench,
        &review(&bench)["publication_question"]["offers"],
        "keep_here",
    )
    .await;
    assert_eq!(review(&bench)["id"], json!(next));
    assert_eq!(review(&bench)["publication_question"], Value::Null);
    assert_eq!(review(&bench)["publication_state"], "declined");
    // Nor if he does not want to be asked. There is no "always": he does the last step.
    let setting = |value: &str| SettingValue::Text(value.to_owned());
    assert!(
        bench
            .app
            .set_setting("strava.publish", setting("always"))
            .await
            .is_err()
    );
    bench
        .app
        .set_setting("strava.publish", setting("never"))
        .await
        .unwrap();
    ride(&bench, 30).await;
    assert_eq!(review(&bench)["publication_question"], Value::Null);
    assert!(offer(&review(&bench)["offers"], "publish").is_object());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn where_no_place_can_be_given_there_is_no_map_and_that_is_said() {
    let bench = ready().await;
    let app = &bench.app;
    let prepare = async |id: Id<Ride>| {
        send(&bench, &json!({"prepare_strava_post": {"ride_id": id}}))
            .await
            .unwrap();
        let made = post(&bench);
        let (kind, places) = read(made["file_path"].as_str().unwrap());
        assert_eq!((&*kind, places.len()), ("indoor", 0));
        if !made["preview"].is_null() {
            assert_eq!(made["preview"]["map"], json!([]));
        }
        made
    };
    // A world without an anchor.
    send(
        &bench,
        &json!({"choose_place": {"place": {"world": "climb"}}}),
    )
    .await
    .unwrap();
    let made = prepare(ride(&bench, 40).await).await;
    assert_eq!(made["title"], "The Climb");
    assert!(
        made["description"]
            .as_str()
            .unwrap()
            .starts_with("Indoor ride\n"),
        "{made}"
    );
    let note = made["notes"][0].as_str().unwrap();
    assert!(
        note.contains("no place on Earth") && note.contains("no map"),
        "{note}"
    );
    // Its heights are in the file.
    assert_eq!(made["preview"]["slices"].as_array().unwrap().len(), 200);

    // A road that exists: not before it is known what Strava makes of such a ride.
    app.import("up.gpx", GPX.into()).await.unwrap();
    let course = app.library().latest().courses[0].id;
    send(
        &bench,
        &json!({"choose_place": {"place": {"course": {"library": course}}}}),
    )
    .await
    .unwrap();
    let id = ride(&bench, 40).await;
    let made = prepare(id).await;
    // A name is no path.
    assert_eq!(made["title"], "Up / down: a test");
    assert_eq!(made["file_name"], "2026-12-22 Up down a test.fit");
    assert!(
        made["notes"][0].as_str().unwrap().contains("real road"),
        "{made}"
    );
    // The file for intervals.icu has them.
    let own = app.fit_file(id).await.unwrap();
    let (kind, places) = read(own.to_str().unwrap());
    assert!(
        kind == "virtual" && places.len() > 30,
        "{kind} {}",
        places.len()
    );

    // No road at all.
    send(&bench, &json!({"choose_place": {"place": "numbers"}}))
        .await
        .unwrap();
    let id = ride(&bench, 40).await;
    let made = prepare(id).await;
    assert_eq!(made["title"], "Indoor ride");
    assert_eq!(made["preview"], Value::Null);
    assert!(
        !made["description"].as_str().unwrap().contains("climbed"),
        "{made}"
    );
    // His name for the ride.
    let title = json!({"annotate_ride": {"id": id, "annotation": {"title": "Legs open"}}});
    send(&bench, &title).await.unwrap();
    assert_eq!(prepare(id).await["title"], "Legs open");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn his_own_files_are_left_alone() {
    let bench = ready().await;
    send(
        &bench,
        &json!({"choose_place": {"place": {"world": "round_hill"}}}),
    )
    .await
    .unwrap();
    let folder = bench.root.path().join("Downloads");
    let name = "2026-12-22 The Round Hill.fit";
    std::fs::write(folder.join(name), "something of his").unwrap();
    let id = ride(&bench, 30).await;
    let prepare = json!({"prepare_strava_post": {"ride_id": id}});
    send(&bench, &prepare).await.unwrap();
    assert_eq!(
        post(&bench)["file_name"],
        "2026-12-22 The Round Hill (2).fit"
    );
    assert_eq!(
        std::fs::read(folder.join(name)).unwrap(),
        b"something of his"
    );
    // The ride is deleted: the post goes, and what is in his folder stays.
    bench.app.delete_ride(id).await.unwrap();
    assert_eq!(post(&bench), Value::Null);
    assert_eq!(downloads(&bench).len(), 2);
    assert!(send(&bench, &prepare).await.is_err());
    // The folder has gone: that is said, and nothing is shown as ready.
    let id = ride(&bench, 30).await;
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, "a file").unwrap();
    let prepare = json!({"prepare_strava_post": {"ride_id": id}});
    let why = send(&bench, &prepare).await.unwrap_err();
    assert!(why.contains("Downloads"), "{why}");
    assert_eq!(post(&bench), Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn carried_on_after_a_crash_it_is_still_somewhere() {
    let bench = ready().await;
    send(
        &bench,
        &json!({"choose_place": {"place": {"world": "round_hill"}}}),
    )
    .await
    .unwrap();
    send(&bench, &json!({"start_ride": null})).await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    let root = bench.crashed();
    // Without a folder for downloads, there is one with the data.
    let mut options = common::options(&root, &bench.sim, clock(TODAY.tomorrow().unwrap()));
    options.worlds = Some(root.path().join("worlds"));
    let app = coach_app_core::App::attach(options).unwrap();
    let directory = app.launched().latest().unfinished[0].directory.clone();
    let saved = app
        .dispatch(Command::SaveUnfinished { directory })
        .await
        .unwrap();
    let id = serde_json::to_value(&saved).unwrap()["ride"].clone();
    let id = if id.is_null() {
        json!(app.rides_between(TODAY, TODAY).await.unwrap()[0].id)
    } else {
        id
    };
    let bench = Bench {
        app,
        sim: bench.sim.clone(),
        root,
    };
    send(&bench, &json!({"prepare_strava_post": {"ride_id": id}}))
        .await
        .unwrap();
    let made = post(&bench);
    let path = made["file_path"].as_str().unwrap();
    assert!(
        path.starts_with(bench.root.path().join("data").to_str().unwrap()),
        "{path}"
    );
    let (kind, places) = read(path);
    assert!(
        kind == "virtual" && places.len() > 30,
        "{kind} {}",
        places.len()
    );
    bench.app.close().await;
    // Its world is not there any more.
    let app = open(&bench.root, &bench.sim, clock(TODAY.tomorrow().unwrap()));
    let bench = Bench { app, ..bench };
    send(&bench, &json!({"prepare_strava_post": {"ride_id": id}}))
        .await
        .unwrap();
    let made = post(&bench);
    assert_eq!(
        (&made["title"], &made["preview"]["map"]),
        (&json!("Indoor ride"), &json!([]))
    );
    assert!(
        made["notes"][0]
            .as_str()
            .unwrap()
            .contains("not here any more"),
        "{made}"
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_words_claim_no_more_than_was_ridden_and_only_of_his_own_rides() {
    let bench = ready().await;
    bench.app.import("two.zwo", WORKOUT.into()).await.unwrap();
    let workout = bench.app.library().latest().workouts[0].id;
    let choose = json!({"choose": {"ride": {"workout": workout}}});
    send(&bench, &choose).await.unwrap();
    let place = json!({"choose_place": {"place": {"world": "round_hill"}}});
    send(&bench, &place).await.unwrap();
    let id = ride(&bench, 70).await;
    let prepare = |id: &Value| json!({"prepare_strava_post": {"ride_id": id}});
    send(&bench, &prepare(&json!(id))).await.unwrap();
    let made = post(&bench);
    let text = made["description"].as_str().unwrap();
    assert!(
        text.contains("easy between (1 of 2 efforts done)\n"),
        "{text}"
    );

    // Its file, taken in by another copy of the app, is a ride from elsewhere.
    let bytes = std::fs::read(made["file_path"].as_str().unwrap()).unwrap();
    let other = ready().await;
    other.app.import("ride.fit", bytes).await.unwrap();
    let id = json!(other.app.rides_between(TODAY, TODAY).await.unwrap()[0].id);
    send(&other, &json!({"open_ride": {"id": id}}))
        .await
        .unwrap();
    assert_eq!(review(&other)["publication_state"], "not_available");
    assert_eq!(offer(&review(&other)["offers"], "publish"), Value::Null);
    let why = send(&other, &prepare(&id)).await.unwrap_err();
    assert!(why.contains("recorded elsewhere"), "{why}");
    assert_eq!(downloads(&other), [""; 0]);
    other.app.close().await;
    bench.app.close().await;
}

#[tokio::test]
async fn an_anchor_that_is_no_place_costs_the_place_and_not_the_world() {
    let bench = ready().await;
    let file = bench.root.path().join("worlds/round_hill/world.json");
    let good = std::fs::read_to_string(&file).unwrap();
    let worlds = async || {
        bench.app.reload_worlds().await.unwrap();
        area(&bench, "worlds")
    };
    let hill = |worlds: &Value| {
        let mut all = worlds["worlds"].as_array().unwrap().iter();
        all.find(|world| world["id"] == "round_hill").unwrap()["place_text"].clone()
    };
    let problems = worlds().await["problems"].as_array().unwrap().len();
    for wrong in [r#""lat": 150.766"#, r#""lat": "north""#] {
        std::fs::write(&file, good.replace(r#""lat": 50.766"#, wrong)).unwrap();
        let now = worlds().await;
        assert_eq!(hill(&now), Value::Null);
        let all = now["problems"].as_array().unwrap();
        assert_eq!(all.len(), problems + 1, "{all:?}");
        let told = |one: &Value| one.as_str().unwrap().contains("a place that is none");
        assert!(all.iter().any(told), "{all:?}");
    }
    std::fs::write(&file, good).unwrap();
    assert_eq!(hill(&worlds().await), "Muziekberg, Flemish Ardennes");
    bench.app.close().await;
}

/// How often a place of the Round Hill is come to in `ridden` metres of a recording, the first
/// time `first` metres into it. Not the place's metres along the road: the recording begins
/// a little way down that.
fn times_reached(first: f64, ridden: f64) -> usize {
    ((ridden - first) / 942.0).floor() as usize + 1
}

#[tokio::test(start_paused = true)]
async fn the_places_of_every_lap_are_named() {
    let bench = ready().await;
    let place = json!({"choose_place": {"place": {"world": "round_hill"}}});
    send(&bench, &place).await.unwrap();
    // Some 700 m a minute.
    let id = ride(&bench, 330).await;
    let prepare = json!({"prepare_strava_post": {"ride_id": id}});
    send(&bench, &prepare).await.unwrap();
    let preview = post(&bench)["preview"].clone();
    let ridden = preview["length_m"].as_f64().unwrap();
    let landmarks = preview["landmarks"].as_array().unwrap();
    let first = landmarks[0]["at_m"].as_f64().unwrap();
    let laps = times_reached(first, ridden);
    assert!(laps >= 2, "{ridden}");
    assert_eq!(landmarks.len(), laps, "{ridden}: {landmarks:?}");
    let at = landmarks[1]["at_m"].as_f64().unwrap();
    // A lap apart, and counted from where the recording begins: the end of its first second.
    assert!((465.0..470.0).contains(&first), "{first}");
    assert!((at - first - 942.0).abs() < 0.1, "{at}");
    // The hill is coloured in each of them.
    let bands = preview["bands"].as_array().unwrap();
    let after = |share: f64| {
        bands
            .iter()
            .any(|band| band["from"].as_f64().unwrap() > share)
    };
    assert!(after(942.0 / ridden), "{bands:?}");
    bench.app.close().await;
}

/// The length ridden ends a hair before or after the third coming to a place: the case in which
/// counting from the start of the road, not of the recording, gives one too few.
#[tokio::test(start_paused = true)]
async fn a_place_at_the_edge_of_what_was_ridden_is_named_if_he_came_to_it() {
    let bench = ready().await;
    let place = json!({"choose_place": {"place": {"world": "round_hill"}}});
    send(&bench, &place).await.unwrap();
    let id = ride(&bench, 330).await;
    let prepare = json!({"prepare_strava_post": {"ride_id": id}});
    let file = bench.root.path().join("worlds/round_hill/world.json");
    let good = std::fs::read_to_string(&file).unwrap();
    // The same ride made ready with the top `at_m` along the road: its length and its marks.
    let with_top_at = async |at_m: f64| {
        let moved = good.replace(r#""at_m": 470"#, &format!(r#""at_m": {at_m}"#));
        assert_ne!(moved, good);
        std::fs::write(&file, moved).unwrap();
        bench.app.reload_worlds().await.unwrap();
        send(&bench, &prepare).await.unwrap();
        let preview = post(&bench)["preview"].clone();
        let marks = preview["landmarks"].as_array().unwrap().iter();
        let marks: Vec<f64> = marks.map(|mark| mark["at_m"].as_f64().unwrap()).collect();
        (preview["length_m"].as_f64().unwrap(), marks)
    };
    let (ridden, marks) = with_top_at(469.0).await;
    // How far down the road the recording begins.
    let begins = 469.0 - marks[0];
    assert!(begins > 0.5, "{begins}");
    // The place along the road that the recording ends at, two laps on.
    let end = ridden + begins - 2.0 * 942.0;
    for (at_m, times) in [(end - begins / 2.0, 3), (end + begins / 2.0, 2)] {
        let (ridden, marks) = with_top_at(at_m).await;
        assert_eq!(marks.len(), times, "{at_m} {ridden}: {marks:?}");
        assert_eq!(
            times_reached(marks[0], ridden),
            times,
            "{at_m} {ridden}: {marks:?}"
        );
    }
    bench.app.close().await;
}
