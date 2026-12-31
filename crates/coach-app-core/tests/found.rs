//! The folder that is watched for routes: what comes there is offered, never taken in by
//! itself.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_core::model::settings::SettingValue;
use common::{Bench, TODAY, clock, open};
use serde_json::{Value, json};

/// Climbs so many metres over some two kilometres.
fn gpx(name: &str, climbs: u32) -> String {
    format!(
        r#"<gpx version="1.1"><trk><name>{name}</name><trkseg>
        <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt>
        <trkpt lat="50.82" lon="3.60"><ele>{}</ele></trkpt></trkseg></trk></gpx>"#,
        20 + climbs
    )
}

struct Folder(PathBuf);

impl Folder {
    fn of(bench: &Bench) -> Self {
        let folder = bench.root.path().join("Downloads");
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn put(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
}

async fn watch(bench: &Bench, folder: &str) {
    let folder = SettingValue::Text(folder.to_owned());
    bench
        .app
        .set_setting("routes.folder", folder)
        .await
        .unwrap();
}

fn found(bench: &Bench) -> Value {
    serde_json::to_value(bench.app.found_routes().latest()).unwrap()
}

fn names(found: &Value, list: &str) -> Vec<String> {
    let list = found[list].as_array().unwrap().iter();
    list.map(|one| one["name"].as_str().unwrap().to_owned())
        .collect()
}

/// A few looks later.
async fn later() {
    tokio::time::sleep(Duration::from_secs(16)).await;
}

fn offer(of: &Value, action: &str) -> Command {
    let offers = of["offers"].as_array().unwrap();
    let offer = offers
        .iter()
        .find(|offer| offer["action"] == action)
        .unwrap();
    serde_json::from_value(offer["command"].clone()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_new_route_is_offered_and_taken_in_only_when_he_says_so() {
    let bench = Bench::new();
    let app = &bench.app;
    let folder = Folder::of(&bench);
    folder.put("ride.gpx", &gpx("Nobody looks", 10));
    later().await;
    // Nothing is watched until he chooses a folder.
    assert_eq!(found(&bench)["folder_path"], Value::Null);
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    std::fs::remove_file(folder.0.join("ride.gpx")).unwrap();

    watch(&bench, folder.0.to_str().unwrap()).await;
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    folder.put("koppenberg.GPX", &gpx("Koppenberg", 60));
    // What is no route is none of the app's business.
    folder.put("holiday.jpg", "a picture");
    folder.put("letter.gpx.txt", &gpx("A letter", 5));
    std::fs::create_dir_all(folder.0.join("deeper.gpx")).unwrap();
    folder.put("deeper.gpx/inside.gpx", &gpx("Inside", 5));
    later().await;
    let there = found(&bench);
    assert_eq!(there["waiting_text"], "1 new route in your folder");
    assert_eq!(names(&there, "arrived"), ["Koppenberg"]);
    let route = &there["arrived"][0];
    assert_eq!(route["text"], "New route found: Koppenberg · 2.2 km · 60 m");
    assert_eq!(route["file_name"], "koppenberg.GPX");
    // Offered, and nothing more.
    assert!(app.library().latest().routes.is_empty());

    let answer = app.dispatch(offer(route, "import")).await.unwrap();
    assert!(matches!(answer, Answer::Imported(_)), "{answer:?}");
    assert_eq!(app.library().latest().routes[0].name, "Koppenberg");
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    // Taken out of the app again, it is not offered as if it were new.
    let id = app.library().latest().courses[0].id;
    app.delete_course(id).await.unwrap();
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    let path = folder.0.join("koppenberg.GPX").display().to_string();
    app.import_file(path).await.unwrap();
    // Nor is one that he took in by hand.
    folder.put("muur.gpx", &gpx("Muur", 70));
    let muur = folder.0.join("muur.gpx").display().to_string();
    app.import_file(muur).await.unwrap();
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    // The file is where it was, and the app has a copy of its own.
    std::fs::remove_file(folder.0.join("koppenberg.GPX")).unwrap();
    later().await;
    let course = coach_app_core::CourseChoice::Library(app.library().latest().courses[0].id);
    let ride = coach_app_core::prepare::RideChoice::Course(course);
    app.choose(ride).await.unwrap();
    assert!(app.preparation().latest().course.is_some());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_he_ignores_is_not_offered_again() {
    let bench = Bench::new();
    let folder = Folder::of(&bench);
    watch(&bench, folder.0.to_str().unwrap()).await;
    later().await;
    let text = gpx("Not for me", 30);
    folder.put("a.gpx", &text);
    later().await;
    let command = offer(&found(&bench)["arrived"][0], "ignore");
    bench.app.dispatch(command).await.unwrap();
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    // Not under another name either, nor by another run of the app.
    folder.put("a (1).gpx", &text);
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), [""; 0]);
    bench.app.close().await;
    let app = open(&bench.root, &bench.sim, clock(TODAY));
    let bench = Bench { app, ..bench };
    folder.put("b.gpx", &gpx("Another", 40));
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), ["Another"]);
    // Its file is another now: that is another route.
    folder.put("a.gpx", &gpx("Better", 35));
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), ["Another", "Better"]);
    assert_eq!(found(&bench)["waiting_text"], "2 new routes in your folder");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_was_there_when_he_chose_the_folder_is_one_list() {
    let bench = Bench::new();
    let folder = Folder::of(&bench);
    for (name, climbs) in [("One", 10), ("Two", 20), ("Three", 30)] {
        folder.put(&format!("{name}.gpx"), &gpx(name, climbs));
    }
    watch(&bench, folder.0.to_str().unwrap()).await;
    later().await;
    let there = found(&bench);
    assert_eq!(names(&there, "arrived"), [""; 0]);
    assert_eq!(names(&there, "there_already"), ["One", "Three", "Two"]);
    assert_eq!(there["waiting_text"], "3 routes in your folder");
    // One is taken, one comes, and the rest is put away at once.
    let two = &there["there_already"][2];
    bench.app.dispatch(offer(two, "import")).await.unwrap();
    folder.put("Four.gpx", &gpx("Four", 40));
    later().await;
    let there = found(&bench);
    assert_eq!(names(&there, "there_already"), ["One", "Three"]);
    assert_eq!(names(&there, "arrived"), ["Four"]);
    // What has come is what is told of, while there is any.
    assert_eq!(there["waiting_text"], "1 new route in your folder");
    // Another file under the name of one that was there has come since.
    folder.put("One.gpx", &gpx("One, longer", 15));
    later().await;
    let there = found(&bench);
    assert_eq!(names(&there, "there_already"), ["Three"]);
    assert_eq!(names(&there, "arrived"), ["Four", "One, longer"]);
    let put_away = there["put_away"]["command"].clone();
    let put_away = serde_json::from_value(put_away).unwrap();
    bench.app.dispatch(put_away).await.unwrap();
    let there = found(&bench);
    assert_eq!(names(&there, "there_already"), [""; 0]);
    assert_eq!(there["put_away"], Value::Null);
    assert_eq!(names(&there, "arrived"), ["Four", "One, longer"]);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_file_that_is_still_written_is_not_read_half() {
    let bench = Bench::new();
    let folder = Folder::of(&bench);
    watch(&bench, folder.0.to_str().unwrap()).await;
    later().await;
    // It grows with every look, and what is there would be a route already.
    let whole = gpx("Long", 90);
    for more in 0..5 {
        let half = format!("{}{}", gpx("Half", 5), " ".repeat(more));
        folder.put("long.gpx", &half);
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(names(&found(&bench), "arrived"), [""; 0], "{more}");
    }
    folder.put("long.gpx", &whole);
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), ["Long"]);
    // What is no route after all is not offered, and nobody is bothered with it.
    folder.put("broken.gpx", "<gpx><trk>");
    later().await;
    assert_eq!(names(&found(&bench), "arrived"), ["Long"]);
    assert_eq!(found(&bench)["problem_text"], Value::Null);
    assert!(bench.app.notices().latest().notices.is_empty());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_folder_that_vanishes_is_told_and_found_again() {
    let bench = Bench::new();
    let folder = Folder::of(&bench);
    folder.put("old.gpx", &gpx("Old", 10));
    watch(&bench, folder.0.to_str().unwrap()).await;
    later().await;
    let away = bench.root.path().join("elsewhere");
    std::fs::rename(&folder.0, &away).unwrap();
    later().await;
    let there = found(&bench);
    let why = there["problem_text"].as_str().unwrap();
    assert!(
        why.contains("Downloads") && why.contains("not there"),
        "{why}"
    );
    assert_eq!(names(&there, "there_already"), [""; 0]);
    assert!(bench.app.notices().latest().notices.is_empty());
    // Back again, what was new in it meanwhile is new, and the rest is not.
    std::fs::rename(&away, &folder.0).unwrap();
    folder.put("fresh.gpx", &gpx("Fresh", 20));
    later().await;
    let there = found(&bench);
    assert_eq!(there["problem_text"], Value::Null);
    assert_eq!(names(&there, "there_already"), ["Old"]);
    assert_eq!(names(&there, "arrived"), ["Fresh"]);
    // A file that has gone since cannot be taken in, and that is said.
    let command = offer(&there["arrived"][0], "import");
    folder.put("fresh.gpx", &gpx("Not what was offered", 500));
    let why = bench.app.dispatch(command.clone()).await.unwrap_err();
    assert!(why.to_string().contains("not there any more"), "{why}");
    std::fs::remove_file(folder.0.join("fresh.gpx")).unwrap();
    let why = bench.app.dispatch(command).await.unwrap_err().to_string();
    assert!(why.contains("not there any more"), "{why}");
    // Watched no more, there is nothing to tell.
    watch(&bench, "").await;
    later().await;
    let there = found(&bench);
    assert_eq!(there["folder_path"], json!(null));
    assert_eq!(names(&there, "there_already"), [""; 0]);
    bench.app.close().await;
}
