//! What the rider did holds, and a look never says something untrue of itself: the cures
//! of what a try-out of the looks found.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::look::LookWord;
use coach_app_core::open_page::OpenPage;
use coach_chat::{ChatCommand, ChatEvent, Failure, FailureKind, ScriptedBackend, TurnEvent};
use coach_core::model::settings::{COACH_FREEDOM, COACH_LOOKS_AT_RIDES, SettingValue};
use coach_core::model::{
    Change, Draft, EntityLink, Id, LogEntry, PlannedSession, ProfileEntry, ProfileValue, Proposal,
    ProposalStatus, Source, Speaker,
};

use common::{Bench, answered, proposing};

const MS: Duration = Duration::from_millis(5);
const HOUR: Duration = Duration::from_secs(3600);

fn never() -> ScriptedBackend {
    ScriptedBackend::new().events(Duration::from_secs(600), answered("Never."))
}

fn draft(change: Change) -> Draft {
    Draft {
        changes: vec![change],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

fn new_ftp(bench: &Bench) -> Draft {
    draft(Change::SetProfile(ProfileEntry {
        from: bench.app.day_now(),
        value: ProfileValue::Ftp(222),
        note: String::new(),
    }))
}

async fn switch(bench: &Bench, on: bool) {
    let value = SettingValue::Bool(on);
    let key = COACH_LOOKS_AT_RIDES.spec.key;
    bench.app.set_setting(key, value).await.unwrap();
}

/// The proposal of a look, once the look is over, and the look's conversation.
async fn look_with_a_proposal(
    bench: &mut Bench,
) -> (Id<Proposal>, Id<coach_core::model::Conversation>) {
    bench.save_ride(0).await;
    bench.until_working().await;
    let made = bench.app.propose_as_coach(new_ftp(bench)).await.unwrap();
    bench.turn().await;
    (made.id, bench.app.conversations().await.unwrap()[0].id)
}

fn answer(proposal: Id<Proposal>, words: &str) -> ChatCommand {
    ChatCommand::Answer {
        proposal,
        words: words.to_owned(),
        at: None,
    }
}

async fn answered_event(bench: &mut Bench) -> (bool, Option<Id<coach_core::model::Conversation>>) {
    loop {
        if let ChatEvent::Answered {
            taken,
            conversation,
            ..
        } = bench.next().await
        {
            return (taken, conversation);
        }
    }
}

fn declined(bench: &Bench, id: Id<Proposal>) -> bool {
    let state = bench.app.proposals().latest();
    state
        .find(id)
        .is_some_and(|card| card.status == ProposalStatus::Declined)
}

#[tokio::test(start_paused = true)]
async fn words_to_a_proposal_of_a_look_are_sent_in_its_conversation() {
    let backend = ScriptedBackend::new()
        .events(Duration::from_secs(5), proposing("One change."))
        .events(MS, answered("Then not."))
        .events(MS, answered("Yes."));
    let mut bench = Bench::new(backend).await;
    let (proposal, conversation) = look_with_a_proposal(&mut bench).await;
    bench.command(ChatCommand::New);
    bench.command(answer(proposal, "  Not before the test. "));
    assert_eq!(answered_event(&mut bench).await, (true, Some(conversation)));
    bench.turn().await;
    let kept = bench.app.conversation_messages(conversation).await.unwrap();
    let [.., rider, coach] = &kept[..] else {
        panic!("{kept:?}")
    };
    assert_eq!(
        (rider.speaker, &*rider.text),
        (Speaker::Rider, "Not before the test.")
    );
    assert_eq!(coach.text, "Then not.");
    let sent = bench.messages().pop().unwrap();
    assert!(
        sent.contains("The rider's message is their answer to your proposal"),
        "{sent}"
    );
    assert!(sent.ends_with("Not before the test."), "{sent}");
    assert!(declined(&bench, proposal));
    // Heard: not told again.
    bench.command(ChatCommand::New);
    bench.send("And?");
    bench.turn().await;
    let next = bench.messages().pop().unwrap();
    assert!(!next.contains("Not before the test."), "{next}");
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn declining_without_words_sends_nothing() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(5), proposing("One change."));
    let mut bench = Bench::new(backend).await;
    let (proposal, _) = look_with_a_proposal(&mut bench).await;
    bench.command(answer(proposal, " "));
    assert_eq!(answered_event(&mut bench).await, (true, None));
    bench.quiet(Duration::from_secs(300)).await;
    assert_eq!(bench.messages().len(), 1);
    assert!(declined(&bench, proposal));
    bench.shutdown().await;
}

/// One made outside the chat has no conversation: the words go with the next message.
#[tokio::test(start_paused = true)]
async fn words_to_a_proposal_of_no_conversation_are_told_once() {
    let backend = ScriptedBackend::new()
        .events(MS, answered("Right."))
        .events(MS, answered("Fine."));
    let mut bench = Bench::new(backend).await;
    let made = bench.app.propose_as_coach(new_ftp(&bench)).await.unwrap();
    bench.command(answer(made.id, "Too soon."));
    assert_eq!(answered_event(&mut bench).await, (true, None));
    bench.quiet(Duration::from_secs(60)).await;
    assert!(bench.messages().is_empty());
    bench.send("Hi");
    bench.turn().await;
    assert!(bench.messages().pop().unwrap().contains("Too soon."));
    bench.command(ChatCommand::New);
    bench.send("Again");
    bench.turn().await;
    assert!(!bench.messages().pop().unwrap().contains("Too soon."));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn words_the_coach_waits_for_are_not_sent_as_a_message() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(5), proposing("Done."));
    let mut bench = Bench::new(backend).await;
    bench.send("Well?");
    while !matches!(bench.next().await, ChatEvent::ToolStarted { .. }) {}
    let made = bench.app.propose_as_coach(new_ftp(&bench)).await.unwrap();
    bench.command(answer(made.id, "No."));
    assert_eq!(answered_event(&mut bench).await, (true, None));
    bench.turn().await;
    bench.quiet(Duration::from_secs(60)).await;
    assert_eq!(bench.messages().len(), 1);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn words_are_not_taken_while_the_rider_is_being_answered() {
    let mut bench = Bench::new(never()).await;
    let made = bench.app.propose_as_coach(new_ftp(&bench)).await.unwrap();
    bench.send("Well?");
    bench.until_working().await;
    bench.command(answer(made.id, "No."));
    assert_eq!(answered_event(&mut bench).await, (false, None));
    assert!(!declined(&bench, made.id));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn switched_off_while_a_look_runs_it_is_stopped_and_not_made_later() {
    let mut bench = Bench::new(never()).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    switch(&bench, false).await;
    bench.turn().await;
    assert_eq!(bench.look(ride).await, None);
    assert_eq!(bench.app.conversations().await.unwrap(), Vec::new());
    switch(&bench, true).await;
    bench.quiet(Duration::from_secs(600)).await;
    assert_eq!(bench.look(ride).await, None);
    assert_eq!(bench.messages().len(), 1);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_deleted_while_its_look_runs_stops_it() {
    let mut bench = Bench::new(never()).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.app.delete_ride(ride).await.unwrap();
    bench.turn().await;
    bench.quiet(Duration::from_secs(300)).await;
    assert_eq!(bench.messages().len(), 1);
    // Its conversation stays.
    assert_eq!(bench.app.conversations().await.unwrap()[0].id, conversation);
    let note = LogEntry {
        date: bench.app.day_now(),
        text: "Late.".to_owned(),
        links: vec![EntityLink::Ride(ride)],
    };
    assert!(bench.app.add_log_entry(Source::Coach, note).await.is_err());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_deleted_while_its_look_waits_is_not_looked_at() {
    let backend = never().events(MS, answered("To you."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    bench.send("Hi");
    bench.turn().await;
    bench.turn().await;
    bench.app.delete_ride(ride).await.unwrap();
    bench.quiet(Duration::from_secs(300)).await;
    assert_eq!(bench.messages().len(), 2);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn deleting_the_conversation_of_a_look_that_runs_gives_the_look_up() {
    let mut bench = Bench::new(never()).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Delete { conversation });
    bench.turn().await;
    bench.quiet(Duration::from_secs(300)).await;
    assert_eq!(bench.look(ride).await, None);
    assert_eq!(bench.app.conversations().await.unwrap(), Vec::new());
    assert_eq!(bench.messages().len(), 1);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_look_that_is_ready_keeps_its_text_without_its_conversation() {
    let backend = ScriptedBackend::new().events(MS, answered("Good."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;
    bench.command(ChatCommand::Delete { conversation });
    bench.quiet(Duration::from_secs(5)).await;
    let look = bench.look(ride).await.unwrap();
    assert_eq!((look.text.as_deref(), look.ask), (Some("Good."), None));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn in_a_look_the_coach_only_proposes_whatever_its_freedom() {
    for freedom in ["nothing", "sessions", "plan"] {
        let mut bench = Bench::new(never()).await;
        let value = SettingValue::Text(freedom.to_owned());
        let key = COACH_FREEDOM.spec.key;
        bench.app.set_setting(key, value).await.unwrap();
        bench.save_ride(0).await;
        bench.until_working().await;
        let tomorrow = bench.app.day_now().tomorrow().unwrap();
        let session = PlannedSession::new(tomorrow, "Easy spin");
        let change = draft(Change::CreateSession(session));
        let made = bench.app.propose_as_coach(change).await.unwrap();
        assert_eq!(made.status, ProposalStatus::Pending, "{freedom}");
        bench.shutdown().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_look_s_conversation_is_the_rider_s_only_once_he_takes_it_up() {
    let backend = ScriptedBackend::new()
        .events(MS, answered("Good."))
        .events(MS, answered("Yes."));
    let mut bench = Bench::new(backend).await;
    bench.save_ride(0).await;
    bench.turn().await;
    let line = bench.app.conversations().await.unwrap()[0].clone();
    assert!(!line.riders_own);
    // Read from the list, it is not; asked about, it is.
    for (asked, is_his) in [(false, false), (true, true)] {
        bench.command(ChatCommand::New);
        bench.command(ChatCommand::Open {
            conversation: line.id,
            asked,
        });
        bench.quiet(Duration::from_secs(5)).await;
        let now = bench.app.conversations().await.unwrap()[0].clone();
        assert_eq!(now.riders_own, is_his);
    }
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn writing_in_a_look_s_conversation_makes_it_the_rider_s() {
    let backend = ScriptedBackend::new()
        .events(MS, answered("Good."))
        .events(MS, answered("Yes."));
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
    assert!(bench.app.conversations().await.unwrap()[0].riders_own);
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn what_the_drawer_was_opened_to_ask_about_goes_with_the_next_message_only() {
    let backend = ScriptedBackend::new()
        .events(MS, answered("One."))
        .events(MS, answered("Two."));
    let mut bench = Bench::new(backend).await;
    let ride = bench.recent_ride(0).await;
    let page = |name: &str, id: Option<String>| OpenPage {
        page: name.to_owned(),
        id,
    };
    bench.command(ChatCommand::AskAbout {
        subject: page("ride", Some(ride.to_string())),
    });
    let workouts = Some(page("workouts", None));
    bench.command(ChatCommand::Looking {
        at: workouts.clone(),
    });
    for text in ["How was it?", "And the next?"] {
        bench.command(ChatCommand::Send {
            text: text.to_owned(),
            at: workouts.clone(),
        });
        bench.turn().await;
    }
    let [first, second] = &bench.messages()[..] else {
        panic!("two messages")
    };
    assert!(first.contains("looking at: the ride "), "{first}");
    assert!(second.contains("looking at: the Workouts page"), "{second}");
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_the_look_did_not_make_is_not_in_its_conversation() {
    let backend = ScriptedBackend::new().events(Duration::from_secs(5), answered("Good."));
    let mut bench = Bench::new(backend).await;
    let (_, conversation) = look_with_a_proposal(&mut bench).await;
    let kept = bench.app.conversation_messages(conversation).await.unwrap();
    assert!(kept.iter().all(|one| one.proposals.is_empty()), "{kept:?}");
    bench.shutdown().await;
}

/// Asked for by the rider, a look that fails is not tried again by itself.
#[tokio::test(start_paused = true)]
async fn a_look_the_rider_asked_for_is_not_tried_again_by_itself() {
    let failing = || {
        let failure = Failure::new(FailureKind::Service, "The coach cannot be reached.");
        ScriptedBackend::new().events(MS, vec![TurnEvent::Failed(failure)])
    };
    let mut bench = Bench::new(failing().events(MS, answered(""))).await;
    let ride = bench.save_ride(0).await;
    bench.turn().await;
    bench.command(ChatCommand::LookAgain { ride });
    bench.turn().await;
    bench.shutdown().await;
    let mut bench = bench.restarted(ScriptedBackend::new(), HOUR).await;
    bench.quiet(Duration::from_secs(60)).await;
    assert!(bench.messages().is_empty(), "{:?}", bench.messages());
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Failed);
    bench.shutdown().await;
}
