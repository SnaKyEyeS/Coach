//! Anthropic's Messages API, over HTTP: the request, the events of its stream, its errors.
//! Nothing here has been tried against the real service.

use std::time::Duration;

use serde_json::{Map, Value, json};
use ureq::http::HeaderMap;

use super::dialect::{
    Answer, Ask, Call, CallResult, Dialect, Fault, Piece, Refusal, Request, Stop, Tokens,
};

const VERSION: &str = "2026-10-21";

pub(super) struct Messages;

fn headers() -> Vec<(&'static str, String)> {
    vec![("anthropic-version", VERSION.to_owned())]
}

impl Dialect for Messages {
    fn request(&self, ask: &Ask<'_>) -> Request {
        let tools: Vec<Value> = ask
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.schema,
                })
            })
            .collect();
        // Two places where the service keeps what it has read: after the tools and the
        // instructions, which never change, and at the end of the conversation.
        let mut body = json!({
            "model": ask.model,
            "max_tokens": ask.max_tokens,
            "stream": true,
            "cache_control": {"type": "ephemeral"},
            "system": [{
                "type": "text",
                "text": ask.system,
                "cache_control": {"type": "ephemeral"},
            }],
            "tools": tools,
            "messages": ask.history,
        });
        if let Some(effort) = ask.effort {
            body["output_config"] = json!({"effort": effort});
        }
        Request {
            path: "/v1/messages".to_owned(),
            headers: headers(),
            body: Some(body),
        }
    }

    fn check(&self, model: &str) -> Request {
        Request {
            path: format!("/v1/models/{model}"),
            headers: headers(),
            body: None,
        }
    }

    fn key_header(&self) -> (&'static str, &'static str) {
        ("x-api-key", "")
    }

    fn said(&self, text: &str) -> Value {
        json!({"role": "user", "content": [{"type": "text", "text": text}]})
    }

    fn results(&self, results: &[CallResult]) -> Vec<Value> {
        let blocks: Vec<Value> = results
            .iter()
            .map(|result| {
                let mut block = json!({
                    "type": "tool_result",
                    "tool_use_id": result.id,
                    "content": result.text,
                });
                if result.is_error {
                    block["is_error"] = true.into();
                }
                block
            })
            .collect();
        vec![json!({"role": "user", "content": blocks})]
    }

    fn leave_out(&self, turn: &mut [Value], instead: &str) {
        let Some((first, rest)) = turn.split_first_mut() else {
            return;
        };
        *first = self.said(instead);
        let is_thought = |block: &Value| {
            let kind = block["type"].as_str();
            matches!(kind, Some("thinking" | "redacted_thinking"))
        };
        for message in rest {
            if let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) {
                blocks.retain(|block| !is_thought(block));
            }
        }
    }

    fn answer(&self) -> Box<dyn Answer> {
        Box::<Reading>::default()
    }

    fn refused(&self, status: u16, headers: &HeaderMap, body: &str) -> Refusal {
        let body: Value = serde_json::from_str(body).unwrap_or_default();
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let mut fault = fault(&body["error"]).unwrap_or(match status {
            401 => Fault::BadKey,
            402 => Fault::NoCredit,
            403 => Fault::Forbidden,
            404 => Fault::NoModel,
            413 => Fault::TooLarge,
            429 => Fault::RateLimit,
            529 => Fault::Busy,
            500..=599 => Fault::Server,
            400 => Fault::Invalid,
            _ => Fault::Other,
        });
        // A status that says to wait is believed over an unknown body; one that is no
        // error of the service's, such as a redirect, is never tried again.
        if !(400..=599).contains(&status) {
            fault = Fault::Other;
        }
        Refusal {
            fault,
            wait: header("retry-after")
                .and_then(|value| value.trim().parse().ok())
                .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()),
            is_final: header("x-should-retry") == Some("false"),
        }
    }
}

/// What an error object stands for, if it is one that is known.
fn fault(error: &Value) -> Option<Fault> {
    let spent = error["details"]["error_code"] == "enforced_spend_limit_reached";
    // A key without credit has been refused as a bad request, which only its words told.
    let broke = error["message"]
        .as_str()
        .is_some_and(|words| words.contains("credit balance is too low"));
    Some(match error["type"].as_str()? {
        _ if spent => Fault::NoCredit,
        "invalid_request_error" if broke => Fault::NoCredit,
        "authentication_error" => Fault::BadKey,
        "billing_error" => Fault::NoCredit,
        "permission_error" => Fault::Forbidden,
        "not_found_error" => Fault::NoModel,
        "request_too_large" => Fault::TooLarge,
        "rate_limit_error" => Fault::RateLimit,
        "overloaded_error" => Fault::Busy,
        "api_error" | "timeout_error" => Fault::Server,
        "invalid_request_error" => Fault::Invalid,
        _ => return None,
    })
}

/// A block of an answer: as it started, with what came after.
struct Block {
    index: u64,
    block: Value,
    /// The arguments of a call, as text, as far as they came.
    arguments: String,
}

#[derive(Default)]
struct Reading {
    blocks: Vec<Block>,
    reason: Option<String>,
    is_over: bool,
    tokens: Tokens,
    is_counted: bool,
    /// Bytes of what came of the blocks, for the estimate of a broken answer.
    received: u64,
}

/// Bytes of an answer that are taken for a token where the service has not counted; few, so
/// that the count is not too small.
const BYTES_A_TOKEN: u64 = 3;

/// Adds to the text of a field of a block.
fn add(block: &mut Value, field: &str, more: &str) {
    match &mut block[field] {
        Value::String(text) => text.push_str(more),
        other => *other = more.into(),
    }
}

/// Whether a block that starts can be kept: an object with a kind, and what is acted on
/// or sent back is of the sort that it has to be.
fn is_readable(block: &Value) -> bool {
    let filled = |field: &str| block[field].as_str().is_some_and(|text| !text.is_empty());
    match block["type"].as_str() {
        Some("text") => block["text"].is_string(),
        Some("tool_use") => filled("id") && filled("name"),
        Some(_) => true,
        None => false,
    }
}

/// The arguments of a call: what came in pieces, or else what the block started with.
fn arguments(block: &Block) -> Result<Map<String, Value>, String> {
    if block.arguments.trim().is_empty() {
        return Ok(block.block["input"]
            .as_object()
            .cloned()
            .unwrap_or_default());
    }
    serde_json::from_str(&block.arguments).map_err(|_| block.arguments.clone())
}

impl Reading {
    /// Takes what a block brings into it. What does not fit the block's kind is not its
    /// own and is passed over.
    fn delta(&mut self, index: u64, delta: &Value) -> Piece {
        let Some(block) = self.blocks.iter_mut().rfind(|block| block.index == index) else {
            return Piece::Nothing;
        };
        let text = |field: &str| delta[field].as_str().unwrap_or_default();
        let (kind, field) = match delta["type"].as_str() {
            Some("text_delta") => ("text", "text"),
            Some("input_json_delta") => ("tool_use", "partial_json"),
            Some("thinking_delta") => ("thinking", "thinking"),
            Some("signature_delta") => ("thinking", "signature"),
            _ => return Piece::Nothing,
        };
        self.received = self.received.saturating_add(text(field).len() as u64);
        if block.block["type"] != kind {
            return Piece::Nothing;
        }
        match kind {
            "tool_use" => block.arguments.push_str(text(field)),
            _ => add(&mut block.block, field, text(field)),
        }
        match kind {
            "text" => Piece::Text(text(field).to_owned()),
            _ => Piece::Nothing,
        }
    }

    fn count(&mut self, usage: &Value) {
        let of = |field: &str| usage[field].as_u64();
        // All counts are of the whole answer so far.
        let raise = |count: &mut u64, field: &str| *count = of(field).unwrap_or(0).max(*count);
        raise(&mut self.tokens.input, "input_tokens");
        raise(&mut self.tokens.cache_read, "cache_read_input_tokens");
        raise(
            &mut self.tokens.cache_written,
            "cache_creation_input_tokens",
        );
        raise(&mut self.tokens.output, "output_tokens");
        self.is_counted |= usage.is_object();
    }
}

impl Answer for Reading {
    fn read(&mut self, data: &str) -> Result<Piece, Refusal> {
        let event: Value = serde_json::from_str(data).map_err(|_| Fault::Unreadable)?;
        let index = event["index"].as_u64().unwrap_or_default();
        match event["type"].as_str() {
            Some("message_start") => self.count(&event["message"]["usage"]),
            Some("content_block_start") => {
                let block = event["content_block"].clone();
                if !is_readable(&block) {
                    return Err(Fault::Unreadable.into());
                }
                let first = block["text"].as_str().unwrap_or_default().to_owned();
                self.blocks.push(Block {
                    index,
                    block,
                    arguments: String::new(),
                });
                self.received = self.received.saturating_add(first.len() as u64);
                if !first.is_empty() {
                    return Ok(Piece::Text(first));
                }
            }
            Some("content_block_delta") => return Ok(self.delta(index, &event["delta"])),
            Some("message_delta") => {
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    self.reason = Some(reason.to_owned());
                }
                self.count(&event["usage"]);
            }
            Some("message_stop") => {
                self.is_over = true;
                return Ok(Piece::End);
            }
            Some("error") => return Err(fault(&event["error"]).unwrap_or(Fault::Server).into()),
            // Signs of life, and events that a later version may bring.
            _ => {}
        }
        Ok(Piece::Nothing)
    }

    fn stop(&self) -> Option<Stop> {
        if !self.is_over {
            return None;
        }
        Some(match self.reason.as_deref() {
            Some("tool_use") => Stop::Calls,
            Some("max_tokens") => Stop::TooLong,
            Some("refusal") => Stop::Refused,
            Some("model_context_window_exceeded") => Stop::Full,
            Some("end_turn" | "stop_sequence") => Stop::Done,
            _ => Stop::Unknown,
        })
    }

    fn tokens(&self) -> Tokens {
        let mut tokens = self.tokens;
        if !self.is_over {
            tokens.output = tokens.output.max(self.received / BYTES_A_TOKEN);
        }
        tokens
    }

    fn is_counted(&self) -> bool {
        self.is_counted
    }

    fn has_begun(&self) -> bool {
        !self.blocks.is_empty()
    }

    fn calls(&self) -> Vec<Call> {
        self.blocks
            .iter()
            .filter(|block| block.block["type"] == "tool_use")
            .map(|block| {
                let text = |field: &str| block.block[field].as_str().unwrap_or_default();
                Call {
                    id: text("id").to_owned(),
                    name: text("name").to_owned(),
                    arguments: arguments(block),
                }
            })
            .collect()
    }

    fn messages(&self, whole: bool) -> Vec<Value> {
        // The blocks go back as they came, in their order: the service refuses a thought
        // or a signature that was changed.
        let content: Vec<Value> = self
            .blocks
            .iter()
            .filter(|block| whole || block.block["type"] == "text")
            .filter(|block| block.block["type"] != "text" || block.block["text"] != "")
            .map(|one| {
                let mut block = one.block.clone();
                if block["type"] == "tool_use" {
                    block["input"] = arguments(one).unwrap_or_default().into();
                }
                block
            })
            .collect();
        if content.is_empty() {
            return Vec::new();
        }
        vec![json!({"role": "assistant", "content": content})]
    }
}
