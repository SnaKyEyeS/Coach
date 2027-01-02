//! The task that owns the agent. See the rules in [`acp`](super).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use agent_client_protocol::v1::schema::{RequestPermissionRequest, StopReason};
use futures::StreamExt as _;
use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::sync::CancellationToken;

use super::AcpConfig;
use super::child::Running;
use super::choice::Choice;
use super::connection::{Heard, Purpose, Talk, Trouble};
use super::failure;
use super::permission::{self, Permission, PermissionAsked, Responder};
use super::updates::{Leave, Reading};
use super::watch::{self, Seen};
use crate::backend::{Failure, FailureKind, Offers, Said, Start, TurnEvent, Usage};
use crate::{claude_check, context, program};

/// How long the allowance is waited for after a turn.
const QUOTA_LIMIT: Duration = Duration::from_secs(2);

/// What the driver is asked to do. It does one after the other.
pub(super) enum Order {
    /// Have an agent ready for this conversation, or for the one it has.
    Prepare(Option<Start>),
    /// Pass a message on and tell what comes of it.
    Turn(Message),
    /// Have the agent delete this session.
    Delete(String),
    /// End the agent; then say so.
    Shutdown(oneshot::Sender<()>),
}

/// A message of the rider's and whoever waits for the answer.
pub(super) struct Message {
    /// Another conversation, if it is the first message of one.
    pub(super) start: Option<Start>,
    pub(super) said: Said,
    pub(super) cancel: CancellationToken,
    pub(super) events: mpsc::Sender<TurnEvent>,
    /// Set once the agent has been given the message.
    pub(super) handed_over: Arc<AtomicBool>,
}

/// The conversation and its agent.
pub(super) struct Driver {
    config: Arc<AcpConfig>,
    child: Option<Running>,
    session: Option<String>,
    /// Whether the session has taken the instructions, of an agent that is told them in a
    /// message: one that carried them was answered. A session is made known only then, so one
    /// that is known from before has.
    is_instructed: bool,
    /// How often in a row an agent has died as it was to take this session up.
    deaths: u32,
    /// When the last of them was.
    died: Option<Instant>,
    /// The rider's model and effort, told to a child as it opens. Another choice is another
    /// child.
    chosen: (String, String),
    /// He has chosen a model at some time since this began.
    has_chosen: bool,
    /// What the last session that was opened offers, for whoever asks.
    offers: Arc<Mutex<Option<Offers>>>,
    /// The agents that are deleting a session, each beside whatever else is done.
    deleting: JoinSet<()>,
}

/// So often in a row an agent may die as it is to take a session up, before that is given up.
const MOST_DEATHS: u32 = 2;
/// How long after such a death it is tried again: what it died of may pass.
const RESUME_PAUSE: Duration = Duration::from_secs(2);
/// How long the host's end waits for a session that is being deleted.
const LAST_DELETIONS: Duration = Duration::from_secs(1);

/// How one attempt at a turn went.
enum Attempt {
    Over(TurnEvent),
    /// The agent died as it was to take the session up, or said for the first time that it
    /// is not there.
    DiedResuming,
}

/// How the listening in a turn ended.
enum Ending {
    /// The agent said that the turn is over.
    Answered(StopReason),
    /// It did not do it.
    Trouble(Trouble),
    /// It took too long.
    TimedOut,
}

/// The next thing the child says; for ever nothing without one.
async fn heard(child: &mut Option<Running>) -> Option<Heard> {
    match child {
        Some(child) => child.next().await,
        None => std::future::pending().await,
    }
}

impl Driver {
    pub(super) fn new(config: Arc<AcpConfig>, offers: Arc<Mutex<Option<Offers>>>) -> Self {
        Self {
            config,
            child: None,
            session: None,
            is_instructed: false,
            deaths: 0,
            died: None,
            chosen: Default::default(),
            has_chosen: false,
            offers,
            deleting: JoinSet::new(),
        }
    }

    /// Does what it is asked, until nobody can ask any more.
    pub(super) async fn run(mut self, mut orders: mpsc::UnboundedReceiver<Order>) {
        loop {
            let opening = self.child.as_ref().filter(|child| child.talk.is_none());
            let opens_by = opening.map(|child| child.opens_by);
            tokio::select! {
                order = orders.recv() => match order {
                    Some(Order::Prepare(start)) => {
                        self.begin(start).await;
                        // What is wrong is said when a message is sent, and one that has just
                        // died of this session is left until then.
                        if self.rests_until().is_none() {
                            let _ = self.ensure();
                        }
                    }
                    Some(Order::Turn(message)) => self.turn(message).await,
                    Some(Order::Delete(session)) => self.delete(session),
                    Some(Order::Shutdown(done)) => {
                        let child = self.child.take();
                        let stopped = async {
                            if let Some(child) = child {
                                child.stop().await;
                            }
                        };
                        // Side by side, so that their times do not add up.
                        tokio::join!(stopped, self.finish_deleting());
                        let _ = done.send(());
                    }
                    None => break,
                },
                heard = heard(&mut self.child) => {
                    let _ = self.take(heard).await;
                }
                () = sleep_until(opens_by.unwrap_or_else(Instant::now)), if opens_by.is_some() => {
                    self.kill().await;
                }
            }
        }
        self.stop().await;
    }

    /// Starts an agent that has the session deleted and ends. The one that talks in it ends
    /// first, and the session is not taken up again. Nothing here waits for either.
    fn delete(&mut self, session: String) {
        let mut before = None;
        if self.session.as_deref() == Some(session.as_str()) {
            before = self.child.take();
            self.session = None;
            self.is_instructed = false;
        }
        while self.deleting.try_join_next().is_some() {}
        let config = self.config.clone();
        self.deleting.spawn(async move {
            if let Some(child) = before {
                child.stop().await;
            }
            let Ok(mut child) = Running::start(&config, Purpose::Delete(session)) else {
                return;
            };
            let done = async {
                while let Some(heard) = child.next().await {
                    if matches!(heard, Heard::Ready(_)) {
                        break;
                    }
                }
            };
            let _ = timeout(config.start_limit, done).await;
            child.stop().await;
        });
    }

    /// Gives those that delete a moment to end; what is not done by then is given up.
    async fn finish_deleting(&mut self) {
        let all = async { while self.deleting.join_next().await.is_some() {} };
        let _ = timeout(LAST_DELETIONS, all).await;
        self.deleting.shutdown().await;
    }

    async fn stop(&mut self) {
        if let Some(child) = self.child.take() {
            child.stop().await;
        }
    }

    async fn kill(&mut self) {
        if let Some(child) = self.child.take() {
            child.kill().await;
        }
    }

    /// Another conversation: the child knows the one before. One that was started for
    /// just this and has not been spoken to is kept.
    async fn begin(&mut self, start: Option<Start>) {
        let Some(start) = start else {
            return;
        };
        let chosen = (start.model, start.effort);
        let is_unused = self.child.as_ref().is_some_and(|child| !child.is_used);
        // Until a turn the session is the one that was asked for, even where the child has
        // found it lost: it stands for it.
        let is_same = self.session == start.session && self.chosen == chosen;
        if !(is_unused && is_same) {
            self.stop().await;
        }
        if self.session != start.session {
            self.is_instructed = start.session.is_some();
            (self.deaths, self.died) = (0, None);
        }
        self.session = start.session;
        self.has_chosen |= !chosen.0.is_empty();
        self.chosen = chosen;
    }

    /// Starts a child if none runs.
    fn ensure(&mut self) -> Result<(), Failure> {
        if self.child.is_none() {
            let own = {
                let offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
                offers
                    .as_ref()
                    .and_then(|offers| offers.default_model.clone())
            };
            let choice = Choice {
                riders: self.chosen.clone(),
                is_back: self.has_chosen && self.chosen.0.is_empty(),
                own,
            };
            let purpose = Purpose::Talk {
                session: self.session.clone(),
                choice,
                // One that has died of it, or said that it is not there, was asked before.
                asked_again: self.deaths > 0,
            };
            self.child = Some(Running::start(&self.config, purpose)?);
        }
        Ok(())
    }

    /// Deals with what is heard outside a turn.
    async fn take(&mut self, heard: Option<Heard>) -> Result<(), Trouble> {
        match heard {
            None | Some(Heard::Ready(Err(Trouble::Closed))) => {
                if self.is_resuming() {
                    self.count_a_death();
                }
                self.kill().await;
                Err(Trouble::Closed)
            }
            // As a death of it: another child is asked.
            Some(Heard::Ready(Err(Trouble::Lost))) => {
                self.count_a_death();
                self.kill().await;
                Err(Trouble::Lost)
            }
            Some(Heard::Ready(Err(trouble))) => {
                self.kill().await;
                Err(trouble)
            }
            Some(Heard::Ready(Ok(opened))) => {
                (self.deaths, self.died) = (0, None);
                self.is_instructed &= opened.talk.as_ref().is_some_and(|talk| talk.is_resumed);
                if let Some(talk) = &opened.talk {
                    let mut offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
                    let mut said = Offers::clone(&talk.offers);
                    // A session that was taken up does not say what the agent picks itself.
                    if let Some(before) = offers.as_ref().filter(|_| said.default_model.is_none()) {
                        said.default_model.clone_from(&before.default_model);
                        said.default_name.clone_from(&before.default_name);
                    }
                    *offers = Some(said);
                }
                if let Some(child) = &mut self.child {
                    child.talk = opened.talk;
                }
                Ok(())
            }
            Some(Heard::Resuming) => {
                if let Some(child) = &mut self.child {
                    child.is_resuming = true;
                }
                Ok(())
            }
            Some(Heard::Deaf) => {
                self.kill().await;
                let failure = failure::of(&self.config.profile, FailureKind::Stalled);
                Err(Trouble::Failed(failure))
            }
            // There is no turn that it could be for.
            Some(Heard::Permission(request, responder)) => {
                permission::answer(responder, &request.options, None);
                Ok(())
            }
            Some(Heard::Notice(method, params)) => {
                let seen = self.child.as_mut().map(|child| {
                    // Before it is open there is no session that a message could be of.
                    let session = child.talk.as_ref().map(|talk| talk.session.as_str());
                    child.watch.notice(&method, &params, session)
                });
                // One that cannot be trusted is ended: the next turn says why.
                if let Some(Seen::Refused(_)) = seen {
                    self.kill().await;
                }
                Ok(())
            }
            Some(Heard::Quota(pools)) => {
                if let Some(child) = &mut self.child {
                    child.watch.account(&pools);
                }
                Ok(())
            }
            // One that leaves the mode between two turns is not talked to again.
            Some(Heard::Update(said)) => {
                let child = self.child.as_ref();
                let is_left = child.is_some_and(|child| {
                    let talk = child.talk.as_ref();
                    talk.is_some_and(|talk| *said.session_id.0 == *talk.session)
                        && child.watch.leaves_mode(&said.update)
                });
                if is_left {
                    self.kill().await;
                }
                Ok(())
            }
            Some(Heard::Garbled { .. } | Heard::Answer(..) | Heard::Other) => Ok(()),
        }
    }

    fn count_a_death(&mut self) {
        self.deaths += 1;
        self.died = Some(Instant::now());
    }

    /// Until when no child is asked to take the session up, if the last has just died of it.
    fn rests_until(&self) -> Option<Instant> {
        let until = self.died.filter(|_| self.session.is_some())? + RESUME_PAUSE;
        (until > Instant::now()).then_some(until)
    }

    /// Waits that out. Whether it did, and was not cancelled.
    async fn rest(&self, cancel: &CancellationToken) -> bool {
        let Some(until) = self.rests_until() else {
            return true;
        };
        tokio::select! {
            () = sleep_until(until) => true,
            () = cancel.cancelled() => false,
        }
    }

    /// Whether the child is at taking a session up.
    fn is_resuming(&self) -> bool {
        let child = self.child.as_ref();
        child.is_some_and(|child| child.is_resuming && child.talk.is_none())
    }

    /// Passes a message on. Its last event is sent by a task of its own: nobody may be
    /// reading, and the driver goes on.
    async fn turn(&mut self, message: Message) {
        self.begin(message.start.clone()).await;
        let mut unread = VecDeque::new();
        let asked_for = self.session.clone();
        let last = loop {
            match self.attempt(&message, &mut unread).await {
                Attempt::Over(last) => break last,
                // Once can be an accident. Twice, it cannot take this one up.
                Attempt::DiedResuming if self.deaths >= MOST_DEATHS => self.session = None,
                Attempt::DiedResuming => {}
            }
        };
        if self.session.is_none() {
            // Given up only for another that has begun.
            self.session = asked_for;
        }
        unread.push_back(last);
        let events = message.events;
        tokio::spawn(async move {
            for event in unread {
                if events.send(event).await.is_err() {
                    return;
                }
            }
        });
    }

    fn failed(&self, kind: FailureKind) -> TurnEvent {
        TurnEvent::Failed(failure::of(&self.config.profile, kind))
    }

    /// One go at a turn: a child is there and open, it is given the message, it is listened
    /// to, and what that came to is dealt with.
    async fn attempt(&mut self, message: &Message, unread: &mut VecDeque<TurnEvent>) -> Attempt {
        if message.cancel.is_cancelled() {
            return Attempt::Over(TurnEvent::Cancelled);
        }
        // What was said since the last turn is not of this one; and one that has gone
        // meanwhile makes room for another.
        while let Some(heard) = self.child.as_mut().and_then(Running::waiting) {
            let _ = self.take(heard).await;
        }
        if self.child.is_none() && !self.rest(&message.cancel).await {
            return Attempt::Over(TurnEvent::Cancelled);
        }
        if let Err(failure) = self.ensure() {
            return Attempt::Over(TurnEvent::Failed(failure));
        }
        let talk = match self.open(&message.cancel).await {
            Ok(talk) => talk,
            Err(attempt) => return attempt,
        };
        let Some(child) = &mut self.child else {
            return Attempt::Over(self.failed(FailureKind::Stopped));
        };
        // It remembers nothing before its first message in a session that is new.
        let is_first = !std::mem::replace(&mut child.is_used, true);
        // Why it tried again is of one turn.
        child.watch.retried = None;
        let instructs = !talk.is_briefed && !self.is_instructed;
        let text = compose(&message.said, is_first && !talk.is_resumed, instructs);
        talk.prompt(text);
        message.handed_over.store(true, Ordering::Release);
        let mut turn = Turn::new(&self.config);
        let session = TurnEvent::Session(talk.session.clone());
        if !instructs {
            // One that has to be checked is not taken at its word before it is.
            turn.begin_session(&self.config, &talk);
        }
        let ending = turn.listen(child, &talk, message).await;
        // What it refuses to answer, it does not keep.
        if instructs && matches!(ending, Ending::Answered(reason) if reason != StopReason::Refusal)
        {
            self.is_instructed = true;
            turn.unread.push_back(session);
        }
        turn.settle().await;
        let is_interrupted = turn.interrupted.is_some();
        let took = turn.began.elapsed();
        unread.append(&mut turn.unread);
        Attempt::Over(self.conclude(ending, is_interrupted, took).await)
    }

    /// Waits until the child is ready to be talked to. A cancelled turn leaves it at that:
    /// the next one finds it further on.
    async fn open(&mut self, cancel: &CancellationToken) -> Result<Talk, Attempt> {
        loop {
            let Some(child) = &mut self.child else {
                return Err(Attempt::Over(self.failed(FailureKind::Stopped)));
            };
            if let Some(talk) = &child.talk {
                self.session = Some(talk.session.clone());
                return Ok(talk.clone());
            }
            let (is_resuming, opens_by) = (child.is_resuming, child.opens_by);
            let heard = tokio::select! {
                heard = child.next() => heard,
                () = cancel.cancelled() => return Err(Attempt::Over(TurnEvent::Cancelled)),
                () = sleep_until(opens_by) => {
                    self.kill().await;
                    return Err(Attempt::Over(self.failed(FailureKind::Stalled)));
                }
            };
            match self.take(heard).await {
                Ok(()) => {}
                Err(Trouble::Failed(failure)) => {
                    return Err(Attempt::Over(TurnEvent::Failed(failure)));
                }
                Err(Trouble::Lost) => return Err(Attempt::DiedResuming),
                Err(Trouble::Closed) if is_resuming => return Err(Attempt::DiedResuming),
                Err(Trouble::Closed) => {
                    return Err(Attempt::Over(self.failed(FailureKind::Stopped)));
                }
            }
        }
    }

    /// What the end of the listening means for the turn and for the child.
    async fn conclude(
        &mut self,
        ending: Ending,
        is_interrupted: bool,
        took: Duration,
    ) -> TurnEvent {
        let watch = self.child.as_ref().map(|child| &child.watch);
        let quota = watch.and_then(|watch| watch.quota.clone());
        let last = match ending {
            // It has done as it was told, however it says so, and goes on.
            Ending::Answered(_) | Ending::Trouble(Trouble::Failed(_)) if is_interrupted => {
                TurnEvent::Cancelled
            }
            Ending::Answered(StopReason::EndTurn | StopReason::MaxTokens) => {
                TurnEvent::Ended(Usage {
                    duration_ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
                    quota: quota.clone(),
                    ..Usage::default()
                })
            }
            Ending::Answered(StopReason::Cancelled) => TurnEvent::Cancelled,
            Ending::Answered(StopReason::MaxTurnRequests) => self.failed(FailureKind::TooMuch),
            // It refuses, or gives a reason that is not known here.
            Ending::Answered(_) => TurnEvent::Failed(Failure::new(
                FailureKind::Service,
                "The coach did not answer that. Ask in another way.",
            )),
            Ending::Trouble(Trouble::Failed(mut failure)) => {
                // What it said as it tried again tells more than "cannot be reached".
                if failure.kind == FailureKind::Service
                    && let Some((kind, is_busy)) = watch.and_then(|watch| watch.retried)
                {
                    failure = claude_check::failed(kind, is_busy);
                }
                if let Some(watch) = watch {
                    watch.resets_in(&mut failure);
                }
                TurnEvent::Failed(failure)
            }
            Ending::Trouble(Trouble::Closed | Trouble::Lost) => self.failed(FailureKind::Stopped),
            Ending::TimedOut => self.failed(FailureKind::Stalled),
        };
        if matches!(last, TurnEvent::Failed(_)) {
            // One that failed is not trusted to do better, nor to pick up a new login.
            self.kill().await;
        }
        if is_interrupted {
            TurnEvent::Cancelled
        } else {
            last
        }
    }
}

/// What the agent is told: before the rider's words what it does not know of him, in a session
/// that is new, and who it is, if it has to be told that in a message.
fn compose(said: &Said, is_new: bool, instructs: bool) -> String {
    let mut text = match &said.if_forgotten {
        Some(forgotten) if is_new => context::with(forgotten, &said.text),
        _ => said.text.clone(),
    };
    if instructs {
        text = format!("{}\n\n{text}", program::instructions());
    }
    // Agents take a slash at the beginning for a command of their own.
    if text.trim_start().starts_with('/') {
        text = format!("The rider says: {text}");
    }
    text
}

/// What is known of the turn that is listened to.
struct Turn<'a> {
    config: &'a AcpConfig,
    reading: Reading,
    /// What has not been passed on yet.
    unread: VecDeque<TurnEvent>,
    /// The requests for leave that are not decided. Each answers itself.
    asked: FuturesUnordered<BoxFuture<'static, ()>>,
    /// Has them all answered.
    is_over: CancellationToken,
    began: Instant,
    heard: Instant,
    interrupted: Option<Instant>,
    /// The session's name that waits for the start check.
    unnamed: Option<String>,
    /// How the turn ended, while the allowance is asked for, and when that is given up.
    ending: Option<(Ending, Instant)>,
}

impl<'a> Turn<'a> {
    fn new(config: &'a AcpConfig) -> Self {
        let now = Instant::now();
        Self {
            config,
            reading: Reading::default(),
            unread: VecDeque::new(),
            asked: FuturesUnordered::new(),
            is_over: CancellationToken::new(),
            began: now,
            heard: now,
            interrupted: None,
            unnamed: None,
            ending: None,
        }
    }

    /// The name of the session is told at once; of an agent that shows at the start of a turn
    /// what it can do, with that, or else with the first thing it does.
    fn begin_session(&mut self, config: &AcpConfig, talk: &Talk) {
        self.unnamed = Some(talk.session.clone());
        if config.profile.start_check.is_none() {
            self.name_session();
        }
    }

    /// Tells the session's name, once. Only of a child that has passed its check.
    fn name_session(&mut self) {
        if let Some(session) = self.unnamed.take() {
            self.unread.push_back(TurnEvent::Session(session));
        }
    }

    /// When the waiting ends.
    fn deadline(&self) -> Instant {
        if let Some((_, by)) = &self.ending {
            return *by;
        }
        if let Some(at) = self.interrupted {
            return at + self.config.interrupt_limit;
        }
        let end = self.began + self.config.turn_limit;
        if !self.unread.is_empty() {
            // It is not the agent that is slow.
            return end;
        }
        let limit = if self.reading.has_open_calls() || !self.asked.is_empty() {
            self.config.tool_limit
        } else {
            self.config.silence_limit
        };
        end.min(self.heard + limit)
    }

    /// Waits for everything at once, and for nothing in particular, until the turn is over.
    async fn listen(&mut self, child: &mut Running, talk: &Talk, message: &Message) -> Ending {
        loop {
            let deadline = self.deadline();
            tokio::select! {
                room = message.events.reserve(), if !self.unread.is_empty() => match room {
                    Ok(room) => {
                        if let Some(event) = self.unread.pop_front() {
                            room.send(event);
                        }
                        self.heard = Instant::now();
                    }
                    Err(_) => self.unread.clear(),
                },
                heard = child.next(), if self.unread.is_empty() => {
                    self.heard = Instant::now();
                    match heard {
                        None => {
                            return self.ending.take().map_or_else(
                                || Ending::Trouble(Trouble::Closed),
                                |(ending, _)| ending,
                            );
                        }
                        Some(Heard::Answer(answer)) => {
                            let ending = match answer {
                                // One that has not shown what it can do has said nothing.
                                Ok(answer)
                                    if !child.watch.is_checked
                                        && matches!(
                                            answer.stop_reason,
                                            StopReason::EndTurn | StopReason::MaxTokens
                                        ) =>
                                {
                                    Ending::Trouble(Trouble::Failed(claude_check::not_isolated()))
                                }
                                Ok(answer) => {
                                    if child.watch.is_checked {
                                        self.name_session();
                                    }
                                    Ending::Answered(answer.stop_reason)
                                }
                                Err(trouble) => Ending::Trouble(trouble),
                            };
                            let is_worth_asking = match &ending {
                                Ending::Answered(_) => true,
                                Ending::Trouble(Trouble::Failed(failure)) => {
                                    failure.kind == FailureKind::UsageLimit
                                }
                                _ => false,
                            };
                            if !(talk.has_quota && is_worth_asking && self.interrupted.is_none()) {
                                return ending;
                            }
                            // The turn is over: no leave from here on, only the
                            // allowance is still awaited.
                            self.is_over.cancel();
                            talk.ask_quota();
                            self.ending = Some((ending, Instant::now() + QUOTA_LIMIT));
                        }
                        Some(Heard::Quota(pools)) => {
                            child.watch.account(&pools);
                            if let Some((ending, _)) = self.ending.take() {
                                return ending;
                            }
                        }
                        Some(Heard::Notice(method, params)) => {
                            match child.watch.notice(&method, &params, Some(&talk.session)) {
                                Seen::Checked => self.name_session(),
                                Seen::Refused(failure) => {
                                    return Ending::Trouble(Trouble::Failed(failure));
                                }
                                Seen::Retry(TurnEvent::Failed(failure)) => {
                                    return Ending::Trouble(Trouble::Failed(failure));
                                }
                                Seen::Retry(event) => self.unread.push_back(event),
                                Seen::Nothing => {}
                            }
                        }
                        Some(Heard::Update(said)) if *said.session_id.0 == *talk.session => {
                            // The mode the app asked for is what holds the turn.
                            if child.watch.leaves_mode(&said.update) {
                                let failure = claude_check::not_isolated();
                                return Ending::Trouble(Trouble::Failed(failure));
                            }
                            if watch::is_deed(&said.update) {
                                if !child.watch.is_checked {
                                    return Ending::Trouble(Trouble::Failed(
                                        claude_check::not_isolated(),
                                    ));
                                }
                                self.name_session();
                            }
                            self.unread
                                .extend(self.reading.update(&self.config.profile, &said.update));
                        }
                        Some(Heard::Garbled { session, call }) => {
                            if session.is_none_or(|session| session == talk.session) {
                                // A call before the check is one, however it is said.
                                if !child.watch.is_checked {
                                    return Ending::Trouble(Trouble::Failed(
                                        claude_check::not_isolated(),
                                    ));
                                }
                                let events = self.reading.distrust(&self.config.profile, &call);
                                self.unread.extend(events);
                            }
                        }
                        Some(Heard::Permission(request, responder)) => {
                            if self.ending.is_some() {
                                // Rule 6: the turn is over.
                                permission::answer(responder, &request.options, None);
                            } else if *request.session_id.0 != *talk.session {
                                let no = Some(Permission::Reject);
                                permission::answer(responder, &request.options, no);
                            } else if !child.watch.is_checked {
                                permission::answer(responder, &request.options, None);
                                return Ending::Trouble(Trouble::Failed(
                                    claude_check::not_isolated(),
                                ));
                            } else {
                                self.ask(&request, responder);
                            }
                        }
                        Some(Heard::Deaf) => return Ending::TimedOut,
                        // Of a session that it began itself, or not known here.
                        Some(_) => {}
                    }
                }
                Some(()) = self.asked.next(), if !self.asked.is_empty() => {
                    self.heard = Instant::now();
                }
                () = message.cancel.cancelled(), if self.interrupted.is_none() => {
                    // It has answered already: there is nothing left to stop.
                    if let Some((ending, _)) = self.ending.take() {
                        self.interrupted = Some(Instant::now());
                        return ending;
                    }
                    talk.cancel();
                    self.is_over.cancel();
                    self.interrupted = Some(Instant::now());
                }
                () = sleep_until(deadline) => {
                    return self.ending.take().map_or(Ending::TimedOut, |(ending, _)| ending);
                }
            }
        }
    }

    /// Has a request for leave decided, beside everything else.
    fn ask(&mut self, request: &RequestPermissionRequest, responder: Responder) {
        let (leave, events) = self
            .reading
            .asked_for(&self.config.profile, &request.tool_call);
        self.unread.extend(events);
        let options = request.options.clone();
        let Some(Leave { tool, fell }) = leave else {
            permission::answer(responder, &options, Some(Permission::Reject));
            return;
        };
        let decision = (self.config.decide)(PermissionAsked { tool });
        let is_over = self.is_over.clone();
        let withdrawn = responder.cancellation();
        self.asked.push(Box::pin(async move {
            let permission = tokio::select! {
                biased;
                () = is_over.cancelled() => None,
                () = withdrawn.cancelled() => None,
                () = fell.cancelled() => Some(Permission::Reject),
                permission = decision => Some(permission),
            };
            permission::answer(responder, &options, permission);
        }));
    }

    /// Answers what is still asked: nothing is left open behind a turn.
    async fn settle(&mut self) {
        self.is_over.cancel();
        while self.asked.next().await.is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use coach_mcp::Endpoint;

    use super::*;
    use crate::acp::Profile;

    fn driver() -> Driver {
        let server = Endpoint {
            url: String::new(),
            secret: String::new(),
        };
        let profile = Profile::new("Agent", &[]);
        Driver::new(
            Arc::new(AcpConfig::new(profile, "", server)),
            Arc::default(),
        )
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_that_an_agent_died_of_is_left_for_a_moment() {
        let never = CancellationToken::new();
        let waited = async |driver: &Driver, cancel: &CancellationToken| {
            let began = Instant::now();
            (driver.rest(cancel).await, began.elapsed())
        };
        let mut driver = driver();
        driver.session = Some("earlier".to_owned());
        assert_eq!(waited(&driver, &never).await, (true, Duration::ZERO));
        driver.died = Some(Instant::now());
        let cancel = CancellationToken::new();
        let soon = Duration::from_millis(100);
        let cancels = async {
            tokio::time::sleep(soon).await;
            cancel.cancel();
        };
        let (cancelled, ()) = tokio::join!(waited(&driver, &cancel), cancels);
        assert_eq!(cancelled, (false, soon));
        // What has gone by counts.
        let rest = RESUME_PAUSE.saturating_sub(soon);
        assert_eq!(waited(&driver, &never).await, (true, rest));
        assert_eq!(waited(&driver, &never).await, (true, Duration::ZERO));
        // Nothing is waited for with a new session.
        driver.died = Some(Instant::now());
        driver.session = None;
        assert_eq!(waited(&driver, &never).await, (true, Duration::ZERO));
    }
}
