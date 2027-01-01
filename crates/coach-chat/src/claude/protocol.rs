//! The lines of `--output-format stream-json`, made into events. Tolerant of
//! what it does not know; strict about what the child is able to do.
//!
//! The shapes are those seen with Claude Code 2.1.357. The interrupt message in
//! particular is not in its documentation: treat it as liable to change.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::backend::{Failure, FailureKind, Quota, TurnEvent, Usage};
use crate::claude_check::{self, check_start, not_isolated, qualified};

/// The line that says what the rider said.
pub(super) fn user_line(text: &str) -> String {
    let message = json!({"type": "user", "message": {"role": "user", "content": text}});
    format!("{message}\n")
}

/// The line that stops the turn.
pub(super) fn interrupt_line() -> String {
    let message = json!({
        "type": "control_request",
        "request_id": "interrupt-1",
        "request": {"subtype": "interrupt"},
    });
    format!("{message}\n")
}

/// What is remembered from line to line in a turn.
#[derive(Debug, Default)]
pub(super) struct Reading {
    /// Whether the child has begun the turn.
    pub(super) is_begun: bool,
    /// Whether the child has shown, in a start message, that it can use the app's
    /// tools and nothing else. It stays so for as long as the child lives, and each
    /// further start message is checked again.
    pub(super) is_checked: bool,
    /// The tools that have not returned, by call.
    pub(super) calls: BTreeMap<String, String>,
    /// The kind of the last API error.
    category: String,
    /// The limit of the subscription last told.
    quota: Option<Quota>,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Whether a line is something the child did: said, called or finished.
fn is_deed(line: &Value) -> bool {
    match text(&line["type"]) {
        "stream_event" => line["event"]["delta"]["type"] == "text_delta",
        "assistant" => list(&line["message"]["content"]).next().is_some(),
        "user" => true,
        "result" => !line["is_error"].as_bool().unwrap_or(false),
        _ => false,
    }
}

fn usage(line: &Value, quota: Option<Quota>) -> Usage {
    let tokens = &line["usage"];
    let count = |key: &str| tokens[key].as_u64().unwrap_or(0);
    Usage {
        duration_ms: line["duration_ms"].as_u64().unwrap_or(0),
        input_tokens: count("input_tokens")
            + count("cache_read_input_tokens")
            + count("cache_creation_input_tokens"),
        output_tokens: count("output_tokens"),
        quota,
        ..Usage::default()
    }
}

impl Reading {
    fn failed(&self, status: Option<u64>, message: &str) -> Failure {
        let mut failure = claude_check::failure(&self.category, status, message);
        self.resets_in(&mut failure);
        failure
    }

    /// A limit that is reached starts afresh when the subscription's does.
    fn resets_in(&self, failure: &mut Failure) {
        if failure.kind == FailureKind::UsageLimit {
            failure.retry_at_unix_ms = self.quota.as_ref().and_then(|q| q.resets_at_unix_ms);
        }
    }

    /// The events one line stands for. The turn is over after one that
    /// [is last](TurnEvent::is_last).
    pub(super) fn read(&mut self, line: &Value) -> Vec<TurnEvent> {
        let mut events = Vec::new();
        if !self.is_checked && is_deed(line) && line["error"].is_null() {
            return vec![TurnEvent::Failed(not_isolated())];
        }
        match (text(&line["type"]), text(&line["subtype"])) {
            ("system", "init") => {
                self.is_begun = true;
                if let Err(failure) = check_start(line) {
                    self.is_checked = false;
                    return vec![TurnEvent::Failed(failure)];
                }
                self.is_checked = true;
                if let Some(session) = line["session_id"].as_str() {
                    events.push(TurnEvent::Session(session.to_owned()));
                }
            }
            ("system", "api_retry") => {
                self.category = text(&line["error"]).to_owned();
                let mut event = claude_check::retry(line);
                if let TurnEvent::Failed(failure) = &mut event {
                    self.resets_in(failure);
                }
                events.push(event);
            }
            ("rate_limit_event", _) => {
                let info = &line["rate_limit_info"];
                let window = text(&info["rateLimitType"]);
                self.quota = Some(Quota {
                    window: window.to_owned(),
                    used_share: info["unifiedWindows"][window]["utilization"].as_f64(),
                    resets_at_unix_ms: info["resetsAt"].as_i64().map(|s| s.saturating_mul(1000)),
                });
            }
            ("stream_event", _) => {
                let delta = &line["event"]["delta"];
                if delta["type"] == "text_delta" {
                    events.push(TurnEvent::Text(text(&delta["text"]).to_owned()));
                }
            }
            ("assistant", _) => {
                if let Some(category) = line["error"].as_str() {
                    self.category = category.to_owned();
                }
                for block in list(&line["message"]["content"]) {
                    if block["type"] == "tool_use" {
                        let call = text(&block["id"]).to_owned();
                        let name = text(&block["name"]);
                        let tool = name.rsplit("__").next().unwrap_or(name).to_owned();
                        if !coach_mcp::tools()
                            .iter()
                            .any(|one| qualified(one.name) == name)
                        {
                            events.push(TurnEvent::Failed(not_isolated()));
                            return events;
                        }
                        self.calls.insert(call.clone(), tool.clone());
                        events.push(TurnEvent::ToolStarted { call, tool });
                    }
                }
            }
            ("user", _) => {
                for block in list(&line["message"]["content"]) {
                    if block["type"] == "tool_result" {
                        let call = text(&block["tool_use_id"]).to_owned();
                        if let Some(tool) = self.calls.remove(&call) {
                            let failed = block["is_error"].as_bool().unwrap_or(false);
                            events.push(TurnEvent::ToolFinished { call, tool, failed });
                        }
                    }
                }
            }
            ("result", _) => {
                // `subtype` can say success of a turn that failed.
                events.push(if line["is_error"].as_bool().unwrap_or(false) {
                    let mut message = text(&line["result"]).to_owned();
                    if message.is_empty() {
                        message = list(&line["errors"])
                            .map(text)
                            .collect::<Vec<_>>()
                            .join("; ");
                    }
                    let status = line["api_error_status"].as_u64();
                    TurnEvent::Failed(self.failed(status, &message))
                } else {
                    TurnEvent::Ended(usage(line, self.quota.clone()))
                });
            }
            _ => {}
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init(tools: Value, servers: Value) -> Value {
        json!({"type": "system", "subtype": "init", "session_id": "s", "tools": tools, "mcp_servers": servers})
    }

    fn one(line: &Value) -> Option<TurnEvent> {
        Reading::default().read(line).pop()
    }

    fn kind(line: &Value) -> Option<FailureKind> {
        match one(line) {
            Some(TurnEvent::Failed(failure)) => Some(failure.kind),
            _ => None,
        }
    }

    #[test]
    fn a_child_with_more_than_our_tools_is_refused() {
        let ours = json!([{"name": "coach", "status": "connected"}]);
        let line = init(json!([qualified("get_rider")]), ours.clone());
        assert_eq!(one(&line), Some(TurnEvent::Session("s".to_owned())));
        for line in [
            init(json!([qualified("get_rider"), "Bash"]), ours.clone()),
            init(json!([qualified("run_shell")]), ours.clone()),
            init(
                json!([qualified("get_rider")]),
                json!([{"name": "coach", "status": "connected"}, {"name": "mail"}]),
            ),
        ] {
            assert_eq!(kind(&line), Some(FailureKind::NotIsolated), "{line}");
        }
        let line = init(json!([]), json!([{"name": "coach", "status": "failed"}]));
        assert_eq!(kind(&line), Some(FailureKind::NoTools));
        assert_eq!(
            kind(&init(json!([]), json!([]))),
            Some(FailureKind::NoTools)
        );
    }

    #[test]
    fn a_start_that_does_not_name_its_tools_is_refused() {
        let ours = json!([{"name": "coach", "status": "connected"}]);
        let renamed = json!({"type": "system", "subtype": "init", "session_id": "s",
            "available_tools": ["Bash"], "mcp_servers": ours});
        for line in [renamed, init(json!([]), ours)] {
            assert_eq!(kind(&line), Some(FailureKind::NotIsolated), "{line}");
        }
    }

    #[test]
    fn nothing_is_taken_from_a_child_before_it_has_said_what_it_can_do() {
        let ours = qualified("get_rider");
        for line in [
            json!({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": "Hi"}}}),
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t", "name": ours}]}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Hi"}]}}),
            json!({"type": "result", "is_error": false}),
        ] {
            assert_eq!(kind(&line), Some(FailureKind::NotIsolated), "{line}");
        }
        // A tool that is not the app's, whatever the start said.
        let mut reading = Reading::default();
        let servers = json!([{"name": "coach", "status": "connected"}]);
        reading.read(&init(json!([ours]), servers));
        let call = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "t", "name": "Bash"}]}});
        assert!(matches!(
            reading.read(&call).pop(),
            Some(TurnEvent::Failed(failure)) if failure.kind == FailureKind::NotIsolated
        ));
    }

    #[test]
    fn errors_are_told_apart() {
        let result = |status: Value, text: &str| {
            json!({"type": "result", "subtype": "success", "is_error": true,
                   "api_error_status": status, "result": text})
        };
        let expected = [
            (
                result(Value::Null, "Not logged in · Please run /login"),
                FailureKind::NotLoggedIn,
            ),
            (
                result(json!(401), "Invalid API key"),
                FailureKind::NotLoggedIn,
            ),
            (result(json!(429), "slow down"), FailureKind::UsageLimit),
            (result(json!(404), "no such model"), FailureKind::NoModel),
            (
                result(json!(403), "Please upgrade your plan."),
                FailureKind::NoPlan,
            ),
            (
                result(json!(400), "Credit balance is too low"),
                FailureKind::NoPlan,
            ),
            (result(json!(529), "Overloaded"), FailureKind::Service),
            (
                result(Value::Null, "You've hit your limit"),
                FailureKind::UsageLimit,
            ),
        ];
        for (line, kind_expected) in expected {
            assert_eq!(kind(&line), Some(kind_expected), "{line}");
        }
    }

    #[test]
    fn usage_and_quota_are_passed_on() {
        let mut reading = Reading {
            is_checked: true,
            ..Reading::default()
        };
        let quota = json!({"type": "rate_limit_event", "rate_limit_info": {
            "rateLimitType": "five_hour", "resetsAt": 1_800_000_000,
            "unifiedWindows": {"five_hour": {"utilization": 0.25}}}});
        assert!(reading.read(&quota).is_empty());
        let result = json!({"type": "result", "is_error": false, "duration_ms": 1200,
            "usage": {"input_tokens": 3, "cache_read_input_tokens": 100, "output_tokens": 40}});
        let events = reading.read(&result);
        let [TurnEvent::Ended(usage)] = events.as_slice() else {
            unreachable!("{events:?}")
        };
        assert_eq!((usage.input_tokens, usage.output_tokens), (103, 40));
        assert_eq!(
            usage.quota.as_ref().and_then(|q| q.resets_at_unix_ms),
            Some(1_800_000_000_000)
        );
    }
}
