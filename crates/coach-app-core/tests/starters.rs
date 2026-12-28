//! The workouts that come with the app: the library is given them once in the life of the
//! data, but for those whose name it has already.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use coach_app_core::{App, Options};
use coach_core::model::Source;
use coach_core::workout::Workout;
use coach_devices::transport::sim::SimTransport;
use common::{TODAY, clock};
use tempfile::TempDir;

const SHIPPED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/workouts");

const NAMES: [&str; 6] = [
    "Recovery spin",
    "Endurance, 1 h",
    "Endurance with tempo",
    "Sweet spot 3 × 10",
    "Threshold 2 × 15",
    "VO2 max 5 × 3",
];

const OWN: &str = r#"{"format": "coach-workout", "version": 1, "name": "My own",
    "steps": [{"duration_s": 600, "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]}"#;

/// A data directory of its own, opened as often as a test likes.
struct Installation {
    root: TempDir,
    said: Arc<Mutex<Vec<String>>>,
}

impl Installation {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
            said: Arc::default(),
        }
    }

    /// Starts the app on it, with the starter workouts in this folder.
    fn start(&self, starters: Option<&Path>) -> App {
        let said = Arc::clone(&self.said);
        let options = common::options(&self.root, &SimTransport::new(3), clock(TODAY));
        App::attach(Options {
            starters: starters.map(PathBuf::from),
            log: Arc::new(move |line| said.lock().unwrap().push(line.to_owned())),
            ..options
        })
        .unwrap()
    }

    fn said(&self) -> String {
        self.said.lock().unwrap().join("\n")
    }
}

fn shipped() -> Option<&'static Path> {
    Some(Path::new(SHIPPED))
}

fn names(app: &App) -> Vec<String> {
    let library = app.library().latest();
    library.workouts.iter().map(|w| w.name.clone()).collect()
}

async fn delete(app: &App, name: &str) {
    let library = app.library().latest();
    let card = library.workouts.iter().find(|w| w.name == name).unwrap();
    app.delete_workout(card.id).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_new_installation_gets_the_six_once() {
    let installation = Installation::new();
    for _ in 0..2 {
        let app = installation.start(shipped());
        assert_eq!(names(&app), NAMES);
        for card in app.library().latest().workouts.iter() {
            assert_eq!(card.group_text, "Starter workouts");
            assert_eq!(card.source, Source::App);
            assert_eq!(card.plan, None);
        }
        app.close().await;
    }
    assert_eq!(installation.said(), "");
}

#[tokio::test(start_paused = true)]
async fn a_deleted_one_does_not_come_back() {
    let installation = Installation::new();
    let app = installation.start(shipped());
    delete(&app, "Recovery spin").await;
    app.close().await;

    let app = installation.start(shipped());
    assert_eq!(names(&app), NAMES[1..]);
    // Nor do they all, into a library that he has emptied.
    for name in &NAMES[1..] {
        delete(&app, name).await;
    }
    app.close().await;
    let app = installation.start(shipped());
    assert_eq!(names(&app), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_library_with_workouts_gets_the_six_beside_them_once() {
    let installation = Installation::new();
    // Filled by an app that had none to give.
    let app = installation.start(None);
    app.import("own.json", OWN.into()).await.unwrap();
    app.close().await;

    for _ in 0..2 {
        let app = installation.start(shipped());
        assert_eq!(names(&app)[0], "My own");
        assert_eq!(names(&app)[1..], NAMES);
        app.close().await;
    }
    let app = installation.start(shipped());
    delete(&app, "Recovery spin").await;
    app.close().await;

    let app = installation.start(shipped());
    assert_eq!(names(&app)[1..], NAMES[1..]);
}

#[tokio::test(start_paused = true)]
async fn a_starter_whose_name_is_taken_is_left_out() {
    let installation = Installation::new();
    let app = installation.start(None);
    let own = OWN.replace("My own", NAMES[2]);
    app.import("own.json", own.into()).await.unwrap();
    let before = app.library().latest().workouts[0].clone();
    app.close().await;

    let app = installation.start(shipped());
    let library = app.library().latest();
    let added: Vec<_> = [NAMES[0], NAMES[1], NAMES[3], NAMES[4], NAMES[5]].into();
    assert_eq!(names(&app)[1..], added);
    let after = &library.workouts[0];
    assert_eq!(
        (after.id, after.revision, after.source, &after.preview),
        (before.id, before.revision, before.source, &before.preview)
    );
    assert_eq!((&*after.name, &*after.group_text), (NAMES[2], "Your own"));
    delete(&app, NAMES[2]).await;
    app.close().await;

    // The one that was left out does not come later.
    let app = installation.start(shipped());
    assert_eq!(names(&app), added);
}

#[tokio::test(start_paused = true)]
async fn what_the_rider_adds_is_listed_before_them() {
    let installation = Installation::new();
    let app = installation.start(shipped());
    app.import("own.json", OWN.into()).await.unwrap();
    let library = app.library().latest();
    assert_eq!(library.workouts[0].name, "My own");
    assert_eq!(library.workouts[0].group_text, "Your own");
    assert_eq!(names(&app)[1..], NAMES);
}

#[tokio::test(start_paused = true)]
async fn without_the_files_the_app_runs_and_they_come_when_the_files_do() {
    let nowhere = tempfile::tempdir().unwrap();
    let broken = tempfile::tempdir().unwrap();
    let good = Workout::from_json(OWN).unwrap().to_json();
    std::fs::write(broken.path().join("1.json"), good).unwrap();
    std::fs::write(broken.path().join("2.json"), "{").unwrap();
    let missing = nowhere.path().join("workouts");
    for (folder, why) in [
        (None, "no folder of them came with the app"),
        (Some(missing.as_path()), "workouts: "),
        (Some(nowhere.path()), "holds no workout"),
        (Some(broken.path()), "2.json: "),
    ] {
        let installation = Installation::new();
        let app = installation.start(folder);
        assert_eq!(names(&app), Vec::<String>::new(), "{why}");
        let said = installation.said();
        assert!(
            said.contains("no starter workouts: ") && said.contains(why),
            "{said}"
        );
        app.close().await;

        let app = installation.start(shipped());
        assert_eq!(names(&app), NAMES, "after: {why}");
    }
}

/// The demo is filled, and then the app first starts on it (`./coach --demo`): four of
/// the starters have the name of one of the plan's workouts.
#[tokio::test(start_paused = true)]
async fn the_demo_has_only_those_that_its_plan_does_not_bring() {
    let installation = Installation::new();
    let app = installation.start(None);
    app.fill_with_demo().await.unwrap();
    app.close().await;

    let app = installation.start(shipped());
    let library = app.library().latest();
    let starters: Vec<_> = library
        .workouts
        .iter()
        .filter(|card| card.group_text == "Starter workouts")
        .map(|card| card.name.as_str())
        .collect();
    assert_eq!(starters, [NAMES[1], NAMES[5]]);
    assert_eq!(library.workouts.len(), 13 + 2);
}
