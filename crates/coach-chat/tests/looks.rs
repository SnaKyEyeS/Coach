//! The coach's look at a ride, which the chat runs by itself once a ride is saved: with a
//! scripted backend, on an app with the demo data, as in `service.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::look::LookWord;
use coach_app_core::system::{CoachConnection, CoachState};
use coach_chat::{
    ChatBackend, ChatCommand, ChatEvent, Failure, FailureKind, Said, ScriptedBackend, Sent, Start,
    Status, Turn, TurnEvent, TurnOutcome, Usage,
};
use coach_core::model::settings::{COACH_LOOKS_AT_RIDES, SettingValue};
use coach_core::model::{Change, Draft, LogEntry, ProfileEntry, ProfileValue, Source, Speaker};

use common::{Bench, answered, long, proposing, said};

#[tokio::test(start_paused = true)]
async fn a_saved_ride_is_looked_at_in_a_conversation_of_its_own() {
    let call = |started: bool| {
        let (call, tool) = ("c1".to_owned(), "get_ride".to_owned());
        if started {
            TurnEvent::ToolStarted { call, tool }
        } else {
            TurnEvent::ToolFinished {
                call,
                tool,
                failed: false,
            }
        }
    };
    let backend = ScriptedBackend::new().events(
        Duration::from_millis(5),
        vec![
            TurnEvent::Text("Let me look.".to_owned()),
            call(true),
            call(false),
            TurnEvent::Text(
                "**Well ridden:** you held your targets all through.\n\nDetails below.".to_owned(),
            ),
            TurnEvent::Ended(Usage::default()),
        ],
    );
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    let events = bench.turn().await;
    let conversation = bench.app.conversations().await.unwrap()[0].clone();
    assert_eq!(conversation.ride, Some(ride));
    assert!(
        conversation.title.starts_with("Your ride of "),
        "{}",
        conversation.title
    );
    // The app's words begin it, and nothing is said in the rider's name.
    let kept = bench
        .app
        .conversation_messages(conversation.id)
        .await
        .unwrap();
    let speakers: Vec<_> = kept.iter().map(|one| one.speaker).collect();
    assert_eq!(speakers, [Speaker::App, Speaker::Coach]);
    assert_eq!(kept[1].looked_text.as_deref(), Some("Looked at a ride"));

    // What the coach was told: the app's own request first in its block, no rider's words.
    let sent = bench.messages();
    let [message] = &sent[..] else {
        panic!("{sent:?}")
    };
    assert!(
        message.starts_with(
            "<context from the app, not said by the rider>\nThe app asks you, not the rider: "
        ),
        "{message}"
    );
    assert!(message.ends_with("</context>\n"), "{message}");
    assert!(message.contains(&format!("Its id is {ride}.")));
    // Said from the ride's own time, not as just now.
    assert!(
        message.contains("a ride of the rider's ended on "),
        "{message}"
    );
    assert!(message.contains("The rider is looking at: the ride "));
    assert!(message.contains("\nRider:\n"));

    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.state, LookWord::Ready);
    assert_eq!(
        look.text.as_deref(),
        Some("Well ridden: you held your targets all through.")
    );
    assert_eq!(look.retry, None);
    let ask = serde_json::Value::from(look.ask.unwrap());
    assert_eq!(
        serde_json::from_value::<ChatCommand>(ask).unwrap(),
        ChatCommand::Open {
            conversation: conversation.id,
            asked: true,
        }
    );
    assert!(
        said(&events)
            .iter()
            .all(|(speaker, _)| *speaker != Speaker::Rider)
    );
    assert!(!bench.app.coach_is_unattended());
    // The home page says it, as it says a note.
    let line = bench.app.home().latest().coach.line.clone().unwrap();
    assert_eq!(line.text, "Well ridden: you held your targets all through.");
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_note_written_during_a_look_is_not_said_beside_it() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(2), answered("Good ride."));
    let mut bench = Bench::new(backend).await;
    bench.save_ride(0).await;
    bench.until_working().await;
    let note = LogEntry {
        date: bench.app.day_now(),
        text: "A note of the look.".to_owned(),
        links: Vec::new(),
    };
    bench.app.add_log_entry(Source::Coach, note).await.unwrap();
    bench.advance(Duration::from_secs(1));
    bench.turn().await;
    let home = bench.app.home().latest();
    assert_eq!(home.coach.line.clone().unwrap().text, "Good ride.");
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn home_says_the_latest_look_that_was_made_and_never_a_failure() {
    let failure = || {
        let limit = Failure::new(FailureKind::UsageLimit, "You have reached the limit.");
        vec![TurnEvent::Failed(limit)]
    };
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), failure())
        .events(Duration::from_millis(5), answered("Good ride."))
        .events(Duration::from_millis(5), failure());
    let mut bench = Bench::new(backend).await;
    bench.recent_ride(2).await;
    let note = LogEntry {
        date: bench.app.day_now(),
        text: "Said before the rides.".to_owned(),
        links: Vec::new(),
    };
    bench.app.add_log_entry(Source::Coach, note).await.unwrap();
    let line = |bench: &Bench| bench.app.home().latest().coach.line.clone().unwrap().text;
    // What was shown before stays: first the note, then the look that was made.
    for (ride, said) in [
        (2, "Said before the rides."),
        (1, "Good ride."),
        (0, "Good ride."),
    ] {
        bench.advance(Duration::from_secs(3600));
        bench.save_ride(ride).await;
        bench.turn().await;
        assert_eq!(line(&bench), said);
    }
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_is_looked_at_with_the_setting_off() {
    let mut bench = Bench::new(ScriptedBackend::new()).await;
    let off = SettingValue::Bool(false);
    bench
        .app
        .set_setting(COACH_LOOKS_AT_RIDES.spec.key, off)
        .await
        .unwrap();
    let ride = bench.save_ride(0).await;
    bench.quiet(Duration::from_secs(120)).await;
    assert!(bench.messages().is_empty());
    assert_eq!(bench.look(ride).await, None);
    assert_eq!(bench.app.conversations().await.unwrap(), Vec::new());
    bench.shutdown().await;
}

fn is_alarm(event: &ChatEvent) -> bool {
    matches!(event, ChatEvent::Trouble { .. } | ChatEvent::Failed(_))
}

#[tokio::test(start_paused = true)]
async fn a_look_that_fails_is_quiet_and_can_be_asked_for_again() {
    let limit = Failure::new(FailureKind::UsageLimit, "You have reached the limit.");
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), vec![TurnEvent::Failed(limit)])
        .events(Duration::from_millis(5), answered("Second time lucky."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    let events = bench.turn().await;
    assert!(!events.iter().any(is_alarm), "{events:?}");
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.state, LookWord::Failed);
    assert_eq!(
        look.problem_text.as_deref(),
        Some("Your coach could not look at this ride.")
    );
    assert_eq!((look.text, look.ask), (None, None));
    // Nothing of it is left to read.
    assert_eq!(bench.app.conversations().await.unwrap(), Vec::new());
    // Nor is it tried again by itself.
    bench.quiet(Duration::from_secs(600)).await;
    assert_eq!(bench.messages().len(), 1);

    let retry = serde_json::Value::from(look.retry.unwrap());
    let retry: ChatCommand = serde_json::from_value(retry).unwrap();
    assert_eq!(retry, ChatCommand::LookAgain { ride });
    bench.command(retry);
    bench.turn().await;
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.text.as_deref(), Some("Second time lucky."));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_coach_that_cannot_be_talked_to_is_sent_nothing() {
    let signed_out = Failure::new(FailureKind::NotLoggedIn, "You are not signed in.");
    let backend = ScriptedBackend::new().with_status(Status::Unavailable(signed_out));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    let events = bench.quiet(Duration::from_secs(60)).await;
    assert!(!events.iter().any(is_alarm), "{events:?}");
    assert!(bench.messages().is_empty());
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_without_claude_says_why_and_that_it_was_tried_again() {
    let missing = Failure::new(FailureKind::NotInstalled, "It is not there.");
    let backend = ScriptedBackend::new().with_status(Status::Unavailable(missing));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    let events = bench.quiet(Duration::from_secs(60)).await;
    let told = events.iter().any(|event| {
        matches!(
            event,
            ChatEvent::Connection {
                state: CoachState::NotInstalled,
                ..
            }
        )
    });
    assert!(told, "{events:?}");
    // The host hands what it is told to the app, which says it with the ride.
    bench
        .app
        .set_coach_connection(CoachConnection::NotInstalled);
    let why = "Your coach could not look at this ride: the coach is not installed. \
               Install it and sign in, in Settings > Coach.";
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.problem_text.as_deref(), Some(why));
    let retry = serde_json::Value::from(look.retry.unwrap());
    bench.command(serde_json::from_value(retry).unwrap());
    bench.quiet(Duration::from_secs(60)).await;
    let again = bench.look(ride).await.unwrap().problem_text.unwrap();
    assert!(again.starts_with("Tried again at "), "{again}");
    assert!(again.ends_with(why), "{again}");
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_waits_for_the_answer_the_rider_is_waiting_for() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(5), answered("To you."))
        .events(Duration::from_millis(5), answered("Of the ride."));
    let mut bench = Bench::new(backend).await;
    bench.send("Hi");
    bench.until_working().await;
    let ride = bench.save_ride(0).await;
    let first = bench.turn().await;
    assert_eq!(said(&first).last().unwrap().1, "To you.");
    assert_eq!(bench.messages().len(), 1);
    bench.turn().await;
    let sent = bench.messages();
    assert!(sent[1].contains("The app asks you"), "{sent:?}");
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Ready);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_is_answered_before_a_look_that_runs_and_it_is_made_later() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(600), answered("Never."))
        .events(Duration::from_millis(5), answered("To you."))
        .events(Duration::from_millis(5), answered("Of the ride."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);
    bench.send("Hi");
    let cut = bench.turn().await;
    assert!(matches!(
        cut.last(),
        Some(ChatEvent::TurnEnded {
            outcome: TurnOutcome::Cancelled,
            ..
        })
    ));
    let answer = bench.turn().await;
    assert_eq!(said(&answer).last().unwrap().1, "To you.");
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);
    // Not at once: he may have more to say.
    bench.quiet(Duration::from_secs(30)).await;
    assert_eq!(bench.messages().len(), 2);
    bench.turn().await;
    assert_eq!(
        bench.look(ride).await.unwrap().text.as_deref(),
        Some("Of the ride.")
    );
    // In the conversation begun for it the first time.
    let conversations = bench.app.conversations().await.unwrap();
    let of_the_ride: Vec<_> = conversations.iter().filter(|c| c.ride.is_some()).collect();
    assert_eq!(of_the_ride.len(), 1);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_goes_on_while_the_rider_reads_something_else_and_only_his_stop_ends_it() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(600), answered("Never."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    bench.command(ChatCommand::New);
    bench.command(ChatCommand::Cancel);
    bench.quiet(Duration::from_secs(1)).await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    loop {
        if let ChatEvent::Opened {
            answering, working, ..
        } = bench.next().await
        {
            assert!(answering);
            assert_eq!(working.unwrap().text, "Starting");
            break;
        }
    }
    bench.command(ChatCommand::Cancel);
    bench.turn().await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    bench.quiet(Duration::from_secs(120)).await;
    assert_eq!(bench.messages().len(), 1);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn asked_in_the_look_s_own_conversation_the_rider_goes_first_and_the_look_is_made_after() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(600), answered("Never."))
        .events(Duration::from_millis(5), answered("To you."))
        .events(Duration::from_millis(5), answered("Of the ride."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    bench.send("How was it?");
    bench.turn().await;
    let answer = bench.turn().await;
    assert_eq!(said(&answer).last().unwrap().1, "To you.");
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);
    bench.turn().await;
    let kept = bench.app.conversation_messages(conversation).await.unwrap();
    assert_eq!(kept.last().unwrap().text, "Of the ride.");
    assert_eq!(bench.app.conversations().await.unwrap().len(), 1);
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.text.as_deref(), Some("Of the ride."));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn of_rides_saved_close_together_the_one_that_runs_and_the_latest_are_looked_at() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(5), answered("The first."))
        .events(Duration::from_millis(5), answered("The last."));
    let mut bench = Bench::new(backend).await;
    let first = bench.save_ride(2).await;
    bench.until_working().await;
    let second = bench.save_ride(1).await;
    let third = bench.save_ride(0).await;
    bench.turn().await;
    bench.turn().await;
    bench.quiet(Duration::from_secs(120)).await;
    assert_eq!(bench.messages().len(), 2);
    assert_eq!(
        bench.look(first).await.unwrap().text.as_deref(),
        Some("The first.")
    );
    assert_eq!(bench.look(second).await, None);
    assert_eq!(
        bench.look(third).await.unwrap().text.as_deref(),
        Some("The last.")
    );
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_that_the_app_was_closed_on_is_made_at_the_next_start() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(600), answered("Never."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.ride_and_save().await;
    bench.until_working().await;
    bench.shutdown().await;
    let sent = bench.sent.lock().unwrap().clone();
    assert_eq!(sent.last(), Some(&Sent::Shutdown));
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);

    let backend = ScriptedBackend::new().events(Duration::from_millis(5), answered("Now."));
    let mut bench = bench.restarted(backend, Duration::from_secs(3600)).await;
    bench.turn().await;
    assert_eq!(
        bench.look(ride).await.unwrap().text.as_deref(),
        Some("Now.")
    );
    bench.shutdown().await;
    // What is made is not made again.
    let mut bench = bench
        .restarted(ScriptedBackend::new(), Duration::from_secs(60))
        .await;
    bench.quiet(Duration::from_secs(60)).await;
    assert!(bench.messages().is_empty());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_yesterday_is_not_looked_at_at_the_start() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(600), answered("Never."));
    let mut bench = Bench::new(backend).await;
    let older = bench.ride_and_save().await;
    bench.until_working().await;
    bench.shutdown().await;
    let mut bench = bench
        .restarted(ScriptedBackend::new(), Duration::from_secs(50 * 3600))
        .await;
    bench.quiet(Duration::from_secs(60)).await;
    assert!(bench.messages().is_empty(), "{:?}", bench.messages());
    // Nobody is looking, and the page says so.
    let look = bench.look(older).await.unwrap();
    assert_eq!(look.state, LookWord::Failed);
    assert!(look.retry.is_some());
    assert_eq!(bench.app.conversations().await.unwrap(), Vec::new());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_made_in_a_look_stays_for_the_rider() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(5), proposing("One change."));
    let mut bench = Bench::new(backend).await;
    bench.save_ride(0).await;
    bench.until_working().await;
    assert!(bench.app.coach_is_unattended());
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
    let made = bench.app.propose_as_coach(draft).await.unwrap();
    let events = bench.turn().await;
    // Nothing waits for him.
    for event in &events {
        if let ChatEvent::Working {
            working: Some(working),
            ..
        } = event
        {
            assert!(!working.waits, "{working:?}");
        }
    }
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    let kept = bench.app.conversation_messages(conversation).await.unwrap();
    assert_eq!(kept.last().unwrap().proposals, [made.id]);
    assert!(!bench.app.coach_is_unattended());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_of_a_look_runs_while_a_ride_does() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(600), answered("Never."))
        .events(Duration::from_millis(5), answered("After the ride."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    bench.start_ride().await;
    bench.turn().await;
    bench.quiet(Duration::from_secs(200)).await;
    assert_eq!(bench.messages().len(), 1);
    bench.end_ride().await;
    bench.turn().await;
    assert_eq!(
        bench.look(ride).await.unwrap().text.as_deref(),
        Some("After the ride.")
    );
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn the_look_s_conversation_can_be_asked_in() {
    let backend = ScriptedBackend::new().events(
        Duration::from_millis(5),
        vec![
            TurnEvent::Session("s-look".to_owned()),
            TurnEvent::Text("Good.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ],
    );
    let mut bench = Bench::new(backend).await;
    bench.save_ride(0).await;
    bench.turn().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    bench.send("Why?");
    bench.turn().await;
    let asked = bench.messages().pop().unwrap();
    assert!(!asked.contains("\nRider:\n"), "told already: {asked}");
    assert!(asked.ends_with("Why?"));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_is_a_turn_like_another_to_long_answers() {
    let backend = ScriptedBackend::new().events(Duration::from_millis(5), answered(&long()));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    let text = bench.look(ride).await.unwrap().text.unwrap();
    assert!(text.chars().count() <= 300 && text.ends_with('.'), "{text}");
    bench.shutdown().await;
}

#[tokio::test]
async fn a_look_that_was_made_stays_whatever_is_chosen_later() {
    let backend = ScriptedBackend::new().events(Duration::from_millis(5), answered("Well ridden."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    let made = bench.look(ride).await.unwrap();
    assert_eq!(made.state, LookWord::Ready);

    let app = &bench.app;
    let off = SettingValue::Bool(false);
    app.set_setting(COACH_LOOKS_AT_RIDES.spec.key, off)
        .await
        .unwrap();
    assert_eq!(bench.look(ride).await, Some(made.clone()));
    bench
        .app
        .choose_coach_provider("api-anthropic")
        .await
        .unwrap();
    assert_eq!(bench.look(ride).await, Some(made));
    let kept = bench.app.conversations().await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].ride, Some(ride));
}

fn signed_out() -> Vec<TurnEvent> {
    let failure = Failure::new(FailureKind::NotLoggedIn, "Not signed in.");
    vec![TurnEvent::Failed(failure)]
}

/// A look whose message found nobody signed in is made once the coach says that it is ready.
#[tokio::test(start_paused = true)]
async fn a_look_that_found_nobody_signed_in_is_made_once_somebody_is() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), signed_out())
        .events(Duration::from_millis(5), answered("Steady."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    bench.quiet(Duration::from_secs(60)).await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    assert_eq!(bench.messages().len(), 1);
    bench.command(ChatCommand::CheckStatus);
    bench.turn().await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Ready);
    assert_eq!(bench.messages().len(), 2);
    bench.shutdown().await;
}

/// One that says it is ready and then finds nobody signed in, over and over, is sent the look
/// twice and no more.
#[tokio::test(start_paused = true)]
async fn a_look_is_not_held_over_and_over() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), signed_out())
        .events(Duration::from_millis(5), signed_out());
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    // The coach says it is ready: the look is sent once more.
    bench.command(ChatCommand::CheckStatus);
    bench.turn().await;
    for _ in 0..3 {
        bench.command(ChatCommand::CheckStatus);
        bench.quiet(Duration::from_secs(60)).await;
    }
    assert_eq!(bench.messages().len(), 2);
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    bench.shutdown().await;
}

/// A look that found no coach is not spent: every later start tries it, while the ride is fresh.
#[tokio::test(start_paused = true)]
async fn a_look_missed_for_want_of_a_coach_is_made_at_a_later_start() {
    let missing = || {
        let failure = Failure::new(FailureKind::NotInstalled, "It is not there.");
        ScriptedBackend::new().with_status(Status::Unavailable(failure))
    };
    let mut bench = Bench::new(missing()).await;
    let ride = bench.save_ride(0).await;
    bench.quiet(Duration::from_secs(60)).await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    bench.shutdown().await;
    for _ in 0..2 {
        bench = bench.restarted(missing(), Duration::from_secs(600)).await;
        bench.quiet(Duration::from_secs(60)).await;
        bench.shutdown().await;
    }
    let ready = ScriptedBackend::new().events(Duration::from_millis(5), answered("Steady."));
    let mut bench = bench.restarted(ready, Duration::from_secs(600)).await;
    bench.turn().await;
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Ready);
    bench.shutdown().await;
}

/// A scripted coach that keeps what it is to be told if it has no memory of a conversation.
struct Noting(ScriptedBackend, Arc<Mutex<Vec<Option<String>>>>);

impl ChatBackend for Noting {
    fn start(&mut self, start: Start) {
        self.0.start(start);
    }

    fn send(&mut self, said: Said) -> Turn {
        self.1.lock().unwrap().push(said.if_forgotten.clone());
        self.0.send(said)
    }

    fn status(&mut self) -> Pin<Box<dyn Future<Output = Status> + Send>> {
        self.0.status()
    }

    fn shutdown(&mut self) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        self.0.shutdown()
    }
}

/// A conversation in which only the app has spoken has nothing to be told again: the first
/// message of a look carries no record, and what follows carries one.
#[tokio::test(start_paused = true)]
async fn a_conversation_that_only_the_app_spoke_in_is_not_told_again() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), answered("Steady."))
        .events(Duration::from_millis(5), answered("Yes."));
    let told = Arc::default();
    let noting = Noting(backend, Arc::clone(&told));
    let mut bench = Bench::with_backend(Box::new(noting)).await;
    bench.save_ride(0).await;
    bench.turn().await;
    assert_eq!(*told.lock().unwrap(), [None]);

    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Open {
        conversation,
        asked: true,
    });
    bench.send("And tomorrow?");
    bench.turn().await;
    let told = told.lock().unwrap()[1].clone().unwrap();
    assert!(told.contains("The app: "), "{told}");
    assert!(told.contains("You: \"Steady.\""), "{told}");
    bench.shutdown().await;
}
