//! A backend that plays what it was told to, with the timing it was told: for work
//! on the interface and for tests. No account, no network.

use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::backend::{ChatBackend, EVENTS, Pending, Said, Start, Status, Turn, TurnEvent, Usage};

/// An event and how long it takes to come.
#[derive(Debug, Clone)]
pub struct ScriptStep {
    /// Time after the one before.
    pub after: Duration,
    /// What happens.
    pub event: TurnEvent,
}

/// What a scripted backend was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// [`ChatBackend::start`].
    Start(Start),
    /// [`ChatBackend::prepare`].
    Prepare,
    /// [`ChatBackend::send`].
    Message(String),
    /// [`ChatBackend::shutdown`].
    Shutdown,
}

/// Plays scripts, one for each message, and then repeats what it is told.
#[derive(Debug, Default)]
pub struct ScriptedBackend {
    turns: VecDeque<Vec<ScriptStep>>,
    status: Option<Status>,
    sent: Arc<Mutex<Vec<Sent>>>,
}

impl ScriptedBackend {
    /// A backend without scripts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the script of one more turn. One that does not end the turn is ended
    /// for it.
    #[must_use]
    pub fn turn(mut self, steps: Vec<ScriptStep>) -> Self {
        self.turns.push_back(steps);
        self
    }

    /// Adds a turn of these events, this long apart.
    #[must_use]
    pub fn events(self, apart: Duration, events: Vec<TurnEvent>) -> Self {
        let steps = events
            .into_iter()
            .map(|event| ScriptStep {
                after: apart,
                event,
            })
            .collect();
        self.turn(steps)
    }

    /// What it says of its status, instead of being ready.
    #[must_use]
    pub fn with_status(mut self, status: Status) -> Self {
        self.status = Some(status);
        self
    }

    /// What it has been sent, as it happens.
    #[must_use]
    pub fn sent(&self) -> Arc<Mutex<Vec<Sent>>> {
        Arc::clone(&self.sent)
    }

    fn note(&self, sent: Sent) {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sent);
    }

    /// The answer when the scripts are used up: the message, word by word, with a
    /// look at the calendar before it.
    fn echo(text: &str) -> Vec<ScriptStep> {
        let pause = Duration::from_millis(60);
        let step = |event| ScriptStep {
            after: pause,
            event,
        };
        let call = |failed: Option<bool>| {
            let (call, tool) = ("echo-1".to_owned(), "get_calendar".to_owned());
            match failed {
                None => TurnEvent::ToolStarted { call, tool },
                Some(failed) => TurnEvent::ToolFinished { call, tool, failed },
            }
        };
        let mut steps = vec![step(call(None)), step(call(Some(false)))];
        let answer = format!("You said: {text}");
        steps.extend(
            answer
                .split_inclusive(' ')
                .map(|word| step(TurnEvent::Text(word.to_owned()))),
        );
        steps
    }
}

impl ChatBackend for ScriptedBackend {
    fn start(&mut self, start: Start) {
        self.note(Sent::Start(start));
    }

    fn prepare(&mut self) {
        self.note(Sent::Prepare);
    }

    fn send(&mut self, said: Said) -> Turn {
        let text = said.text;
        let steps = self.turns.pop_front().unwrap_or_else(|| Self::echo(&text));
        self.note(Sent::Message(text));
        let (sender, events) = mpsc::channel(EVENTS);
        let cancel = CancellationToken::new();
        let cancelled = cancel.clone();
        tokio::spawn(async move {
            for step in steps {
                tokio::select! {
                    biased;
                    () = cancelled.cancelled() => {
                        let _ = sender.send(TurnEvent::Cancelled).await;
                        return;
                    }
                    () = tokio::time::sleep(step.after) => {}
                }
                let is_last = step.event.is_last();
                if sender.send(step.event).await.is_err() || is_last {
                    return;
                }
            }
            let _ = sender.send(TurnEvent::Ended(Usage::default())).await;
        });
        // The script has every message it is sent.
        let handed_over = Arc::new(AtomicBool::new(true));
        Turn {
            events,
            cancel,
            handed_over,
        }
    }

    fn status(&mut self) -> Pending<Status> {
        let status = self.status.clone().unwrap_or_else(|| Status::Ready {
            version: "scripted".to_owned(),
        });
        Box::pin(async move { status })
    }

    fn shutdown(&mut self) -> Pending<()> {
        self.note(Sent::Shutdown);
        Box::pin(async {})
    }
}
