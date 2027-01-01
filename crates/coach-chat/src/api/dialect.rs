//! What one API says differently from another. The tool loop knows only what is here.
//!
//! A conversation is a list of the API's own messages, which the loop keeps and adds to (what
//! was declined is the one thing it takes back out, [`Dialect::leave_out`]): it never reads them. A dialect writes the rider's words and the results of tools into
//! that form, builds a request of it, and reads the answer as it streams.

use std::time::Duration;

use coach_mcp::ToolSpec;
use serde_json::{Map, Value};
use ureq::http::HeaderMap;

/// What one request asks.
pub(super) struct Ask<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub tools: &'a [ToolSpec],
    pub history: &'a [Value],
    pub max_tokens: u32,
    pub effort: Option<&'a str>,
}

/// A request, without the key.
pub(super) struct Request {
    /// What follows the service's address.
    pub path: String,
    pub headers: Vec<(&'static str, String)>,
    /// What is posted; a request without it is a `GET`.
    pub body: Option<Value>,
}

/// A call of a tool as the model made it.
#[derive(Debug)]
pub(super) struct Call {
    pub id: String,
    pub name: String,
    /// The arguments, or, where they are no JSON object, what came.
    pub arguments: Result<Map<String, Value>, String>,
}

/// What came of a call, for the model.
pub(super) struct CallResult {
    pub id: String,
    pub text: String,
    pub is_error: bool,
}

/// Why the model's answer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// It has said what it had to say.
    Done,
    /// It waits for the results of its calls.
    Calls,
    /// It reached the most that one answer may take.
    TooLong,
    /// The model would not answer.
    Refused,
    /// The conversation is longer than the model can hold.
    Full,
    /// It ended for a reason that is not known here.
    Unknown,
}

/// What a request took, as the service counts it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Tokens {
    /// Input at the full price.
    pub input: u64,
    /// Input read from the service's cache.
    pub cache_read: u64,
    /// Input written to it.
    pub cache_written: u64,
    pub output: u64,
}

impl Tokens {
    /// All of the input.
    pub fn all_input(self) -> u64 {
        self.input
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_written)
    }
}

/// Why the service did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    BadKey,
    NoCredit,
    Forbidden,
    NoModel,
    RateLimit,
    Busy,
    Server,
    TooLarge,
    Invalid,
    /// What came cannot be read.
    Unreadable,
    Other,
}

impl Fault {
    /// Whether the same request may be taken a moment later.
    pub fn is_passing(self) -> bool {
        matches!(self, Self::RateLimit | Self::Busy | Self::Server)
    }
}

/// A refusal of the service, and what it says of trying again.
#[derive(Debug, Clone, Copy)]
pub(super) struct Refusal {
    pub fault: Fault,
    /// How long it says to wait.
    pub wait: Option<Duration>,
    /// Whether it says not to try again.
    pub is_final: bool,
}

impl From<Fault> for Refusal {
    fn from(fault: Fault) -> Self {
        Self {
            fault,
            wait: None,
            is_final: false,
        }
    }
}

/// What an event of the stream means to the loop.
pub(super) enum Piece {
    /// Nothing to act on.
    Nothing,
    /// Words for the rider.
    Text(String),
    /// The answer is complete.
    End,
}

/// A model's API.
pub(super) trait Dialect: Send + Sync {
    fn request(&self, ask: &Ask<'_>) -> Request;

    /// What asks whether the key and the model are taken, at no cost.
    fn check(&self, model: &str) -> Request;

    /// The header that carries the key, and what is written before the key in it.
    fn key_header(&self) -> (&'static str, &'static str);

    /// The rider's words, as a message of the history.
    fn said(&self, text: &str) -> Value;

    /// The results of an answer's calls, in the calls' order, as messages of the history.
    fn results(&self, results: &[CallResult]) -> Vec<Value>;

    /// Takes the words of the turn that begins with `turn[0]`, the rider's, out of it,
    /// which leaves `instead` in their place. What the model thought after them goes too,
    /// which the service would refuse beside other words.
    fn leave_out(&self, turn: &mut [Value], instead: &str);

    /// Reads one answer.
    fn answer(&self) -> Box<dyn Answer>;

    /// What a response that is not a success says.
    fn refused(&self, status: u16, headers: &HeaderMap, body: &str) -> Refusal;
}

/// One answer as it streams.
pub(super) trait Answer: Send + Sync {
    /// The data of one event of the stream.
    fn read(&mut self, data: &str) -> Result<Piece, Refusal>;

    /// Why it ended: None before [`Piece::End`].
    fn stop(&self) -> Option<Stop>;

    /// What it took so far. Of an answer that is not complete, the output is estimated
    /// from what has come where that is more than the service has counted.
    fn tokens(&self) -> Tokens;

    /// Whether the service has said what it took.
    fn is_counted(&self) -> bool;

    /// Whether any part of it has come.
    fn has_begun(&self) -> bool;

    /// The calls of a complete answer.
    fn calls(&self) -> Vec<Call>;

    /// The answer as messages of the history. Without `whole`, which is for an answer
    /// that was cut or is not to be acted on, only its words: no call that would wait for
    /// a result.
    fn messages(&self, whole: bool) -> Vec<Value>;
}
