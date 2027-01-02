//! Another coach is chosen while something of the former one's still runs. Whatever it is ends
//! or is let end, and the next thing that begins is the chosen one's. Both are scripted, on an
//! app with the demo data, in a time that the tests do not wait for. An installation and a
//! child that hangs are in `cards.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::look::LookWord;
use coach_chat::{
    CardStatus, ChatBackend, ChatCommand, ChatEvent, Desk, Failure, FailureKind, Presence,
    Provider, Said, ScriptedBackend, Sent, SignIn, SignInStep, Start, Status, Turn, TurnEvent,
    TurnOutcome,
};
use coach_core::model::{Change, Draft, ProfileEntry, ProfileValue};
use coach_mcp::Endpoint;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use common::{Bench, answered, proposing, said};

/// What a test decides of a coach, and what it was sent.
struct Hands {
    /// Each turn in order, with the time between its events; then one that is soon answered.
    turns: Vec<(Duration, Vec<TurnEvent>)>,
    sent: Mutex<Vec<Arc<Mutex<Vec<Sent>>>>>,
    /// Its program is found once this is so.
    is_found: AtomicBool,
    status: Mutex<Status>,
    /// It says how it stands while this is so.
    says: watch::Sender<bool>,
    /// How often it was asked itself to sign the rider in.
    sign_ins: AtomicUsize,
}

struct Coach(&'static str, Arc<Hands>);

impl Coach {
    fn new(id: &'static str, turns: Vec<(Duration, Vec<TurnEvent>)>) -> Self {
        let hands = Hands {
            turns,
            sent: Mutex::default(),
            is_found: AtomicBool::new(true),
            status: Mutex::new(Status::Ready {
                version: "1".to_owned(),
            }),
            says: watch::Sender::new(true),
            sign_ins: AtomicUsize::new(0),
        };
        Self(id, Arc::new(hands))
    }

    fn hands(&self) -> Arc<Hands> {
        Arc::clone(&self.1)
    }
}

impl Hands {
    fn messages(&self) -> Vec<String> {
        let each = self.sent.lock().unwrap();
        let sent = each.iter().flat_map(|one| one.lock().unwrap().clone());
        sent.filter_map(|sent| match sent {
            Sent::Message(text) => Some(text),
            _ => None,
        })
        .collect()
    }
}

impl Provider for Coach {
    fn id(&self) -> &str {
        self.0
    }

    fn name(&self) -> &str {
        self.0
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid"
    }

    fn look(&self) -> Presence {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while !self.1.is_found.load(Ordering::SeqCst) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        Presence::Present {
            program: None,
            version: None,
            is_found: false,
        }
    }

    fn backend(&self, _server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        let mut scripted = ScriptedBackend::new();
        for (apart, events) in &self.1.turns {
            scripted = scripted.events(*apart, events.clone());
        }
        let soon = || answered(&format!("From {}.", self.0));
        for _ in 0..4 {
            scripted = scripted.events(Duration::from_millis(5), soon());
        }
        self.1.sent.lock().unwrap().push(scripted.sent());
        Box::new(Playing {
            hands: self.hands(),
            scripted,
        })
    }
}

struct Playing {
    hands: Arc<Hands>,
    scripted: ScriptedBackend,
}

impl ChatBackend for Playing {
    fn start(&mut self, start: Start) {
        self.scripted.start(start);
    }

    fn send(&mut self, said: Said) -> Turn {
        self.scripted.send(said)
    }

    fn status(&mut self) -> Pin<Box<dyn Future<Output = Status> + Send>> {
        let hands = Arc::clone(&self.hands);
        Box::pin(async move {
            hands.says.subscribe().wait_for(|&says| says).await.unwrap();
            hands.status.lock().unwrap().clone()
        })
    }

    /// One that waits for the rider's browser, and takes five seconds to be given up.
    fn sign_in(&mut self) -> Option<SignIn> {
        self.hands.sign_ins.fetch_add(1, Ordering::SeqCst);
        let (steps, told) = mpsc::channel(4);
        let cancel = CancellationToken::new();
        let cancelled = cancel.clone();
        tokio::spawn(async move {
            cancelled.cancelled().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
            let _ = steps.send(SignInStep::Cancelled).await;
        });
        Some(SignIn {
            steps: told,
            cancel,
        })
    }

    fn shutdown(&mut self) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        self.scripted.shutdown()
    }
}

/// A desk with a former coach, who answers, and a chosen one; and the hands of both.
fn desk(former: Coach) -> (Desk, Arc<Hands>, Arc<Hands>) {
    let chosen = Coach::new("chosen", Vec::new());
    let hands = (former.hands(), chosen.hands());
    (
        Desk::new(vec![Arc::new(former), Arc::new(chosen)]),
        hands.0,
        hands.1,
    )
}

fn choose(bench: &Bench, id: &str) {
    bench.command(ChatCommand::SelectProvider { id: id.to_owned() });
}

/// Everything until the card of this coach, the one that is chosen, says that it is ready.
async fn until_ready(bench: &mut Bench, id: &str) {
    loop {
        if let ChatEvent::Providers(cards) = bench.next().await
            && cards.chosen == id
            && cards
                .cards
                .iter()
                .any(|card| card.id == id && card.status == CardStatus::Ready)
        {
            return;
        }
    }
}

/// Everything until the card of this coach, the one that is chosen, says that the rider is
/// signing in to it.
async fn until_signing_in(bench: &mut Bench, id: &str) {
    loop {
        if let ChatEvent::Providers(cards) = bench.next().await
            && cards.chosen == id
            && cards
                .cards
                .iter()
                .any(|card| card.id == id && card.status == CardStatus::SigningIn)
        {
            return;
        }
    }
}

fn outcome(events: &[ChatEvent]) -> TurnOutcome {
    match events.last() {
        Some(ChatEvent::TurnEnded { outcome, .. }) => *outcome,
        other => panic!("{other:?}"),
    }
}

fn answer(events: &[ChatEvent]) -> String {
    said(events).last().unwrap().1.clone()
}

/// The rider writes while a look of the former coach's runs: the look is stopped and his
/// message begins in the same breath. It goes to the coach he has chosen; so does the look,
/// which is made again once he has done.
#[tokio::test(start_paused = true)]
async fn a_message_that_cuts_a_look_goes_to_the_chosen_coach_and_so_does_the_look() {
    let look = (Duration::from_secs(600), answered("Never."));
    let (desk, former, chosen) = desk(Coach::new("former", vec![look]));
    let mut bench = Bench::with_desk(&desk).await;
    let ride = bench.save_ride(0).await;
    bench.until_working().await;
    choose(&bench, "chosen");
    until_ready(&mut bench, "chosen").await;
    // The choice alone stops nothing.
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);

    bench.send("Hi");
    assert_eq!(outcome(&bench.turn().await), TurnOutcome::Cancelled);
    assert_eq!(answer(&bench.turn().await), "From chosen.");
    assert_eq!((former.messages().len(), chosen.messages().len()), (1, 1));
    assert_eq!(bench.look(ride).await.unwrap().state, LookWord::Writing);

    assert_eq!(outcome(&bench.turn().await), TurnOutcome::Answered);
    assert_eq!((former.messages().len(), chosen.messages().len()), (1, 2));
    assert!(chosen.messages()[1].contains("The app asks you, not the rider: "));
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.text.as_deref(), Some("From chosen."));
    bench.shutdown().await;
}

/// A look falls due and the former coach is asked whether it can be talked to; before it says
/// that it cannot, another has taken over, who can.
#[tokio::test(start_paused = true)]
async fn a_look_that_falls_due_is_made_by_the_chosen_coach_whatever_the_former_says() {
    let (desk, former, chosen) = desk(Coach::new("former", Vec::new()));
    let mut bench = Bench::with_desk(&desk).await;
    bench.command(ChatCommand::ListProviders);
    until_ready(&mut bench, "former").await;
    former.says.send_replace(false);
    let limit = Failure::new(FailureKind::UsageLimit, "You have reached the limit.");
    *former.status.lock().unwrap() = Status::Unavailable(limit);
    let ride = bench.save_ride(0).await;
    bench.quiet(Duration::from_secs(1)).await;
    choose(&bench, "chosen");
    until_ready(&mut bench, "chosen").await;
    former.says.send_replace(true);

    assert_eq!(outcome(&bench.turn().await), TurnOutcome::Answered);
    assert_eq!((former.messages().len(), chosen.messages().len()), (0, 1));
    let look = bench.look(ride).await.unwrap();
    assert_eq!(look.text.as_deref(), Some("From chosen."));
    bench.shutdown().await;
}

/// A ride ends the former coach's look, with nothing said that would have the chosen one take
/// over. Once the ride is over the chosen one is asked, not the former, who cannot be talked to.
#[tokio::test(start_paused = true)]
async fn a_look_that_a_ride_has_cut_is_made_by_the_chosen_coach() {
    let look = (Duration::from_secs(600), answered("Never."));
    let (desk, former, chosen) = desk(Coach::new("former", vec![look]));
    let mut bench = Bench::with_desk(&desk).await;
    bench.save_ride(0).await;
    bench.until_working().await;
    choose(&bench, "chosen");
    until_ready(&mut bench, "chosen").await;
    let limit = Failure::new(FailureKind::UsageLimit, "You have reached the limit.");
    *former.status.lock().unwrap() = Status::Unavailable(limit);
    bench.start_ride().await;
    assert_eq!(outcome(&bench.turn().await), TurnOutcome::Cancelled);
    bench.end_ride().await;
    assert_eq!(outcome(&bench.turn().await), TurnOutcome::Answered);
    assert_eq!((former.messages().len(), chosen.messages().len()), (1, 1));
    bench.shutdown().await;
}

/// The sign-in of the coach that is left is over with the choice, however long its program
/// takes to end: it keeps neither the next message nor the next sign-in from the chosen one.
#[tokio::test(start_paused = true)]
async fn a_sign_in_of_the_former_coach_s_keeps_nothing_from_the_chosen_one() {
    let (desk, former, chosen) = desk(Coach::new("former", Vec::new()));
    let mut bench = Bench::with_desk(&desk).await;
    // Both are known to be ready.
    for id in ["former", "chosen", "former"] {
        choose(&bench, id);
        until_ready(&mut bench, id).await;
    }
    bench.command(ChatCommand::SignIn);
    until_signing_in(&mut bench, "former").await;
    choose(&bench, "chosen");
    bench.send("Hi");
    let events = bench.turn().await;
    let ends = |events: &[ChatEvent]| {
        let given_up = ChatEvent::SignInEnded { cancelled: true };
        events.iter().filter(|event| **event == given_up).count()
    };
    assert_eq!(
        (answer(&events), ends(&events)),
        ("From chosen.".to_owned(), 1)
    );
    assert_eq!((former.messages().len(), chosen.messages().len()), (0, 1));

    choose(&bench, "former");
    until_ready(&mut bench, "former").await;
    bench.command(ChatCommand::SignIn);
    until_signing_in(&mut bench, "former").await;
    choose(&bench, "chosen");
    bench.command(ChatCommand::SignIn);
    until_signing_in(&mut bench, "chosen").await;
    // The card says whom the chat meant; each was asked itself, and no other in its place.
    let asked = [&former, &chosen].map(|one| one.sign_ins.load(Ordering::SeqCst));
    assert_eq!(asked, [2, 1]);
    // What the former's says at last ends nothing of the chosen one's.
    assert_eq!(ends(&bench.quiet(Duration::from_secs(60)).await), 0);
    bench.shutdown().await;
}

/// The chat has only begun, and the coach's program is still looked for: what the rider has
/// sent waits for it. He chooses another meanwhile, who is ready: that one is told.
#[tokio::test(start_paused = true)]
async fn a_message_that_waits_for_the_start_goes_to_the_coach_chosen_meanwhile() {
    let (desk, former, chosen) = desk(Coach::new("former", Vec::new()));
    former.is_found.store(false, Ordering::SeqCst);
    let mut bench = Bench::with_desk(&desk).await;
    bench.send("Hi");
    choose(&bench, "chosen");
    until_ready(&mut bench, "chosen").await;
    former.is_found.store(true, Ordering::SeqCst);
    assert_eq!(answer(&bench.turn().await), "From chosen.");
    assert_eq!((former.messages().len(), chosen.messages().len()), (0, 1));
    bench.shutdown().await;
}

/// The former coach waits for the rider's answer to a proposal. It is given it, and ends its
/// turn with it; his next words are for the chosen one.
#[tokio::test(start_paused = true)]
async fn a_proposal_that_waits_is_answered_to_the_coach_who_made_it() {
    let proposal = (Duration::from_secs(30), proposing("As you wish."));
    let (desk, former, chosen) = desk(Coach::new("former", vec![proposal]));
    let mut bench = Bench::with_desk(&desk).await;
    bench.send("Hi");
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
    let made = bench.app.propose_as_coach(draft).await.unwrap();
    choose(&bench, "chosen");
    until_ready(&mut bench, "chosen").await;
    bench.command(ChatCommand::Answer {
        proposal: made.id,
        words: "Not this week.".to_owned(),
        at: None,
    });
    let events = bench.turn().await;
    assert!(events.contains(&ChatEvent::Answered {
        proposal: made.id,
        taken: true,
        conversation: None,
    }));
    assert_eq!(answer(&events), "As you wish.");
    assert_eq!((former.messages().len(), chosen.messages().len()), (1, 0));

    bench.send("And now?");
    assert_eq!(answer(&bench.turn().await), "From chosen.");
    assert_eq!((former.messages().len(), chosen.messages().len()), (1, 1));
    bench.shutdown().await;
}
