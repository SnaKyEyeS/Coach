//! What the pane is told while the coach works and before anything is said, and what the
//! coach is told of the rider from one message to the next.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::open_page::OpenPage;
use coach_chat::{
    ChatCommand, ChatEvent, Failure, FailureKind, ScriptedBackend, Sent, Status, Suggestion,
    TurnEvent, Usage, Working,
};
use coach_core::model::{Change, Draft, ProfileEntry, ProfileValue};

use common::{Bench, answered};

fn page(name: &str) -> Option<OpenPage> {
    Some(OpenPage {
        page: name.to_owned(),
        id: None,
    })
}

fn call(call: &str, tool: &str) -> [TurnEvent; 2] {
    [
        TurnEvent::ToolStarted {
            call: call.to_owned(),
            tool: tool.to_owned(),
        },
        TurnEvent::ToolFinished {
            call: call.to_owned(),
            tool: tool.to_owned(),
            failed: false,
        },
    ]
}

fn workings(events: &[ChatEvent]) -> Vec<Option<(String, bool)>> {
    events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Working { working, .. } => Some(
                working
                    .as_ref()
                    .map(|Working { text, waits }| (text.clone(), *waits)),
            ),
            _ => None,
        })
        .collect()
}

fn doing(text: &str) -> Option<(String, bool)> {
    Some((text.to_owned(), false))
}

#[tokio::test(start_paused = true)]
async fn what_the_coach_is_doing_is_said_at_each_change_and_what_it_looked_at_is_kept() {
    let mut turn = Vec::new();
    turn.extend(call("1", "get_calendar"));
    turn.extend(call("2", "list_rides"));
    turn.extend(call("3", "list_rides"));
    turn.push(TurnEvent::Text("Done.".to_owned()));
    turn.push(TurnEvent::Ended(Usage::default()));
    let backend = ScriptedBackend::new().events(Duration::from_millis(5), turn);
    let mut bench = Bench::new(backend).await;
    bench.send("How was my week?");
    let events = bench.turn().await;
    let reading_calendar = "Reading your calendar";
    let reading_rides = "Looking through your rides";
    assert_eq!(
        workings(&events),
        [
            doing("Starting"),
            doing(reading_calendar),
            // Between two tools it thinks, which can be many seconds: the line says so.
            doing("Thinking"),
            doing(reading_rides),
            doing("Thinking"),
            doing(reading_rides),
            doing("Thinking"),
            // The answer is being written: the text itself shows.
            doing(""),
            None,
        ]
    );
    let looked = "Looked at your calendar and your rides";
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    let kept = bench.app.conversation_messages(conversation).await.unwrap();
    assert_eq!(kept[0].looked_text, None);
    assert_eq!(kept[1].looked_text.as_deref(), Some(looked));
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    let ChatEvent::Opened {
        messages, working, ..
    } = bench.next().await
    else {
        panic!("opened");
    };
    assert_eq!(working, None);
    assert_eq!(messages[1].looked_text.as_deref(), Some(looked));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn an_open_proposal_waits_for_the_rider() {
    let turn = vec![
        TurnEvent::ToolStarted {
            call: "1".to_owned(),
            tool: "propose".to_owned(),
        },
        TurnEvent::Text("Proposed.".to_owned()),
        TurnEvent::Ended(Usage::default()),
    ];
    let backend = ScriptedBackend::new().events(Duration::from_secs(2), turn);
    let mut bench = Bench::new(backend).await;
    bench.send("A change?");
    while !matches!(bench.next().await, ChatEvent::ToolStarted { .. }) {}
    let draft = Draft {
        changes: vec![Change::SetProfile(ProfileEntry {
            from: bench.app.day_now(),
            value: ProfileValue::Ftp(222),
            note: String::new(),
        })],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    bench.app.propose_as_coach(draft).await.unwrap();
    let events = bench.turn().await;
    assert!(
        workings(&events).contains(&Some(("Waiting for your answer".to_owned(), true))),
        "{events:?}"
    );
    bench.shutdown().await;
}

async fn suggestions(bench: &mut Bench) -> Vec<String> {
    loop {
        if let ChatEvent::Suggestions(all) = bench.next().await {
            return all.into_iter().map(|Suggestion { text }| text).collect();
        }
    }
}

#[tokio::test(start_paused = true)]
async fn suggestions_follow_the_page_until_something_is_said() {
    let mut bench = Bench::new(ScriptedBackend::new()).await;
    bench.command(ChatCommand::Looking { at: page("home") });
    // Until it is known that he can be talked to, and then what is asked there.
    let mut told = suggestions(&mut bench).await;
    if told.is_empty() {
        told = suggestions(&mut bench).await;
    }
    assert_eq!(
        told,
        [
            "What should I ride today?",
            "How was my week?",
            "Plan a new goal"
        ]
    );
    bench.command(ChatCommand::Looking {
        at: page("calendar"),
    });
    let told = suggestions(&mut bench).await;
    assert_eq!(
        told[..2],
        ["How was my week?", "What should I ride tomorrow?"]
    );
    assert!(told[2].starts_with("Am I on track for "), "{told:?}");
    for (name, first) in [
        ("ride", "How did this ride go?"),
        ("plan_grid", "Is this plan still right for me?"),
        ("plans", "Plan a new goal"),
        ("workouts", "Which workout should I ride today?"),
        ("rider", "What should I ride today?"),
    ] {
        bench.command(ChatCommand::Looking { at: page(name) });
        assert_eq!(suggestions(&mut bench).await[0], first, "{name}");
    }
    bench.send("Hi");
    assert_eq!(suggestions(&mut bench).await, [""; 0]);
    bench.turn().await;
    bench.command(ChatCommand::New);
    assert_eq!(suggestions(&mut bench).await.len(), 3);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn the_child_is_made_ready_when_the_pane_opens_and_told_nothing() {
    let mut bench = Bench::new(ScriptedBackend::new()).await;
    bench.command(ChatCommand::Looking { at: page("home") });
    bench.quiet(Duration::from_secs(5)).await;
    let sent = bench.sent.lock().unwrap().clone();
    assert!(
        matches!(&sent[..], [Sent::Start(start), Sent::Prepare] if start.session.is_none()),
        "{sent:?}"
    );
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_coach_that_cannot_be_talked_to_gets_no_child_and_no_suggestion() {
    let signed_out = Failure::new(FailureKind::NotLoggedIn, "You are not signed in.");
    let backend = ScriptedBackend::new().with_status(Status::Unavailable(signed_out));
    let mut bench = Bench::new(backend).await;
    bench.command(ChatCommand::Looking { at: page("home") });
    let events = bench.quiet(Duration::from_secs(5)).await;
    assert!(
        events
            .iter()
            .all(|event| matches!(event, ChatEvent::Suggestions(all) if all.is_empty())),
        "{events:?}"
    );
    assert!(bench.sent.lock().unwrap().is_empty());
    bench.shutdown().await;
}

/// What a child is sent, message after message: the account of the rider when it is new to
/// it, else the day and the page alone.
#[tokio::test(start_paused = true)]
async fn the_account_of_the_rider_is_told_again_when_it_differs() {
    let backend = ScriptedBackend::new()
        .events(
            Duration::from_millis(5),
            vec![
                TurnEvent::Session("s-1".to_owned()),
                TurnEvent::Text("Yes.".to_owned()),
                TurnEvent::Ended(Usage::default()),
            ],
        )
        .events(Duration::from_millis(5), answered("Yes."))
        .events(Duration::from_millis(5), answered("Yes."))
        .events(Duration::from_millis(5), answered("Yes."));
    let mut bench = Bench::new(backend).await;
    let say = |bench: &Bench, text: &str| {
        bench.command(ChatCommand::Send {
            text: text.to_owned(),
            at: page("home"),
        });
    };
    let today = |bench: &Bench| {
        let day = bench.app.day_now();
        format!("Today is {} {day}.", day.strftime("%A"))
    };

    say(&bench, "One");
    bench.turn().await;
    say(&bench, "Two");
    bench.turn().await;
    let sent = bench.messages();
    assert!(sent[0].contains(&today(&bench)), "{}", sent[0]);
    assert!(sent[0].contains("\nRider:\n"), "{}", sent[0]);
    // The same day with nothing changed: the date and the page alone.
    let block: Vec<&str> = sent[1].lines().collect();
    assert_eq!(block[1], today(&bench));
    assert_eq!(block[2], "The rider is looking at: the Home page.");
    assert_eq!(block[3..], ["</context>", "", "Two"]);

    bench.ride_and_save().await;
    // It is looked at, in a conversation of its own.
    bench.turn().await;
    say(&bench, "Three");
    bench.turn().await;
    let third = bench.messages().pop().unwrap();
    assert!(third.contains("\nRider:\n"), "told again: {third}");

    // The app started again a week later: the conversation is resumed.
    let conversations = bench.app.conversations().await.unwrap();
    let conversation = conversations
        .iter()
        .find(|line| line.ride.is_none())
        .unwrap()
        .id;
    bench.shutdown().await;
    let week = Duration::from_secs(7 * 86_400);
    let mut bench = bench.restarted(ScriptedBackend::new(), week).await;
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    say(&bench, "Four");
    bench.turn().await;
    let sent = bench.sent.lock().unwrap().clone();
    assert!(
        sent.iter()
            .any(|one| matches!(one, Sent::Start(s) if s.session.as_deref() == Some("s-1"))),
        "{sent:?}"
    );
    let fourth = bench.messages().pop().unwrap();
    assert!(fourth.contains(&today(&bench)), "{fourth}");
    assert!(fourth.contains("\nRider:\n"), "{fourth}");
    bench.shutdown().await;
}
