//! The switch tried on the real agent: the host as it is run, with the coach it builds itself,
//! answers one message and looks at one ride. It uses a subscription and the network, so it
//! only runs when asked for, and takes two answers at most.
//!
//! The app is on demo data in a folder that is thrown away. Only the coach's own folder is that
//! of `COACH_ACP_DATA`, where the agent is signed in (see the head of
//! `coach-chat/tests/real_acp.rs`). The host finds the program as the app does: on the search
//! path first, then the copy it installed in that folder.
//!
//! ```sh
//! PATH="$(dirname "$COACH_ACP_PROGRAM"):$PATH" CARGO_HOME="$HOME/.cargo" HOME=$(mktemp -d) \
//!   cargo test -p coach-host --test real_p6 -- --ignored --nocapture
//! ```
//!
//! `COACH_ACP_MODEL` is the model that is asked for; none is asked without it.
//! `COACH_ACP_REHEARSAL=1` runs it against the stand-in, with
//! `PATH="$PWD/crates/coach-chat/tests/fake:$PATH"` and an empty folder as `COACH_ACP_DATA`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use coach_app_core::look::LookWord;
use coach_app_core::{DataDir, DeviceSource, Options};
use coach_core::model::settings::{COACH_MODEL, SettingValue};
use coach_host::coach;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use coach_host::protocol::FromHost;
use common::Raw;
use serde_json::{Value, json};
use tokio::time::timeout;

/// As long as an answer of a real agent may take.
const LONG: Duration = Duration::from_secs(300);

/// The next event of the chat that is picked; what passes is printed.
async fn next<T>(raw: &mut Raw, mut pick: impl FnMut(&Value) -> Option<T>) -> T {
    let found = async {
        loop {
            let heard = raw.hear().await.expect("the host runs");
            let FromHost::Event { event, .. } = heard else {
                continue;
            };
            for kind in ["connection", "message", "failed", "turn_ended"] {
                if let Some(said) = event.get(kind) {
                    println!("{kind}: {said}");
                }
            }
            if let Some(found) = pick(&event) {
                return found;
            }
        }
    };
    timeout(LONG, found).await.expect("it comes")
}

async fn tell(raw: &mut Raw, message: Value) {
    let line = json!({"tell": {"service": "chat", "message": message}});
    raw.say_text(&line.to_string()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the real agent: two answers of a subscription"]
async fn real_check_p6_the_host_s_own_coach() {
    let signed_in = std::env::var_os("COACH_ACP_DATA").map(PathBuf::from);
    let signed_in = signed_in.expect("set COACH_ACP_DATA (see the file's head)");
    assert!(signed_in.is_absolute(), "COACH_ACP_DATA is a whole path");
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::at(root.path().join("data"));
    let app = Options::new(data, DeviceSource::Simulated { seed: 1 });
    let mut options = HostOptions::new(app, RuntimeDir::at(root.path().join("run")));
    options.services = vec![coach::claude(&signed_in)];
    let host = Host::start(options).await.unwrap();
    let (app, address) = (host.app().clone(), host.address().clone());
    app.fill_with_demo().await.unwrap();
    let model = std::env::var("COACH_ACP_MODEL").unwrap_or_default();
    let model = SettingValue::Text(model);
    app.set_setting(COACH_MODEL.spec.key, model).await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut raw = Raw::welcomed(&address).await;
    raw.say_text(r#"{"subscribe":{"areas":[],"services":["chat"]}}"#)
        .await;

    tell(&mut raw, json!("check_status")).await;
    let state = next(&mut raw, |event| {
        event["connection"]["state"].as_str().map(str::to_owned)
    })
    .await;
    assert_eq!(state, "ready", "installed and signed in");

    let ended = |event: &Value| event["turn_ended"]["outcome"].as_str().map(str::to_owned);
    let question = "In one short sentence: what is the date of my last ride?";
    tell(&mut raw, json!({"send": {"text": question}})).await;
    assert_eq!(next(&mut raw, ended).await, "answered");

    let today = app.day_now();
    let from = today.saturating_sub(jiff::Span::new().days(60));
    let rides = app.rides_between(from, today).await.unwrap();
    let ride = rides.last().expect("the demo has rides").id;
    tell(&mut raw, json!({"look_again": {"ride": ride}})).await;
    assert_eq!(next(&mut raw, ended).await, "answered");
    let review = app.ride_review(ride, 10).await.unwrap();
    let look = review.coach_look.expect("the ride has its look");
    assert_eq!(look.state, LookWord::Ready);
    println!("the look: {:?}", look.text);

    let _ = stop.send(());
    timeout(LONG, running).await.expect("it stops").unwrap();
}
