//! One turn: the model is asked, its tools are run here, and it is asked again, until it
//! has answered or something ends it.
//!
//! The history of a conversation is only added to, and whenever a turn ends, by whatever
//! cause, every call in it has its result.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use coach_mcp::{ToolSpec, Toolbox};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::dialect::{Answer, Ask, Call, CallResult, Dialect, Piece, Refusal, Stop};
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
    output: u64,
    /// How long the model has taken; the tools are not counted.
    model: Duration,
    /// The calls whose outcome is not known, by tool and arguments.
    unknown: HashSet<(String, String)>,
    /// What came of each call, by its name in the model's answer.
    done: HashMap<String, String>,
}

/// Runs a turn on `history` and says how it ended.
pub(super) async fn run(
    means: &Means,
    history: &mut Vec<Value>,
    model: &str,
    effort: Option<&str>,
    said: &str,
    out: &Out,
) {
    let began = Instant::now();
    let mut spent = Spent::default();
    history.push(means.dialect.said(said));
    let ended = turn(means, history, model, effort, &mut spent, out).await;
    out.end(match ended {
        _ if out.cancel.is_cancelled() => TurnEvent::Cancelled,
        Ok(()) => TurnEvent::Ended(Usage {
            duration_ms: u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
            input_tokens: spent.input,
            output_tokens: spent.output,
            quota: None,
        }),
        Err(End::Cancelled) => TurnEvent::Cancelled,
        Err(End::Failed(failure)) => TurnEvent::Failed(failure),
    });
}

async fn turn(
    means: &Means,
    history: &mut Vec<Value>,
    model: &str,
    effort: Option<&str>,
    spent: &mut Spent,
    out: &Out,
) -> Result<(), End> {
    let limits = &means.limits;
    loop {
        if out.cancel.is_cancelled() {
            return Err(End::Cancelled);
        }
        let budget = limits.output_budget.saturating_sub(spent.output);
        if spent.rounds >= limits.max_rounds || budget == 0 {
            return Err(failure::too_many_steps().into());
        }
        spent.rounds += 1;
        let max_tokens = u32::try_from(budget)
            .unwrap_or(u32::MAX)
            .min(limits.max_tokens);
        let ask = Ask {
            model,
            system: &means.system,
            tools: &means.tools,
            history,
            max_tokens,
            effort,
        };
        let (answer, ended) = ask_once_or_more(means, &ask, spent, out).await;
        spent.input += answer.tokens().input;
        spent.output += answer.tokens().output;
        let stop = match ended {
            Ok(()) => answer.stop(),
            Err(end) => {
                // What the rider has read of it stays in the conversation.
                history.extend(answer.messages(false));
                return Err(end);
            }
        };
        match stop {
            Some(Stop::Calls) => {
                let calls = answer.calls();
                history.extend(answer.messages(true));
                if calls.is_empty() {
                    return Ok(());
                }
                let capped = run_calls(means, history, calls, spent, out).await;
                if capped {
                    return Err(failure::too_many_steps().into());
                }
            }
            Some(Stop::Done) => {
                history.extend(answer.messages(true));
                return Ok(());
            }
            Some(Stop::TooLong) => {
                history.extend(answer.messages(false));
                return Err(failure::too_long().into());
            }
            Some(Stop::Refused) => return Err(failure::declined().into()),
            Some(Stop::Full) => return Err(failure::full().into()),
            None => {
                history.extend(answer.messages(false));
                return Err(failure::cut().into());
            }
        }
    }
}

/// Runs the calls of an answer, one after the other, and adds all their results to the
/// history. Says whether a cap was reached.
async fn run_calls(
    means: &Means,
    history: &mut Vec<Value>,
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
        spent.done.insert(call.id.clone(), text.clone());
        results.push(CallResult {
            id: call.id,
            text,
            is_error,
        });
    }
    history.extend(means.dialect.results(&results));
    capped || spent.bad_calls >= limits.max_bad_calls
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
            let key = (call.name.clone(), arguments.to_string());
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
    Failed(Failure),
}

/// Asks the model, again where the service says that it may take it a moment later. Gives
/// the latest answer, whole or not.
async fn ask_once_or_more(
    means: &Means,
    ask: &Ask<'_>,
    spent: &mut Spent,
    out: &Out,
) -> (Box<dyn Answer>, Result<(), End>) {
    let limits = &means.limits;
    let mut tries = 0;
    loop {
        let mut answer = means.dialect.answer();
        let mut has_spoken = false;
        let began = Instant::now();
        let left = limits.turn.saturating_sub(spent.model);
        let within = limits.response.min(left);
        let broken = ask_once(means, ask, within, answer.as_mut(), &mut has_spoken, out).await;
        spent.model += began.elapsed();
        let refusal = match broken {
            Ok(()) => return (answer, Ok(())),
            Err(Broken::Cancelled) => return (answer, Err(End::Cancelled)),
            Err(Broken::Failed(failure)) => return (answer, Err(failure.into())),
            Err(Broken::Refused(refusal)) => refusal,
        };
        let pause = refusal.wait.unwrap_or_else(|| {
            limits
                .retry_pause
                .saturating_mul(2u32.saturating_pow(tries))
        });
        // Words that the rider has read are not said a second time.
        if has_spoken
            || refusal.is_final
            || !refusal.fault.is_passing()
            || tries >= limits.max_retries
            || pause > limits.retry_longest
        {
            return (answer, Err(failure::refused(refusal).into()));
        }
        tries += 1;
        out.emit(TurnEvent::Retrying(format!(
            "The coach cannot be reached; trying again ({tries})."
        )))
        .await;
        tokio::select! {
            () = out.cancel.cancelled() => return (answer, Err(End::Cancelled)),
            () = tokio::time::sleep(pause) => {}
        }
    }
}

/// Sends one request and reads its answer into `answer`.
async fn ask_once(
    means: &Means,
    ask: &Ask<'_>,
    within: Duration,
    answer: &mut dyn Answer,
    has_spoken: &mut bool,
    out: &Out,
) -> Result<(), Broken> {
    let limits = &means.limits;
    let request = means.dialect.request(ask);
    let header = means.dialect.key_header();
    let mut got = http::send(&means.key, header, request, limits.response);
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
            next = got.recv() => next,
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
            Some(http::Got::Unreached) => return Err(Broken::Failed(failure::unreached())),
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
            Some(http::Got::Over) | None => return Err(Broken::Failed(failure::unreached())),
        }
    }
}
