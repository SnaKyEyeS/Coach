//! What an independent reader tried on the looks at rides that wait for a coach, before the
//! app's own agent became the only one. The coach is scripted; what it says of itself is the
//! test's to change. A test that is ignored shows a finding that is open.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::look::LookWord;
use coach_chat::{
    ChatBackend, ChatCommand, ChatEvent, Desk, Failure, FailureKind, Presence, Provider, Said,
    ScriptedBackend, Sent, Start, Status, Turn, TurnEvent,
};
use coach_core::model::settings::{COACH_LOOKS_AT_RIDES, SettingValue};
use coach_core::model::{Id, Ride, Speaker};
use coach_mcp::Endpoint;

use common::{Bench, answered};

const A_WHILE: Duration = Duration::from_secs(300);

/// A coach of the test's: how it stands, and what it was sent.
struct Coach {
    status: Mutex<Status>,
    sent: Mutex<Vec<Arc<Mutex<Vec<Sent>>>>>,
    turns: Vec<Vec<TurnEvent>>,
}

fn ready() -> Status {
    Status::Ready {
        version: "1".to_owned(),
    }
}

fn missing() -> Status {
    Status::Unavailable(Failure::new(FailureKind::NotInstalled, "It is not there."))
}

impl Coach {
    fn absent(turns: Vec<Vec<TurnEvent>>) -> Arc<Self> {
        Arc::new(Self {
            status: Mutex::new(missing()),
            sent: Mutex::default(),
            turns,
        })
    }

    fn is_now(&self, status: Status) {
        *self.status.lock().unwrap() = status;
    }

    /// How many messages it was sent, each of which is an answer of the rider's allowance.
    fn messages(&self) -> usize {
        let each = self.sent.lock().unwrap();
        let all = each.iter().flat_map(|one| one.lock().unwrap().clone());
        all.filter(|sent| matches!(sent, Sent::Message(_))).count()
    }
}

struct Offered(Arc<Coach>);

impl Provider for Offered {
    fn id(&self) -> &str {
        "coach"
    }

    fn name(&self) -> &str {
        "Coach"
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid"
    }

    fn look(&self) -> Presence {
        Presence::Present {
            program: None,
            version: None,
            is_found: false,
        }
    }

    fn backend(&self, _server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        let mut scripted = ScriptedBackend::new();
        for events in &self.0.turns {
            scripted = scripted.events(Duration::from_millis(5), events.clone());
        }
        for _ in 0..12 {
            scripted = scripted.events(Duration::from_millis(5), answered("Steady."));
        }
        self.0.sent.lock().unwrap().push(scripted.sent());
        Box::new(Playing(Arc::clone(&self.0), scripted))
    }
}

struct Playing(Arc<Coach>, ScriptedBackend);

impl ChatBackend for Playing {
    fn start(&mut self, start: Start) {
        self.1.start(start);
    }

    fn send(&mut self, said: Said) -> Turn {
        self.1.send(said)
    }

    fn status(&mut self) -> Pin<Box<dyn Future<Output = Status> + Send>> {
        let status = self.0.status.lock().unwrap().clone();
        Box::pin(std::future::ready(status))
    }

    fn shutdown(&mut self) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        self.1.shutdown()
    }
}

async fn bench(coach: &Arc<Coach>) -> Bench {
    Bench::with_desk(&Desk::new(vec![Arc::new(Offered(Arc::clone(coach)))])).await
}

/// The coach is there from now on, and the app hears of it.
async fn comes(bench: &mut Bench, coach: &Coach) {
    coach.is_now(ready());
    bench.command(ChatCommand::CheckStatus);
    passes(bench, A_WHILE).await;
}

/// Lets so much time go by, whatever happens in it.
async fn passes(bench: &mut Bench, time: Duration) {
    let end = tokio::time::Instant::now() + time;
    while tokio::time::timeout_at(end, bench.events.recv())
        .await
        .is_ok()
    {}
}

async fn state(bench: &Bench, ride: Id<Ride>) -> Option<LookWord> {
    bench.look(ride).await.map(|look| look.state)
}

/// Rides ridden with no coach: the day he comes, one look is made, of the latest.
#[tokio::test(start_paused = true)]
async fn rides_without_a_coach_cost_one_look_when_he_comes() {
    let coach = Coach::absent(Vec::new());
    let mut bench = bench(&coach).await;
    let mut rides = Vec::new();
    for back in (0..10).rev() {
        rides.push(bench.save_ride(back).await);
        passes(&mut bench, Duration::from_secs(1)).await;
    }
    for ride in &rides {
        assert_eq!(state(&bench, *ride).await, Some(LookWord::Failed));
    }
    comes(&mut bench, &coach).await;
    assert_eq!(coach.messages(), 1);
    for (number, ride) in rides.iter().enumerate() {
        let made = number == rides.len() - 1;
        let wanted = if made {
            LookWord::Ready
        } else {
            LookWord::Failed
        };
        assert_eq!(state(&bench, *ride).await, Some(wanted), "{number}");
    }
    // Nor one more each time he is asked how he stands.
    for _ in 0..3 {
        comes(&mut bench, &coach).await;
    }
    assert_eq!(coach.messages(), 1);
    bench.shutdown().await;
}

/// The same over starts of the app: one look, of the latest, and no more at each start.
#[tokio::test(start_paused = true)]
async fn rides_without_a_coach_cost_one_look_over_many_starts() {
    let absent = || ScriptedBackend::new().with_status(missing());
    let mut bench = Bench::new(absent()).await;
    for back in (0..4).rev() {
        bench.save_ride(back).await;
        passes(&mut bench, Duration::from_secs(1)).await;
    }
    bench.shutdown().await;
    let mut messages = 0;
    for _ in 0..3 {
        let ready = ScriptedBackend::new().events(Duration::from_millis(5), answered("Steady."));
        bench = bench.restarted(ready, Duration::from_secs(600)).await;
        passes(&mut bench, A_WHILE).await;
        messages += bench.messages().len();
        bench.shutdown().await;
    }
    assert_eq!(messages, 1);
}

/// What a held look may cost: one that reaches the coach and fails is tried once more, at the
/// next start, and then never again by itself.
#[tokio::test(start_paused = true)]
async fn a_held_look_that_fails_is_tried_once_more_and_no_more() {
    let absent = ScriptedBackend::new().with_status(missing());
    let mut bench = Bench::new(absent).await;
    bench.save_ride(0).await;
    passes(&mut bench, A_WHILE).await;
    bench.shutdown().await;
    let mut messages = 0;
    for _ in 0..4 {
        let fails = Failure::new(FailureKind::Service, "Cannot be reached.");
        let failing = ScriptedBackend::new().events(
            Duration::from_millis(5),
            vec![TurnEvent::Text("It".to_owned()), TurnEvent::Failed(fails)],
        );
        bench = bench.restarted(failing, Duration::from_secs(600)).await;
        passes(&mut bench, A_WHILE).await;
        messages += bench.messages().len();
        bench.shutdown().await;
    }
    assert!((1..=2).contains(&messages), "{messages}");
}

/// The ride is deleted while its look is held: nothing is asked.
#[tokio::test(start_paused = true)]
async fn a_ride_deleted_while_its_look_is_held_is_not_asked_about() {
    let coach = Coach::absent(Vec::new());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    passes(&mut bench, Duration::from_secs(1)).await;
    bench.app.delete_ride(ride).await.unwrap();
    passes(&mut bench, Duration::from_secs(1)).await;
    comes(&mut bench, &coach).await;
    assert_eq!(coach.messages(), 0);
    bench.shutdown().await;
}

/// The coach comes after more than a day, in an app that stayed open: the look is not made by
/// itself, and the rider can still have it.
#[tokio::test(start_paused = true)]
async fn a_look_held_past_the_day_is_not_made_by_itself() {
    let coach = Coach::absent(Vec::new());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    passes(&mut bench, Duration::from_secs(1)).await;
    bench.advance(Duration::from_secs(25 * 3600));
    comes(&mut bench, &coach).await;
    assert_eq!(coach.messages(), 0);
    assert_eq!(state(&bench, ride).await, Some(LookWord::Failed));
    bench.command(ChatCommand::LookAgain { ride });
    passes(&mut bench, A_WHILE).await;
    assert_eq!(coach.messages(), 1);
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    bench.shutdown().await;
}

/// Looking switched off while a look is held, and on again: off means off.
#[tokio::test(start_paused = true)]
async fn a_held_look_is_given_up_with_the_setting() {
    let coach = Coach::absent(Vec::new());
    let mut bench = bench(&coach).await;
    bench.save_ride(0).await;
    passes(&mut bench, Duration::from_secs(1)).await;
    for on in [false, true] {
        let key = COACH_LOOKS_AT_RIDES.spec.key;
        let value = SettingValue::Bool(on);
        bench.app.set_setting(key, value).await.unwrap();
        passes(&mut bench, Duration::from_secs(1)).await;
    }
    comes(&mut bench, &coach).await;
    assert_eq!(coach.messages(), 0);
    bench.shutdown().await;
}

/// A look that a message of the rider's has broken off, whose coach is then gone, and who comes
/// back: the ride has one conversation, not one for each try.
#[tokio::test(start_paused = true)]
async fn a_look_that_is_held_after_it_was_broken_off_keeps_its_conversation() {
    let slow = vec![TurnEvent::Text("It was".to_owned()); 20_000];
    let coach = Coach::absent(vec![slow]);
    coach.is_now(ready());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    bench.send("Hi");
    passes(&mut bench, Duration::from_secs(5)).await;
    coach.is_now(missing());
    passes(&mut bench, A_WHILE).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Failed));
    comes(&mut bench, &coach).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    let conversations = bench.app.conversations().await.unwrap();
    let of_the_ride = conversations.iter().filter(|one| one.ride == Some(ride));
    let titles: Vec<_> = of_the_ride.map(|one| one.title.clone()).collect();
    bench.shutdown().await;
    assert_eq!(titles.len(), 1, "{titles:?}");
}

/// The coach comes while the rider talks: he is answered first, and the held look is made once.
#[tokio::test(start_paused = true)]
async fn a_held_look_gives_way_to_the_rider_and_is_made_once() {
    let coach = Coach::absent(Vec::new());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    passes(&mut bench, Duration::from_secs(1)).await;
    coach.is_now(ready());
    bench.command(ChatCommand::CheckStatus);
    bench.send("Hi");
    let mut answers = 0;
    let end = tokio::time::Instant::now() + A_WHILE;
    while let Ok(event) = tokio::time::timeout_at(end, bench.events.recv()).await {
        answers += usize::from(matches!(event, Some(ChatEvent::TurnEnded { .. })));
    }
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    // The rider's, the look's, and at most one look that he broke off.
    assert!(
        coach.messages() <= 3 && answers >= 2,
        "{}",
        coach.messages()
    );
    bench.shutdown().await;
}

// What a second reader tried of a look that keeps its conversation.

/// The rider writes in the conversation of the look that runs, which breaks it off.
async fn answers_in_it(bench: &mut Bench, ride: Id<Ride>, text: &str) {
    let conversations = bench.app.conversations().await.unwrap();
    let its = conversations.iter().find(|one| one.ride == Some(ride));
    let conversation = its.unwrap().id;
    bench.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    bench.send(text);
    passes(bench, Duration::from_secs(5)).await;
}

/// The conversations of a ride, with who said what in them.
async fn of_the_ride(bench: &Bench, ride: Id<Ride>) -> Vec<Vec<(Speaker, String)>> {
    let conversations = bench.app.conversations().await.unwrap();
    let mut all = Vec::new();
    for one in conversations.iter().filter(|one| one.ride == Some(ride)) {
        let messages = bench.app.conversation_messages(one.id).await.unwrap();
        let said = messages.into_iter().map(|one| (one.speaker, one.text));
        all.push(said.collect());
    }
    all
}

/// Broken off before the coach had said a word, and the coach then gone: the conversation of the
/// look goes, the ride says that it was not looked at, and the next try makes one anew.
#[tokio::test(start_paused = true)]
async fn a_look_broken_off_before_a_word_leaves_no_conversation_and_is_made() {
    // Long in thought.
    let silent = vec![TurnEvent::Text(String::new()); 20_000];
    let coach = Coach::absent(vec![silent]);
    coach.is_now(ready());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    passes(&mut bench, Duration::from_secs(5)).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Writing));
    bench.send("Hi");
    passes(&mut bench, Duration::from_secs(5)).await;
    coach.is_now(missing());
    passes(&mut bench, A_WHILE).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Failed));
    assert_eq!(of_the_ride(&bench, ride).await.len(), 0);
    comes(&mut bench, &coach).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    let all = of_the_ride(&bench, ride).await;
    bench.shutdown().await;
    assert_eq!(all.len(), 1, "{all:?}");
}

/// The rider answers in the conversation of the look he has broken off, the coach goes, and comes
/// back: what both had said stays, in its order, and the look follows it.
#[tokio::test(start_paused = true)]
async fn what_was_said_in_a_look_s_conversation_stays_when_it_is_made_again() {
    let slow = vec![TurnEvent::Text("It was".to_owned()); 20_000];
    let coach = Coach::absent(vec![slow]);
    coach.is_now(ready());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    passes(&mut bench, Duration::from_secs(1)).await;
    answers_in_it(&mut bench, ride, "My legs were bad.").await;
    let before = of_the_ride(&bench, ride).await;
    coach.is_now(missing());
    passes(&mut bench, A_WHILE).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Failed));
    assert_eq!(of_the_ride(&bench, ride).await, before);
    comes(&mut bench, &coach).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    let after = of_the_ride(&bench, ride).await;
    bench.shutdown().await;
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].starts_with(&before[0]), "{after:?}");
    // Of a look that was broken off no half sentence is kept; his answer to the rider is.
    assert!(before[0].contains(&(Speaker::Coach, "Steady.".to_owned())));
    assert!(before[0].contains(&(Speaker::Rider, "My legs were bad.".to_owned())));
    assert_eq!(after[0].len(), before[0].len() + 1, "{after:?}");
}

/// A look in whose conversation the rider has written gives way to a newer ride's, and is asked
/// for later: one conversation for the ride as well.
#[tokio::test(start_paused = true)]
#[ignore = "switch, second read, small: a look that gives way to a newer ride leaves its first conversation"]
async fn a_look_that_gave_way_to_a_newer_ride_keeps_its_conversation() {
    let slow = vec![TurnEvent::Text("It was".to_owned()); 20_000];
    let coach = Coach::absent(vec![slow]);
    coach.is_now(ready());
    let mut bench = bench(&coach).await;
    let ride = bench.save_ride(1).await;
    bench.until_working().await;
    passes(&mut bench, Duration::from_secs(1)).await;
    answers_in_it(&mut bench, ride, "My legs were bad.").await;
    bench.save_ride(0).await;
    passes(&mut bench, A_WHILE).await;
    bench.command(ChatCommand::LookAgain { ride });
    passes(&mut bench, A_WHILE).await;
    assert_eq!(state(&bench, ride).await, Some(LookWord::Ready));
    let all = of_the_ride(&bench, ride).await;
    bench.shutdown().await;
    assert_eq!(all.len(), 1, "{all:?}");
}
