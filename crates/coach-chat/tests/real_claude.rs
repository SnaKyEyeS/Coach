//! Two short turns with the real Claude Code of this computer, on the demo data: a
//! conversation and a look at a ride. They need a login and the network, and use the
//! subscription, so they only run when asked for:
//! `cargo test -p coach-chat --test real_claude -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use coach_app_core::look::LookWord;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    Chat, ChatCommand, ChatEvent, ClaudeCodeBackend, ClaudeConfig, Status, TurnOutcome,
};
use coach_core::model::ProposalStatus;
use coach_mcp::ServeOptions;
use tokio::sync::mpsc::UnboundedReceiver;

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

    ready(&chat, &mut events).await;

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

/// Asks whether the coach can be talked to and waits for the answer, whatever else is told
/// meanwhile.
async fn ready(chat: &Chat, events: &mut UnboundedReceiver<ChatEvent>) {
    chat.command(ChatCommand::CheckStatus);
    loop {
        let event = tokio::time::timeout(Duration::from_secs(60), events.recv())
            .await
            .expect("a status")
            .expect("the chat runs");
        if let ChatEvent::Status(status) = event {
            println!("status: {status:?}");
            assert!(matches!(status, Status::Ready { .. }), "{status:?}");
            return;
        }
    }
}

/// The look at a ride, as "Try again" asks for it: the app writes the request, the coach
/// reads the ride with its tools and answers in a few sentences that stand on the summary.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the logged-in Claude Code and its subscription"]
async fn the_coach_looks_at_a_ride_and_says_a_few_sentences() {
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
    ready(&chat, &mut events).await;

    let today = app.day_now();
    let from = today.saturating_sub(jiff::Span::new().days(60));
    let rides = app.rides_between(from, today).await.unwrap();
    let ride = rides.last().expect("the demo has rides").id;
    let calendar_before = app.calendar().latest();

    let began = Instant::now();
    chat.command(ChatCommand::LookAgain { ride });
    let mut tools = Vec::new();
    let outcome = loop {
        let event = tokio::time::timeout(Duration::from_secs(240), events.recv())
            .await
            .expect("an event")
            .expect("the chat runs");
        let at = began.elapsed().as_secs_f32();
        match event {
            ChatEvent::Working { working, .. } => println!("{at:5.1} s working: {working:?}"),
            ChatEvent::ToolStarted { tool, .. } => tools.push(tool),
            ChatEvent::Message { message, .. } => {
                println!("{at:5.1} s {:?}: {}", message.speaker, message.text);
            }
            ChatEvent::Failed(failure) => println!("{at:5.1} s failure: {failure:?}"),
            ChatEvent::TurnEnded { outcome, usage, .. } => {
                println!("{at:5.1} s usage: {usage:?}");
                break outcome;
            }
            _ => {}
        }
    };
    println!("tools: {tools:?}");
    assert_eq!(outcome, TurnOutcome::Answered);
    let look = app
        .ride_review(ride, 10)
        .await
        .unwrap()
        .coach_look
        .expect("the ride has a look");
    println!("look: {look:?}");
    assert_eq!(look.state, LookWord::Ready);
    let text = look.text.expect("a ready look has words");
    assert!(!text.trim().is_empty());
    assert!(
        text.chars().count() <= 700,
        "a few sentences: {}",
        text.chars().count()
    );
    // Nobody was there: nothing of the calendar changed by itself.
    assert_eq!(app.calendar().latest().weeks, calendar_before.weeks);
    for call in app.coach_calls(10).await.unwrap() {
        println!("call: {} -> {}", call.tool, call.outcome);
    }
    chat.shutdown().await;
    app.close().await;
}
