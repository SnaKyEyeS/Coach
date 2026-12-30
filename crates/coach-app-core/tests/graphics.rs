//! The graphics card of the interface, from the quality of the worlds to the files the
//! launcher reads; and the launcher itself, with a stand-in for the background program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use coach_app_core::App;
use coach_app_core::graphics::GraphicsKind;
use coach_app_core::prepare::RideChoice;
use coach_core::model::settings::SettingValue;

use common::{Bench, TODAY, clock, open};

async fn choose(app: &App, quality: &str) {
    app.set_setting("worlds.quality", SettingValue::Text(quality.to_owned()))
        .await
        .unwrap();
}

fn file(bench: &Bench, name: &str) -> Option<String> {
    let path = bench.root.path().join("data").join(name);
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// The quality drawn and the line under the setting.
fn shown(app: &App) -> (String, String) {
    let settings = app.settings().latest();
    let item = settings.items.iter().find(|i| i.key == "worlds.quality");
    (
        app.worlds().latest().quality.clone(),
        item.unwrap().help.clone(),
    )
}

async fn report(app: &App, number: u32, kind: GraphicsKind, is_at_start: bool) -> bool {
    let name = format!("{kind:?}");
    app.report_graphics(Some(number), name, kind, is_at_start)
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn high_is_asked_for_at_the_next_start_and_found_on_its_number() {
    let bench = Bench::new();
    let app = &bench.app;
    assert!(!report(app, 0, GraphicsKind::Integrated, true).await);
    assert_eq!(shown(app), ("medium".to_owned(), String::new()));

    choose(app, "high").await;
    let next = "Applies the next time you open Coach.".to_owned();
    assert_eq!(shown(app), ("medium".to_owned(), next));
    assert_eq!(file(&bench, "graphics-card"), Some("0".to_owned()));
    // The next start: on the number remembered, which is not the card yet.
    assert!(report(app, 0, GraphicsKind::Integrated, true).await);
    assert_eq!(file(&bench, "graphics-card-restart"), Some("1".to_owned()));
    assert!(!report(app, 1, GraphicsKind::Dedicated, true).await);
    assert_eq!(shown(app), ("high".to_owned(), String::new()));
    assert_eq!(file(&bench, "graphics-card"), Some("1".to_owned()));

    // Back to Medium: its card is known, and High stays until the app is started again.
    choose(app, "medium").await;
    let next = "Applies the next time you open Coach.".to_owned();
    assert_eq!(shown(app), ("high".to_owned(), next));
    assert_eq!(file(&bench, "graphics-card"), Some("0".to_owned()));
    bench.app.close().await;
    // Kept across a restart of the core.
    let again = open(&bench.root, &bench.sim, clock(TODAY));
    assert!(!report(&again, 0, GraphicsKind::Integrated, true).await);
    assert_eq!(shown(&again), ("medium".to_owned(), String::new()));
    again.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_computer_without_a_dedicated_card_says_so_and_draws_high() {
    let bench = Bench::new();
    let app = &bench.app;
    choose(app, "high").await;
    assert!(report(app, 0, GraphicsKind::Integrated, true).await);
    // Number 1 gives the same card.
    assert!(!report(app, 1, GraphicsKind::Integrated, true).await);
    let line = "No dedicated graphics card found. High may not run smoothly.";
    assert_eq!(shown(app), ("high".to_owned(), line.to_owned()));
    // And the next time nothing is started again.
    assert!(!report(app, 0, GraphicsKind::Integrated, true).await);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn only_an_interface_that_has_just_started_and_can_be_moved_is_moved() {
    let bench = Bench::new();
    let app = &bench.app;
    choose(app, "high").await;
    // One that joins a core again is left where it is.
    assert!(!report(app, 0, GraphicsKind::Integrated, false).await);
    assert_eq!(file(&bench, "graphics-card-restart"), None);
    // One that no launcher starts again has High at once, on the card there is.
    let kind = GraphicsKind::Integrated;
    let answer = app.report_graphics(None, "one".to_owned(), kind, true);
    assert!(!answer.await.unwrap());
    let line = "No dedicated graphics card found. High may not run smoothly.";
    assert_eq!(shown(app), ("high".to_owned(), line.to_owned()));
    assert_eq!(file(&bench, "graphics-card-restart"), None);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_is_started_again_during_a_ride() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    choose(app, "high").await;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    assert!(!report(app, 0, GraphicsKind::Integrated, true).await);
    assert_eq!(file(&bench, "graphics-card-restart"), None);
    bench.app.close().await;
}

#[cfg(unix)]
mod launcher {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    /// Runs `packaging/launch.sh` with a background program that is a script: it writes
    /// down the card of each start, and asks for another as `orders` say, one each time.
    ///
    /// An interface tells its card, but for one on a card of `broken`.
    fn run(start: Option<&str>, orders: &[&str], engine: &str) -> (Vec<String>, i32) {
        run_broken(start, orders, engine, "no card").0
    }

    fn run_broken(
        start: Option<&str>,
        orders: &[&str],
        engine: &str,
        broken: &str,
    ) -> ((Vec<String>, i32), Option<String>) {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        fs::create_dir(&data).unwrap();
        if let Some(start) = start {
            fs::write(data.join("graphics-card"), start).unwrap();
        }
        fs::write(root.path().join("orders"), orders.join("\n")).unwrap();
        let host = root.path().join("host");
        let script = "#!/usr/bin/env bash\n\
            root=\"$(dirname \"$0\")\"\n\
            echo \"${COACH_CARD-none}\" >>\"$root/starts\"\n\
            [ \"${COACH_CARD-none}\" != \"$BROKEN\" ] || exit 1\n\
            rm -f \"$COACH_DATA_DIR/graphics-card-untold\"\n\
            next=\"$(sed -n \"$(wc -l <\"$root/starts\")p\" \"$root/orders\")\"\n\
            [ -z \"$next\" ] || echo \"$next\" >\"$COACH_DATA_DIR/graphics-card-restart\"\n\
            exit 7\n";
        fs::write(&host, script).unwrap();
        let launch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/launch.sh");
        let program = format!(
            "set -euo pipefail\n. \"{}\"\ndemo=\nhost=\"$1\"\n\
             coach_interface() {{ interface=(interface); }}\ncoach_start\n",
            launch.display()
        );
        fs::set_permissions(&host, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let status = Command::new("bash")
            .args(["-c", &program, "test"])
            .arg(&host)
            .env("COACH_DATA_DIR", &data)
            .env("ENGINE", engine)
            .env("BROKEN", broken)
            .env_remove("COACH_CARD")
            .output()
            .unwrap()
            .status;
        let starts = fs::read_to_string(root.path().join("starts")).unwrap();
        let starts = starts.lines().map(str::to_owned).collect();
        let failed = fs::read_to_string(data.join("graphics-card-failed")).ok();
        ((starts, status.code().unwrap()), failed)
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_card_nothing_comes_up_on_is_given_up_for_card_0() {
        let (ran, failed) = run_broken(Some("1\n"), &[], "", "1");
        assert_eq!(ran, (vec!["1".into(), "0".into()], 7));
        assert_eq!(failed.as_deref(), Some("1\n"));
        // Card 0 itself is not tried again.
        let (ran, failed) = run_broken(None, &[], "", "0");
        assert_eq!((ran, failed), ((vec!["0".into()], 1), None));
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn starts_again_on_the_card_asked_for_and_ends_as_the_interface_does() {
        assert_eq!(run(None, &[], ""), (vec!["0".to_owned()], 7));
        assert_eq!(run(Some("1\n"), &[], ""), (vec!["1".to_owned()], 7));
        assert_eq!(run(Some("rubbish"), &[], ""), (vec!["0".to_owned()], 7));
        let (starts, status) = run(Some("0\n"), &["1", "2"], "");
        assert_eq!(
            (starts, status),
            (vec!["0".into(), "1".into(), "2".into()], 7)
        );
        // Without end it is not, whatever is asked.
        let (starts, _) = run(None, &["1"; 40], "");
        assert_eq!(starts.len(), 8);
    }

    #[test]
    fn leaves_the_card_alone_when_the_engine_was_told_what_to_do() {
        let (starts, status) = run(Some("1\n"), &["1"], "--gpu-index 0");
        assert_eq!((starts, status), (vec!["none".to_owned()], 7));
    }
}
