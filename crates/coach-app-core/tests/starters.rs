//! The workouts that come with the app: an empty library is given them, once in the life
//! of the data.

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
async fn a_library_with_a_workout_gets_none_and_is_not_asked_again() {
    let installation = Installation::new();
    // Filled by an app that had none to give.
    let app = installation.start(None);
    app.import("own.json", OWN.into()).await.unwrap();
    app.close().await;

    let app = installation.start(shipped());
    assert_eq!(names(&app), ["My own"]);
    delete(&app, "My own").await;
    app.close().await;

    let app = installation.start(shipped());
    assert_eq!(names(&app), Vec::<String>::new());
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

/// The demo starts from nothing: it has the starters beside what its plan brings.
#[tokio::test(start_paused = true)]
async fn the_demo_has_them_beside_the_plans_workouts() {
    let installation = Installation::new();
    let app = installation.start(shipped());
    app.fill_with_demo().await.unwrap();
    let library = app.library().latest();
    let of = |group: &str| {
        let cards = library.workouts.iter();
        cards.filter(|card| card.group_text == group).count()
    };
    assert_eq!(of("Starter workouts"), 6);
    assert_eq!(of("Ronde van Vlaanderen 160 km"), 13);
    assert_eq!(library.workouts.len(), 19);
}
