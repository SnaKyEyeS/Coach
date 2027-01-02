//! One turn: the model is asked, its tools are run here, and it is asked again, until it
//! has answered or something ends it.
//!
//! Nothing is sent that is over the conversation's bound. The history of a conversation is
//! added to (only a turn that was declined is taken back out), and whenever a turn ends, by
//! whatever cause, every call in it has its result.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use coach_mcp::{ToolSpec, Toolbox};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::dialect::{Answer, Ask, Call, CallResult, Dialect, Piece, Refusal, Request, Stop};
use super::{ApiKey, Limits, failure, http};
use crate::backend::{Failure, TurnEvent, Usage};

/// Longest name of a tool that the model made up that is passed on, in characters.
const NAME: usize = 60;
/// What the model is told of a change of which nothing is known.
const UNKNOWN: &str = "It is unknown whether this was done. Do not do it again: tell the rider, \
                       and ask the rider to look before anything else is changed.";
const NO_ANSWER: &str = "The tool did not answer in time.";
const NOT_RUN_STOPPED: &str = "Not run: the rider stopped the turn.";
const NOT_RUN_CAPPED: &str = "Not run: the turn was stopped for doing too much.";
/// What stands where words were declined.
const LEFT_OUT: &str = "(A message of the rider's that was declined is left out here.)";
/// The last line of a result that was cut.
const CUT: &str = "[Cut here: the whole is longer than can be taken in. Ask for less: a smaller \
                   limit, a shorter span of days (from, to) or fewer series_points.]";
/// Bytes of a request that are taken for a token where the service has not counted them:
/// few, so that the estimate is not too small.
const BYTES_A_TOKEN: u64 = 2;

/// One conversation as the API has it.
#[derive(Default)]
pub(super) struct Talk {
    messages: Vec<Value>,
    /// What the service counted the latest time: the tokens of that request and of its
    /// answer, and how many messages they are.
    counted: Option<(u64, usize)>,
}

impl Talk {
    /// The tokens of input that a request for the conversation as it is would have, as
    /// near as can be told without asking: what was counted, and an estimate of what has
    /// been added since; or an estimate of all of `request`.
    fn estimate(&self, request: &Request) -> u64 {
        let of = |value: &Value| value.to_string().len() as u64 / BYTES_A_TOKEN;
        match self.counted {
            Some((tokens, messages)) => {
                let added = self.messages.get(messages..).unwrap_or_default();
                added.iter().map(of).fold(tokens, u64::saturating_add)
            }
            None => request.body.as_ref().map_or(0, of),
        }
    }
}

/// What every turn of a backend has.
pub(super) struct Means {
    pub key: ApiKey,
    pub dialect: Box<dyn Dialect>,
    pub toolbox: Toolbox,
    pub tools: Vec<ToolSpec>,
    pub system: String,
    pub limits: Limits,
}

/// Where a turn's events go, and what cancels it.
#[derive(Clone)]
pub(super) struct Out {
    pub events: mpsc::Sender<TurnEvent>,
    pub cancel: CancellationToken,
    /// [`Turn::handed_over`](crate::backend::Turn::handed_over): set with the turn's first
    /// request.
    pub handed_over: Arc<AtomicBool>,
}

impl Out {
    async fn emit(&self, event: TurnEvent) {
        tokio::select! {
            biased;
            sent = self.events.send(event) => {
                // Nobody will read the answer: there is no use in going on with it.
                if sent.is_err() {
                    self.cancel.cancel();
                }
            }
            () = self.cancel.cancelled() => {}
        }
    }

    /// The last event, which is not lost to a cancel.
    pub fn end(&self, event: TurnEvent) {
        if let Err(mpsc::error::TrySendError::Full(event)) = self.events.try_send(event) {
            let events = self.events.clone();
            tokio::spawn(async move { events.send(event).await });
        }
    }
}

/// Why a turn ended before the model was done.
enum End {
    Cancelled,
    /// The conversation is over its bound; nothing more was sent.
    Grown,
    /// The model would not answer.
    Declined,
    Failed(Failure),
}

impl From<Failure> for End {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// What one turn has used and done.
#[derive(Default)]
struct Spent {
    rounds: u32,
    calls: u32,
    bad_calls: u32,
    input: u64,
    cache_read: u64,
    cache_written: u64,
    output: u64,
    /// How long the model has taken; the tools are not counted.
    model: Duration,
    /// The calls whose outcome is not known, by tool and arguments.
    unknown: HashSet<(String, String)>,
    /// What came of each call, by its name in the model's answer.
    done: HashMap<String, String>,
}

/// Runs a turn on `talk` and says how it ended.
pub(super) async fn run(
    means: &Means,
    talk: &mut Talk,
    model: &str,
    effort: Option<&str>,
    said: &str,
    out: &Out,
) {
    let began = Instant::now();
    let mut spent = Spent::default();
    let start = talk.messages.len();
    talk.messages.push(means.dialect.said(said));
    let ended = turn(means, talk, model, effort, &mut spent, out).await;
    match ended {
        // Words that were never sent have told the model nothing: they are not kept.
        _ if !out.handed_over.load(Ordering::Acquire) => talk.messages.truncate(start),
        Err(End::Declined) => {
            // What was done stays, so that it is not done again; without it nothing of the
            // turn does.
            if talk.messages.len() == start + 1 {
                talk.messages.truncate(start);
            } else {
                means
                    .dialect
                    .leave_out(&mut talk.messages[start..], LEFT_OUT);
            }
            talk.counted = talk.counted.filter(|(_, messages)| *messages <= start);
        }
        _ => {}
    }
    out.end(match ended {
        _ if out.cancel.is_cancelled() => TurnEvent::Cancelled,
        Ok(()) => TurnEvent::Ended(Usage {
            duration_ms: u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
            input_tokens: spent.input,
            cache_read_tokens: spent.cache_read,
            cache_written_tokens: spent.cache_written,
            output_tokens: spent.output,
            quota: None,
        }),
        Err(End::Cancelled) => TurnEvent::Cancelled,
        Err(End::Grown) => TurnEvent::Failed(failure::grown_long()),
        Err(End::Declined) => TurnEvent::Failed(failure::declined()),
        Err(End::Failed(failure)) => TurnEvent::Failed(failure),
    });
}

async fn turn(
    means: &Means,
    talk: &mut Talk,
    model: &str,
    effort: Option<&str>,
    spent: &mut Spent,
    out: &Out,
) -> Result<(), End> {
    loop {
        if out.cancel.is_cancelled() {
            return Err(End::Cancelled);
        }
        let (answer, ended) = ask_once_or_more(means, talk, model, effort, spent, out).await;
        let Some(answer) = answer else {
            return ended;
        };
        let stop = match ended {
            Ok(()) => answer.stop(),
            Err(end) => {
                // What the rider has read of it stays in the conversation.
                talk.messages.extend(answer.messages(false));
                return Err(end);
            }
        };
        // Only an answer that waits for its calls keeps them: any other would leave them
        // without results.
        let calls = answer.calls();
        let is_whole = match stop {
            Some(Stop::Calls) => true,
            Some(Stop::Done) => calls.is_empty(),
            Some(Stop::Refused) => return Err(End::Declined),
            Some(Stop::Full) => return Err(failure::full().into()),
            Some(Stop::TooLong | Stop::Unknown) | None => false,
        };
        talk.messages.extend(answer.messages(is_whole));
        if answer.is_counted() {
            let tokens = answer.tokens();
            let all = tokens.all_input().saturating_add(tokens.output);
            talk.counted = Some((all, talk.messages.len()));
        }
        match stop {
            Some(Stop::Calls) if !calls.is_empty() => {
                if run_calls(means, talk, calls, spent, out).await {
                    return Err(failure::too_many_steps().into());
                }
            }
            Some(Stop::Calls | Stop::Done) => return Ok(()),
            Some(Stop::TooLong) => return Err(failure::too_long().into()),
            _ => return Err(failure::cut().into()),
        }
    }
}

/// Runs the calls of an answer, one after the other, and adds all their results to the
/// history. Says whether a cap was reached.
async fn run_calls(
    means: &Means,
    talk: &mut Talk,
    calls: Vec<Call>,
    spent: &mut Spent,
    out: &Out,
) -> bool {
    let limits = &means.limits;
    let mut capped = spent.output >= limits.output_budget;
    let mut results = Vec::with_capacity(calls.len());
    for call in calls {
        let not_run = |text: &str| (text.to_owned(), true);
        let (text, is_error) = if out.cancel.is_cancelled() {
            not_run(NOT_RUN_STOPPED)
        } else if let Some(known) = spent.done.get(&call.id) {
            // The same call of the model's twice: it is not run a second time.
            (known.clone(), true)
        } else if capped || spent.calls >= limits.max_calls {
            capped = true;
            not_run(NOT_RUN_CAPPED)
        } else {
            spent.calls += 1;
            run_call(means, &call, spent, out).await
        };
        let text = bounded(text, limits.tool_result);
        spent.done.insert(call.id.clone(), text.clone());
        results.push(CallResult {
            id: call.id,
            text,
            is_error,
        });
    }
    talk.messages.extend(means.dialect.results(&results));
    capped || spent.bad_calls >= limits.max_bad_calls
}

/// `text`, or where it is longer than `longest` characters its first lines within them and
/// a last line that says so. A text of one line is cut after a comma.
fn bounded(mut text: String, longest: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(longest) else {
        return text;
    };
    // A line or a comma in the first half would throw most of it away.
    let last = |mark| text[..end].rfind(mark).filter(|&at| at > end / 2);
    let at = last('\n')
        .or_else(|| last(',').map(|at| at + 1))
        .unwrap_or(end);
    text.truncate(at);
    text.push('\n');
    text.push_str(CUT);
    text
}

/// A value with the keys of every object in it in their order, so that the same arguments
/// written in another order are the same.
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut keys: Vec<&String> = object.keys().collect();
            keys.sort();
            let sorted = keys
                .into_iter()
                .map(|key| (key.clone(), sorted(&object[key])));
            Value::Object(sorted.collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// Runs one call, and says what came of it and whether that is an error.
async fn run_call(means: &Means, call: &Call, spent: &mut Spent, out: &Out) -> (String, bool) {
    let limits = &means.limits;
    let tool: String = call.name.chars().take(NAME).collect();
    let spec = means.tools.iter().find(|spec| spec.name == call.name);
    let writes = spec.is_some_and(|spec| spec.writes);
    out.emit(TurnEvent::ToolStarted {
        call: call.id.clone(),
        tool: tool.clone(),
    })
    .await;
    if spec.is_none() || call.arguments.is_err() {
        spent.bad_calls += 1;
    }
    let (text, is_error) = match &call.arguments {
        // What is no object reaches no tool: the model reads what it wrote.
        Err(raw) => (json!({"INVALID_JSON": raw}).to_string(), true),
        Ok(arguments) => {
            let arguments = Value::Object(arguments.clone());
            let key = (call.name.clone(), sorted(&arguments).to_string());
            if spent.unknown.contains(&key) {
                (UNKNOWN.to_owned(), true)
            } else {
                let cancel = out.cancel.child_token();
                let toolbox = means.toolbox.clone();
                let name = call.name.clone();
                let stopping = cancel.clone();
                // A task of its own: a tool that is not waited for any longer still
                // ends what it began and records the call.
                let mut running =
                    tokio::spawn(async move { toolbox.call(&name, arguments, stopping).await });
                let answered = tokio::select! {
                    biased;
                    answered = &mut running => Some(answered),
                    () = out.cancel.cancelled() => None,
                    () = tokio::time::sleep(limits.tool) => None,
                };
                let answered = match answered {
                    Some(answered) => Some(answered),
                    None => {
                        cancel.cancel();
                        tokio::time::timeout(limits.interrupt, &mut running)
                            .await
                            .ok()
                    }
                };
                match answered {
                    Some(Ok(outcome)) => (outcome.text, outcome.is_error),
                    _ if writes => {
                        spent.unknown.insert(key);
                        (UNKNOWN.to_owned(), true)
                    }
                    _ => (NO_ANSWER.to_owned(), true),
                }
            }
        }
    };
    out.emit(TurnEvent::ToolFinished {
        call: call.id.clone(),
        tool,
        failed: is_error,
    })
    .await;
    (text, is_error)
}

/// How one request ended that did not bring a whole answer.
enum Broken {
    Cancelled,
    Refused(Refusal),
    /// No connection, or none that answered.
    Unreached,
    Failed(Failure),
}

/// What another request may take.
struct Room {
    max_tokens: u32,
    within: Duration,
}

/// Whether the turn and the conversation have room for another request.
fn room_for(means: &Means, spent: &Spent) -> Result<Room, End> {
    let limits = &means.limits;
    let budget = limits.output_budget.saturating_sub(spent.output);
    if spent.rounds >= limits.max_rounds || budget < limits.min_answer_tokens.max(1) {
        return Err(failure::too_many_steps().into());
    }
    let left = limits.turn.saturating_sub(spent.model);
    if left < limits.min_answer_time.min(limits.turn / 10) {
        return Err(failure::stalled().into());
    }
    let max_tokens = u32::try_from(budget)
        .unwrap_or(u32::MAX)
        .min(limits.max_tokens);
    Ok(Room {
        max_tokens,
        within: limits.response.min(left),
    })
}

/// Asks the model, again where the service says that it may take it a moment later. Gives
/// the latest answer, whole or not; none where nothing could be asked. Every request counts
/// against the turn's caps.
async fn ask_once_or_more(
    means: &Means,
    talk: &Talk,
    model: &str,
    effort: Option<&str>,
    spent: &mut Spent,
    out: &Out,
) -> (Option<Box<dyn Answer>>, Result<(), End>) {
    let limits = &means.limits;
    let mut tries = 0;
    let mut has_begun = false;
    let mut retried_begun = false;
    let mut latest = None;
    loop {
        let room = match room_for(means, spent) {
            Ok(room) => room,
            Err(end) => return (latest, Err(end)),
        };
        let ask = Ask {
            model,
            system: &means.system,
            tools: &means.tools,
            history: &talk.messages,
            max_tokens: room.max_tokens,
            effort,
        };
        let request = means.dialect.request(&ask);
        let estimate = talk.estimate(&request);
        if estimate > limits.conversation_input {
            return (latest, Err(End::Grown));
        }
        spent.rounds += 1;
        let mut answer = means.dialect.answer();
        let mut has_spoken = false;
        let began = Instant::now();
        let broken = ask_once(
            means,
            request,
            room.within,
            answer.as_mut(),
            &mut has_spoken,
            out,
        )
        .await;
        spent.model += began.elapsed();
        count(answer.as_ref(), &broken, estimate, spent, out).await;
        has_begun |= answer.has_begun();
        let refusal = match broken {
            Ok(()) => return (Some(answer), Ok(())),
            Err(Broken::Cancelled) => return (Some(answer), Err(End::Cancelled)),
            Err(Broken::Unreached) => {
                return (Some(answer), Err(failure::unreached().into()));
            }
            Err(Broken::Failed(failure)) => return (Some(answer), Err(failure.into())),
            Err(Broken::Refused(refusal)) => refusal,
        };
        let pause = refusal.wait.unwrap_or_else(|| {
            limits
                .retry_pause
                .saturating_mul(2u32.saturating_pow(tries))
        });
        // Words that the rider has read are not said a second time, and an answer of which
        // something had come, which is paid, is asked for once more at the most.
        if has_spoken
            || refusal.is_final
            || !refusal.fault.is_passing()
            || tries >= limits.max_retries
            || pause > limits.retry_longest
            || retried_begun
            || room_for(means, spent).is_err()
        {
            return (Some(answer), Err(failure::refused(refusal).into()));
        }
        retried_begun = has_begun;
        tries += 1;
        latest = Some(answer);
        out.emit(TurnEvent::Retrying(format!(
            "The coach cannot be reached; trying again ({tries})."
        )))
        .await;
        tokio::select! {
            () = out.cancel.cancelled() => return (latest, Err(End::Cancelled)),
            () = tokio::time::sleep(pause) => {}
        }
    }
}

/// Counts what one request took, and tells of it if it took anything.
async fn count(
    answer: &dyn Answer,
    broken: &Result<(), Broken>,
    estimate: u64,
    spent: &mut Spent,
    out: &Out,
) {
    let mut tokens = answer.tokens();
    if !answer.is_counted() {
        match broken {
            // Turned away, or never there: nothing was read.
            Err(Broken::Refused(_) | Broken::Unreached) => {}
            // It may have been read all the same.
            _ => tokens.input = estimate,
        }
    }
    let usage = Usage {
        input_tokens: tokens.all_input(),
        cache_read_tokens: tokens.cache_read,
        cache_written_tokens: tokens.cache_written,
        output_tokens: tokens.output,
        ..Usage::default()
    };
    spent.input = spent.input.saturating_add(usage.input_tokens);
    spent.cache_read = spent.cache_read.saturating_add(tokens.cache_read);
    spent.cache_written = spent.cache_written.saturating_add(tokens.cache_written);
    spent.output = spent.output.saturating_add(tokens.output);
    if usage.input_tokens > 0 || usage.output_tokens > 0 {
        let is_estimate = broken.is_err() || !answer.is_counted();
        out.emit(TurnEvent::Spent { usage, is_estimate }).await;
    }
}

/// Sends one request and reads its answer into `answer`.
async fn ask_once(
    means: &Means,
    request: Request,
    within: Duration,
    answer: &mut dyn Answer,
    has_spoken: &mut bool,
    out: &Out,
) -> Result<(), Broken> {
    let limits = &means.limits;
    let header = means.dialect.key_header();
    out.handed_over.store(true, Ordering::Release);
    let mut sent = http::send(&means.key, header, request, limits.response);
    let end = Instant::now() + within;
    let mut quiet = Instant::now() + limits.silence;
    let mut is_taken = false;
    let mut data = String::new();
    loop {
        let next = tokio::select! {
            biased;
            () = out.cancel.cancelled() => return Err(Broken::Cancelled),
            () = tokio::time::sleep_until(end.min(quiet)) => {
                return Err(Broken::Failed(failure::stalled()));
            }
            next = sent.next() => next,
        };
        quiet = Instant::now() + limits.silence;
        match next {
            Some(http::Got::Taken) => is_taken = true,
            Some(http::Got::Refused {
                status,
                headers,
                body,
            }) => {
                let refusal = means.dialect.refused(status, &headers, &body);
                return Err(Broken::Refused(refusal));
            }
            Some(http::Got::Unreached) => return Err(Broken::Unreached),
            Some(http::Got::Line(line)) => {
                if let Some(more) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(more.strip_prefix(' ').unwrap_or(more));
                } else if line.is_empty() && !data.is_empty() {
                    match answer.read(&data).map_err(Broken::Refused)? {
                        Piece::Nothing => {}
                        Piece::Text(text) => {
                            *has_spoken = true;
                            out.emit(TurnEvent::Text(text)).await;
                        }
                        Piece::End => return Ok(()),
                    }
                    data.clear();
                }
            }
            Some(http::Got::Over) | None if is_taken => {
                return Err(Broken::Failed(failure::cut()));
            }
            Some(http::Got::Over) | None => return Err(Broken::Unreached),
        }
    }
}
