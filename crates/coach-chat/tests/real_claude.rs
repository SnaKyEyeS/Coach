//! One short conversation with the real Claude Code of this computer, on the
//! demo data. It needs a login and the network, and uses the subscription, so it
//! only runs when asked for:
//! `cargo test -p coach-chat --test real_claude -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{ChatCommand, ChatEvent, ClaudeCodeBackend, ClaudeConfig, Status, TurnOutcome};
use coach_core::model::ProposalStatus;
use coach_mcp::ServeOptions;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the logged-in Claude Code and its subscription"]
async fn the_coach_reads_the_calendar_and_proposes_a_change_that_is_declined() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::at(root.path().join("data"));
    let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
    app.fill_with_demo().await.unwrap();
    let server = coach_mcp::serve(app.clone(), ServeOptions::default())
        .await
        .unwrap();
    let config = ClaudeConfig::new(root.path().join("chat"), server.endpoint().clone());
    let backend = ClaudeCodeBackend::new(config);
    let (chat, mut events) = coach_chat::start(app.clone(), Box::new(backend));

    chat.command(ChatCommand::CheckStatus);
    let Some(ChatEvent::Status(status)) = events.recv().await else {
        panic!("no status")
    };
    println!("status: {status:?}");
    assert!(matches!(status, Status::Ready { .. }), "{status:?}");

    let pending_before: Vec<_> = app
        .proposals()
        .latest()
        .pending
        .iter()
        .map(|card| card.id)
        .collect();
    let calendar_before = app.calendar().latest();
    // The rider: declines whatever the coach proposes.
    let rider = {
        let app = app.clone();
        tokio::spawn(async move {
            let mut proposals = app.proposals();
            let state = proposals
                .until(|state| {
                    state
                        .pending
                        .iter()
                        .any(|card| !pending_before.contains(&card.id))
                })
                .await?;
            let card = state
                .pending
                .iter()
                .find(|card| !pending_before.contains(&card.id))?
                .clone();
            println!("proposed: {:?}, because: {}", card.changes, card.reason);
            app.decline(card.id, "This is only a test, leave it.")
                .await
                .ok()?;
            Some(card.id)
        })
    };

    chat.command(ChatCommand::Send {
        text: "Look at my calendar for the next seven days and propose one small change: move \
               one planned session by a day. Then answer in two sentences."
            .to_owned(),
        at: None,
    });
    let mut tools = Vec::new();
    let outcome = loop {
        let event = tokio::time::timeout(Duration::from_secs(240), events.recv())
            .await
            .expect("an event")
            .expect("the chat runs");
        match event {
            ChatEvent::ToolStarted { tool, .. } => tools.push(tool),
            ChatEvent::ToolFinished { tool, failed, .. } => println!("{tool} failed: {failed}"),
            ChatEvent::Message { message, .. } => {
                println!("{:?}: {}", message.speaker, message.text);
            }
            ChatEvent::Failed(failure) => println!("failure: {failure:?}"),
            ChatEvent::TurnEnded { outcome, usage, .. } => {
                println!("usage: {usage:?}");
                break outcome;
            }
            _ => {}
        }
    };
    println!("tools: {tools:?}");
    chat.shutdown().await;
    assert_eq!(outcome, TurnOutcome::Answered);
    assert!(tools.contains(&"get_calendar".to_owned()), "{tools:?}");
    assert!(tools.contains(&"propose".to_owned()), "{tools:?}");
    let declined = rider.await.unwrap().expect("a proposal to decline");
    let proposals = app.proposals().latest();
    let card = proposals.find(declined).unwrap();
    assert_eq!(card.status, ProposalStatus::Declined);
    assert_eq!(app.calendar().latest().weeks, calendar_before.weeks);
    for call in app.coach_calls(10).await.unwrap() {
        println!("call: {} -> {}", call.tool, call.outcome);
    }
    app.close().await;
}
