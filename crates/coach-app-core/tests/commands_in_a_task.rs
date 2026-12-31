//! Every command of the interface is given from a task of the host's: from the very thread that
//! hears all clients. None of them, nor what it starts, reads or writes the store there, which a
//! debug build of the store refuses: a client would be cut off by it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::prepare::RideChoice;
use common::Bench;
use serde_json::Value;

/// What panicked, wherever it did, since this was asked for.
fn panics() -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let all = Arc::clone(&seen);
    std::panic::set_hook(Box::new(move |panic| {
        all.lock().unwrap().push(panic.to_string());
    }));
    seen
}

#[tokio::test(start_paused = true)]
async fn no_command_reaches_the_store_from_the_task_that_gives_it() {
    let golden = include_str!("golden/commands.json");
    let commands: serde_json::Map<String, Value> = serde_json::from_str(golden).unwrap();
    let seen = panics();
    let mut given = 0;
    // Without a ride, and in one.
    for rides in [false, true] {
        let bench = Bench::ready().await;
        if rides {
            bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
            bench.app.start_ride().await.unwrap();
            bench.ride_for(Duration::from_secs(3)).await;
        }
        for (name, command) in &commands {
            // What leaves the computer is not tried here.
            let is_outside = ["strava", "sync", "intervals", "link", "browser", "map"];
            if is_outside.iter().any(|word| name.contains(word)) {
                continue;
            }
            let command: Command = serde_json::from_value(command.clone()).unwrap();
            let app = bench.app.clone();
            let asked = tokio::spawn(async move {
                let reply = app.dispatch(command);
                // Whatever the answer is; some wait for what does not come here.
                let _ = tokio::time::timeout(Duration::from_secs(5), reply).await;
            });
            assert!(asked.await.is_ok(), "{name}: {:?}", seen.lock().unwrap());
            given += 1;
        }
        bench.app.close().await;
    }
    let _ = std::panic::take_hook();
    println!("{given} commands");
    assert!(given > 200, "{given}");
    let seen = seen.lock().unwrap();
    assert!(seen.is_empty(), "{seen:#?}");
}
