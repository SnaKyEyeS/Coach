//! The coach on a model's API, with a key.

mod anthropic;
mod dialect;
mod failure;
mod http;
mod key;
mod turn;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use coach_mcp::Toolbox;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

pub use key::ApiKey;

pub(crate) use failure::DECLINED;

use crate::backend::{ChatBackend, EVENTS, Pending, Said, Start, Status, Turn, TurnEvent};
use crate::{context, program};
use turn::{Means, Out, Talk};

/// The efforts that a request may name.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Most tokens of input that one request may have: what the conversation holds, with the
/// instructions and the tools. Over it nothing is sent and the rider is told to begin
/// anew. A placeholder: the owner decides it.
pub const CONVERSATION_INPUT_LIMIT: u64 = 100_000;
/// Most characters of what a tool says that the model is given. About a third of that in
/// tokens; the largest the app makes of itself, a plan for a season, is a third of it.
pub const TOOL_RESULT_LIMIT: usize = 60_000;
/// The fewest tokens that are left of a turn for another request to be worth its price.
pub const MIN_ANSWER_TOKENS: u64 = 1_000;
/// The least time that is left of a turn for another request; never more than a tenth of
/// the turn's.
pub const MIN_ANSWER_TIME: Duration = Duration::from_secs(10);

/// What a turn and its requests are held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most tokens of one answer of the model.
    pub max_tokens: u32,
    /// Most tokens that all the answers of one turn may take.
    pub output_budget: u64,
    /// Most tokens of input of one request ([`CONVERSATION_INPUT_LIMIT`]).
    pub conversation_input: u64,
    /// Most characters of what a tool says ([`TOOL_RESULT_LIMIT`]).
    pub tool_result: usize,
    /// No request with less of the output budget left ([`MIN_ANSWER_TOKENS`]).
    pub min_answer_tokens: u64,
    /// No request with less of the turn's time left ([`MIN_ANSWER_TIME`]).
    pub min_answer_time: Duration,
    /// Most requests to the model in one turn.
    pub max_rounds: u32,
    /// Most tools run in one turn.
    pub max_calls: u32,
    /// Most calls in one turn that name no tool or whose arguments are no JSON object.
    pub max_bad_calls: u32,
    /// How often one request is tried again.
    pub max_retries: u32,
    /// The wait before the first further try; doubled for each after it.
    pub retry_pause: Duration,
    /// The longest wait that is sat out.
    pub retry_longest: Duration,
    /// Longest the service may say nothing at all, signs of life included.
    pub silence: Duration,
    /// Longest one answer of the model may take.
    pub response: Duration,
    /// Longest a tool may take. A proposal waits for the rider inside this.
    pub tool: Duration,
    /// Longest the model may take in one turn, its tools not counted.
    pub turn: Duration,
    /// How long a tool that is stopped has to say what became of the call.
    pub interrupt: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_tokens: 16_000,
            output_budget: 64_000,
            conversation_input: CONVERSATION_INPUT_LIMIT,
            tool_result: TOOL_RESULT_LIMIT,
            min_answer_tokens: MIN_ANSWER_TOKENS,
            min_answer_time: MIN_ANSWER_TIME,
            max_rounds: 25,
            max_calls: 50,
            max_bad_calls: 6,
            max_retries: 3,
            retry_pause: Duration::from_secs(1),
            retry_longest: Duration::from_secs(30),
            silence: Duration::from_secs(180),
            response: Duration::from_secs(600),
            // A proposal may wait up to 55 minutes for the rider, if he set it so.
            tool: Duration::from_secs(3600),
            turn: Duration::from_secs(1800),
            // The host gives a service five seconds to stop.
            interrupt: Duration::from_secs(2),
        }
    }
}

/// Which API is spoken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiDialect {
    /// Anthropic's Messages API.
    AnthropicMessages,
}

/// How a model is reached.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// The API.
    pub dialect: ApiDialect,
    /// The key, and with it the address of the service.
    pub key: ApiKey,
    /// The model's identifier at the service.
    pub model: String,
    /// The identifiers for the rider's names of models, as [`Start::model`] has them. A
    /// name that is not here is [`model`](Self::model).
    pub models: Vec<(String, String)>,
    /// Whether the model takes an effort; some refuse the request with one.
    pub sends_effort: bool,
    /// The limits.
    pub limits: Limits,
}

impl ApiConfig {
    /// Anthropic's Messages API.
    #[must_use]
    pub fn anthropic(key: ApiKey, model: impl Into<String>) -> Self {
        Self {
            dialect: ApiDialect::AnthropicMessages,
            key,
            model: model.into(),
            models: Vec::new(),
            sends_effort: true,
            limits: Limits::default(),
        }
    }
}

/// What the turns of a backend are given, one after the other.
enum Job {
    Say {
        /// What [`ChatBackend::start`] asked since the turn before.
        start: Option<Start>,
        said: Said,
        out: Out,
    },
    /// Says when every turn before it has ended.
    Flush(oneshot::Sender<()>),
}

/// A model reached with a key, and the app's tools run here.
///
/// One task holds the conversations and runs the turns, one at a time. The conversations
/// are in memory: after a restart the coach is told of them again in short, with what was
/// last said in them ([`Said::if_forgotten`]).
pub struct ApiBackend {
    means: Arc<Means>,
    model: String,
    models: Vec<(String, String)>,
    sends_effort: bool,
    start: Option<Start>,
    jobs: Option<mpsc::UnboundedSender<Job>>,
    /// Cancels every turn there is.
    turns: CancellationToken,
}

impl ApiBackend {
    /// A backend that asks nothing of the service before it is asked to.
    #[must_use]
    pub fn new(config: ApiConfig, toolbox: Toolbox) -> Self {
        let dialect = match config.dialect {
            ApiDialect::AnthropicMessages => Box::new(anthropic::Messages),
        };
        let means = Means {
            key: config.key,
            dialect,
            tools: toolbox.list(),
            toolbox,
            system: program::instructions(),
            limits: config.limits,
        };
        Self {
            means: Arc::new(means),
            model: config.model,
            models: config.models,
            sends_effort: config.sends_effort,
            start: None,
            jobs: None,
            turns: CancellationToken::new(),
        }
    }

    fn give(&mut self, mut job: Job) {
        if let Some(jobs) = &self.jobs {
            match jobs.send(job) {
                Ok(()) => return,
                // The task is gone, which only a defect does: another takes its place.
                Err(mpsc::error::SendError(back)) => job = back,
            }
        }
        let (jobs, queue) = mpsc::unbounded_channel();
        let driver = Driver {
            means: Arc::clone(&self.means),
            model: self.model.clone(),
            models: self.models.clone(),
            sends_effort: self.sends_effort,
            histories: HashMap::new(),
            current: None,
            chosen: (String::new(), String::new()),
        };
        tokio::spawn(driver.run(queue));
        let _ = jobs.send(job);
        self.jobs = Some(jobs);
    }
}

impl Drop for ApiBackend {
    fn drop(&mut self) {
        self.turns.cancel();
    }
}

impl ChatBackend for ApiBackend {
    fn start(&mut self, start: Start) {
        self.start = Some(start);
    }

    fn send(&mut self, said: Said) -> Turn {
        let (events, receiver) = mpsc::channel(EVENTS);
        let cancel = self.turns.child_token();
        let handed_over = Arc::new(AtomicBool::new(false));
        let out = Out {
            events,
            cancel: cancel.clone(),
            handed_over: Arc::clone(&handed_over),
        };
        let start = self.start.take();
        self.give(Job::Say { start, said, out });
        Turn {
            events: receiver,
            cancel,
            handed_over,
        }
    }

    fn status(&mut self) -> Pending<Status> {
        let means = Arc::clone(&self.means);
        let model = self.model.clone();
        Box::pin(async move { status(&means, &model).await })
    }

    fn shutdown(&mut self) -> Pending<()> {
        self.turns.cancel();
        self.turns = CancellationToken::new();
        let (done, ended) = oneshot::channel();
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Flush(done));
        }
        Box::pin(async {
            let _ = ended.await;
        })
    }
}

/// Asks whether the key and the model are taken; no words are paid for.
async fn status(means: &Means, model: &str) -> Status {
    let header = means.dialect.key_header();
    let longest = means.limits.retry_longest;
    let mut sent = http::send(&means.key, header, means.dialect.check(model), longest);
    let failure = match tokio::time::timeout(longest, sent.next()).await {
        Ok(Some(http::Got::Taken)) => {
            return Status::Ready {
                version: model.to_owned(),
            };
        }
        Ok(Some(http::Got::Refused {
            status,
            headers,
            body,
        })) => failure::refused(means.dialect.refused(status, &headers, &body)),
        _ => failure::unreached(),
    };
    Status::Unavailable(failure)
}

/// The task that has the conversations.
struct Driver {
    means: Arc<Means>,
    model: String,
    models: Vec<(String, String)>,
    sends_effort: bool,
    /// The API's messages of each conversation, by its name.
    histories: HashMap<String, Talk>,
    current: Option<String>,
    /// The rider's choice of model and of effort.
    chosen: (String, String),
}

impl Driver {
    async fn run(mut self, mut jobs: mpsc::UnboundedReceiver<Job>) {
        while let Some(job) = jobs.recv().await {
            match job {
                Job::Say { start, said, out } => self.say(start, said, &out).await,
                Job::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
    }

    async fn say(&mut self, start: Option<Start>, said: Said, out: &Out) {
        if let Some(start) = start {
            self.current = start.session;
            self.chosen = (start.model, start.effort);
        }
        if out.cancel.is_cancelled() {
            out.end(TurnEvent::Cancelled);
            return;
        }
        let known = self
            .current
            .take()
            .filter(|session| self.histories.contains_key(session));
        let is_new = known.is_none();
        // A name that no other conversation has had, also before a restart.
        let session = known.unwrap_or_else(|| format!("api-{}", uuid::Uuid::new_v4()));
        self.current = Some(session.clone());
        // Room for it: the channel of a new turn is empty.
        let _ = out.events.try_send(TurnEvent::Session(session.clone()));
        let text = match said.if_forgotten.filter(|_| is_new) {
            Some(told) => context::with(&told, &said.text),
            None => said.text,
        };
        let (model, effort) = &self.chosen;
        let model = self
            .models
            .iter()
            .find(|(name, _)| name == model)
            .map_or(&self.model, |(_, id)| id);
        let effort =
            Some(effort.as_str()).filter(|effort| self.sends_effort && EFFORTS.contains(effort));
        let history = self.histories.entry(session).or_default();
        turn::run(&self.means, history, model, effort, &text, out).await;
    }
}
