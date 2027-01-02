//! A chat with a scripted backend on an app with the demo data, and a clock the test can
//! put forward.

// Each test file uses a part of it.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::look::CoachLook;
use coach_app_core::ride::{RideAction, RideStage};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{Chat, ChatCommand, ChatEvent, Desk, ScriptedBackend, Sent, TurnEvent, Usage};
use coach_core::model::{Id, Ride, Speaker};
use coach_mcp::Endpoint;
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

/// How far the clock of the app is ahead of the computer's, in seconds; behind it if
/// negative.
type Ahead = Arc<Mutex<i64>>;

pub struct Bench {
    pub app: App,
    chat: Option<Chat>,
    pub events: UnboundedReceiver<ChatEvent>,
    pub sent: Arc<Mutex<Vec<Sent>>>,
    ahead: Ahead,
    pub root: TempDir,
}

fn attach(root: &TempDir, ahead: &Ahead) -> App {
    attach_with(root, ahead, None)
}

fn attach_with(root: &TempDir, ahead: &Ahead, strava: Option<coach_sync::strava::Setup>) -> App {
    let data = DataDir::at(root.path().join("data"));
    let mut options = Options::new(data, DeviceSource::Simulated { seed: 1 });
    let options_ahead = Arc::clone(ahead);
    let ahead = Arc::clone(ahead);
    options.clock = Arc::new(move || {
        let ahead = *ahead.lock().unwrap();
        let now = jiff::Timestamp::now();
        let now = now
            .checked_add(jiff::SignedDuration::from_secs(ahead))
            .unwrap();
        now.to_zoned(jiff::tz::TimeZone::system())
    });
    if let Some(strava) = strava {
        options.strava = strava;
        // The clock of a test, so that a ride takes no real time.
        let origin = tokio::time::Instant::now();
        let start = jiff::Timestamp::now();
        let ahead = Arc::clone(&options_ahead);
        options.clock = Arc::new(move || {
            let passed = tokio::time::Instant::now().saturating_duration_since(origin);
            let ahead = *ahead.lock().unwrap();
            let now = start
                .checked_add(jiff::SignedDuration::from_secs(ahead))
                .unwrap();
            let now = now.checked_add(passed).unwrap();
            now.to_zoned(jiff::tz::TimeZone::system())
        });
    }
    App::attach(options).unwrap()
}

/// A turn that says this and ends.
pub fn answered(text: &str) -> Vec<TurnEvent> {
    vec![
        TurnEvent::Text(text.to_owned()),
        TurnEvent::Ended(Usage::default()),
    ]
}

/// A turn that calls the tool that proposes, says this and ends. The test makes the
/// proposal itself while the call is open.
pub fn proposing(text: &str) -> Vec<TurnEvent> {
    let (call, tool) = ("p1".to_owned(), "propose".to_owned());
    let mut events = vec![
        TurnEvent::ToolStarted {
            call: call.clone(),
            tool: tool.clone(),
        },
        TurnEvent::ToolFinished {
            call,
            tool,
            failed: false,
        },
    ];
    events.extend(answered(text));
    events
}

/// A paragraph longer than what is kept of a look.
pub fn long() -> String {
    "This is a sentence of the answer. ".repeat(30)
}

pub fn said(events: &[ChatEvent]) -> Vec<(Speaker, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Message { message, .. } => Some((message.speaker, message.text.clone())),
            _ => None,
        })
        .collect()
}

impl Bench {
    pub async fn new(backend: ScriptedBackend) -> Self {
        Self::with_strava(backend, None).await
    }

    /// With the app speaking to a stand-in for Strava.
    pub async fn with_strava(
        backend: ScriptedBackend,
        strava: Option<coach_sync::strava::Setup>,
    ) -> Self {
        let (app, ahead, root) = Self::demo(strava).await;
        Self::on(app, backend, ahead, root)
    }

    /// With the coaches of a desk to choose from. What they are sent is theirs to tell.
    pub async fn with_desk(desk: &Desk) -> Self {
        let (app, ahead, root) = Self::demo(None).await;
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        let chat = coach_chat::start_with(app.clone(), desk, server);
        Self::of(app, chat, Arc::default(), ahead, root)
    }

    async fn demo(strava: Option<coach_sync::strava::Setup>) -> (App, Ahead, TempDir) {
        let root = tempfile::tempdir().unwrap();
        let ahead = Ahead::default();
        let app = attach_with(&root, &ahead, strava);
        app.fill_with_demo().await.unwrap();
        // The demo's note is of now, and would be said before what a test makes of its
        // rides, which puts the clock back.
        let today = app.day_now();
        let since = today.saturating_sub(jiff::Span::new().days(400));
        for note in app.coach_log(since, today).await.unwrap() {
            app.delete_log_entry(note.id).await.unwrap();
        }
        (app, ahead, root)
    }

    fn on(app: App, backend: ScriptedBackend, ahead: Ahead, root: TempDir) -> Self {
        let sent = backend.sent();
        let chat = coach_chat::start(app.clone(), Box::new(backend));
        Self::of(app, chat, sent, ahead, root)
    }

    fn of(
        app: App,
        (chat, events): (Chat, UnboundedReceiver<ChatEvent>),
        sent: Arc<Mutex<Vec<Sent>>>,
        ahead: Ahead,
        root: TempDir,
    ) -> Self {
        Self {
            app,
            chat: Some(chat),
            events,
            sent,
            ahead,
            root,
        }
    }

    /// The app closed and started again so much later, on the same data.
    pub async fn restarted(self, backend: ScriptedBackend, later: Duration) -> Self {
        let Self {
            app, ahead, root, ..
        } = self;
        app.close().await;
        drop(app);
        *ahead.lock().unwrap() += i64::try_from(later.as_secs()).unwrap();
        // The data's lock goes with the last of the old app's tasks.
        tokio::time::sleep(Duration::from_secs(10)).await;
        let app = attach(&root, &ahead);
        Self::on(app, backend, ahead, root)
    }

    /// The chat started again with the coaches of a desk, after it was shut down; with
    /// `is_app_too`, on an app that was closed and started again.
    pub async fn chat_again(self, desk: &Desk, is_app_too: bool) -> Self {
        let Self {
            mut app,
            ahead,
            root,
            ..
        } = self;
        if is_app_too {
            app.close().await;
            drop(app);
            // The data's lock goes with the last of the old app's tasks.
            tokio::time::sleep(Duration::from_secs(10)).await;
            app = attach(&root, &ahead);
        }
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        let chat = coach_chat::start_with(app.clone(), desk, server);
        Self::of(app, chat, Arc::default(), ahead, root)
    }

    pub fn command(&self, command: ChatCommand) {
        self.chat.as_ref().expect("the chat runs").command(command);
    }

    /// Ends the chat, as when the app is closed.
    pub async fn shutdown(&mut self) {
        if let Some(chat) = self.chat.take() {
            chat.shutdown().await;
        }
    }

    pub fn advance(&self, by: Duration) {
        *self.ahead.lock().unwrap() += i64::try_from(by.as_secs()).unwrap();
    }

    pub async fn next(&mut self) -> ChatEvent {
        tokio::time::timeout(Duration::from_secs(1200), self.events.recv())
            .await
            .expect("an event")
            .expect("the chat runs")
    }

    /// Everything up to the end of a turn.
    pub async fn turn(&mut self) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        loop {
            let event = self.next().await;
            let is_end = matches!(event, ChatEvent::TurnEnded { .. });
            events.push(event);
            if is_end {
                return events;
            }
        }
    }

    /// Everything until the coach is at work.
    pub async fn until_working(&mut self) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        loop {
            let event = self.next().await;
            let is_at_work = matches!(
                event,
                ChatEvent::Working {
                    working: Some(_),
                    ..
                }
            );
            events.push(event);
            if is_at_work {
                return events;
            }
        }
    }

    /// Everything told in so long, in which no turn comes to its end.
    pub async fn quiet(&mut self, time: Duration) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        let end = tokio::time::Instant::now() + time;
        while let Ok(event) = tokio::time::timeout_at(end, self.events.recv()).await {
            let event = event.expect("the chat runs");
            assert!(!matches!(event, ChatEvent::TurnEnded { .. }), "{events:?}");
            events.push(event);
        }
        events
    }

    pub fn send(&self, text: &str) {
        self.command(ChatCommand::Send {
            text: text.to_owned(),
            at: None,
        });
    }

    /// The messages the backend was sent.
    pub fn messages(&self) -> Vec<String> {
        let sent = self.sent.lock().unwrap();
        let messages = sent.iter().filter_map(|sent| match sent {
            Sent::Message(text) => Some(text.clone()),
            _ => None,
        });
        messages.collect()
    }

    /// Puts the clock a minute after the end of a ride of the demo, unless the ride has
    /// ended within the day already: the demo's rides are days old, and only a ride that
    /// has just ended is looked at.
    fn just_after(&self, ride: &coach_core::model::Record<Ride>) {
        let facts = &ride.data.facts;
        let ran = jiff::SignedDuration::from_secs(facts.elapsed_s.into());
        let ended = facts.started_at.checked_add(ran).unwrap();
        let mut ahead = self.ahead.lock().unwrap();
        let now = jiff::Timestamp::now().as_second() + *ahead;
        if !(0..86_400).contains(&(now - ended.as_second())) {
            *ahead += ended.as_second() + 60 - now;
        }
    }

    /// Notes one of the demo's rides as just saved; 0 is the latest.
    pub async fn save_ride(&self, back: usize) -> Id<Ride> {
        let ride = self.recent_ride(back).await;
        self.app.look_after_saving(ride).await.unwrap();
        ride
    }

    /// One of the demo's rides, with the clock put just after it.
    pub async fn recent_ride(&self, back: usize) -> Id<Ride> {
        let today = self.app.day_now();
        let from = today.saturating_sub(jiff::Span::new().days(60));
        let to = today.saturating_add(jiff::Span::new().days(60));
        let rides = self.app.rides_between(from, to).await.unwrap();
        let ride = rides[rides.len() - 1 - back].id;
        let record = self.app.store().read(|reader| reader.get(ride)).unwrap();
        self.just_after(&record);
        ride
    }

    /// Records a ride of six minutes and saves it, as the rider does.
    pub async fn ride_and_save(&mut self) -> Id<Ride> {
        self.start_ride().await;
        let mut live = self.app.live_ride();
        let long = Duration::from_secs(6 * 60);
        live.until(|state| {
            let ride = state.ride.as_ref();
            ride.is_some_and(|ride| ride.elapsed.time() >= long)
        })
        .await
        .unwrap();
        self.end_ride().await;
        let stage = self.app.ride().latest();
        let RideStage::Over(end) = &*stage else {
            panic!("the ride is over");
        };
        end.ride.expect("the ride is kept")
    }

    pub async fn look(&self, ride: Id<Ride>) -> Option<CoachLook> {
        self.app.ride_review(ride, 10).await.unwrap().coach_look
    }

    pub async fn start_ride(&mut self) {
        self.app
            .choose(coach_app_core::prepare::RideChoice::Slope(1.0))
            .await
            .unwrap();
        let mut preparation = self.app.preparation();
        preparation.until(|state| state.can_start).await.unwrap();
        self.app.start_ride().await.unwrap();
    }

    pub async fn end_ride(&mut self) {
        self.app.act(RideAction::Save);
        let mut stage = self.app.ride();
        stage
            .until(|stage| matches!(stage, RideStage::Over(_)))
            .await
            .unwrap();
    }
}
