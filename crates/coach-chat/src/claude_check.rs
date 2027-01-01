//! What is known of Claude Code, for both ways of speaking to it: the direct adapter
//! ([`claude`](crate::claude)) and its agent over the Agent Client Protocol
//! ([`acp`](crate::acp)).
//!
//! The shapes are Claude Code's own, as the direct adapter has seen them: its start message,
//! its wait before another try and the words of its errors. Over the protocol they come as
//! `_claude/sdkMessage` and as an error's `data.errorKind`; that is not verified yet (the real
//! trial, `tests/real_acp.rs`).

use serde_json::Value;

use crate::backend::{Failure, FailureKind, TurnEvent};
use coach_app_core::coach::{NOT_INSTALLED, NOT_SIGNED_IN};

/// The longest wait before another try that is worth sitting out, in milliseconds.
const LONGEST_RETRY_MS: u64 = 30_000;

/// The name Claude Code gives a tool of the app.
pub(crate) fn qualified(tool: &str) -> String {
    format!("mcp__{}__{tool}", coach_mcp::SERVER_NAME)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Whether a start message shows that Claude Code can do nothing but call the app's tools,
/// and reaches them; and, where a `mode` is given, that the turn runs in that one.
pub(crate) fn check_start(line: &Value, mode: Option<&str>) -> Result<(), Failure> {
    let ours: Vec<String> = coach_mcp::tools()
        .iter()
        .map(|tool| qualified(tool.name))
        .collect();
    let tools: Vec<_> = list(&line["tools"]).collect();
    let foreign_tool = tools
        .iter()
        .any(|tool| !ours.iter().any(|one| one == text(tool)));
    let servers: Vec<_> = list(&line["mcp_servers"]).collect();
    let foreign_server = servers
        .iter()
        .any(|server| text(&server["name"]) != coach_mcp::SERVER_NAME);
    // A start message that does not say the mode proves nothing of it.
    let other_mode = mode.is_some_and(|mode| text(&line["permissionMode"]) != mode);
    if foreign_tool || foreign_server || other_mode {
        return Err(not_isolated());
    }
    if servers.is_empty()
        || servers
            .iter()
            .any(|server| text(&server["status"]) == "failed")
    {
        return Err(failed(FailureKind::NoTools, false));
    }
    // A list that is missing or empty proves nothing: it may have another name now.
    if tools.is_empty() {
        return Err(not_isolated());
    }
    Ok(())
}

pub(crate) fn not_isolated() -> Failure {
    failed(FailureKind::NotIsolated, false)
}

/// What the rider reads of a failure of this kind, where Claude Code has its own sentence.
/// `is_busy`: the service said that it is at capacity.
pub(crate) fn sentence(kind: FailureKind, is_busy: bool) -> Option<&'static str> {
    Some(match kind {
        FailureKind::NotInstalled => NOT_INSTALLED,
        FailureKind::NotLoggedIn => NOT_SIGNED_IN,
        FailureKind::Outdated => "Update Claude Code, then try again.",
        FailureKind::NoPlan => "The coach needs a Claude plan that includes Claude Code.",
        FailureKind::NoModel => {
            "The coach's model is not available with your account. Choose another in the \
             settings."
        }
        FailureKind::UsageLimit => {
            "You have reached the limit of your Claude subscription for now. Try again later."
        }
        FailureKind::NotIsolated => "Claude Code failed a safety check, so it was stopped.",
        FailureKind::NoTools => "Claude Code cannot reach the app's tools.",
        FailureKind::Stalled => "The coach did not finish in time. Try again.",
        FailureKind::Stopped => "Claude Code stopped without an answer. Try again.",
        FailureKind::Service if is_busy => "Claude is busy. Try again in a moment.",
        FailureKind::Service => "Cannot reach the coach. Check your connection.",
        _ => return None,
    })
}

/// A failure of this kind with Claude Code's sentence for it.
pub(crate) fn failed(kind: FailureKind, is_busy: bool) -> Failure {
    Failure::new(
        kind,
        sentence(kind, is_busy).unwrap_or("Cannot reach the coach. Check your connection."),
    )
}

/// What kind of failure Claude Code means, if it can be told from the category of its error,
/// the status of the request or its words; and whether the service is busy. What it says
/// itself names things the rider does not know, so it is only sorted, never shown.
pub(crate) fn sort(
    category: &str,
    status: Option<u64>,
    message: &str,
) -> Option<(FailureKind, bool)> {
    let message = message.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
    // A refusal of the plan also counts as failed authentication: it goes first.
    let kind = if matches!(status, Some(402 | 403))
        || matches!(category, "billing_error" | "oauth_org_not_allowed")
        || has(&["credit balance", "upgrade your plan"])
    {
        FailureKind::NoPlan
    } else if category == "authentication_failed"
        || status == Some(401)
        || has(&["/login", "not logged in"])
    {
        FailureKind::NotLoggedIn
    } else if category == "model_not_found" || status == Some(404) {
        FailureKind::NoModel
    } else if category == "rate_limit"
        || status == Some(429)
        || has(&[
            "usage limit",
            "hit your limit",
            "session limit",
            "weekly limit",
        ])
    {
        FailureKind::UsageLimit
    } else if matches!(category, "overloaded" | "server_error") {
        return Some((FailureKind::Service, true));
    } else {
        return None;
    };
    Some((kind, false))
}

/// The status of the service's answer where only the words tell it: "API Error: 403 …".
pub(crate) fn status_in(words: &str) -> Option<u64> {
    let (_, after) = words.split_once("API Error: ")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    (digits.len() == 3).then(|| digits.parse().ok()).flatten()
}

/// The same with the usual failure where nothing tells.
pub(crate) fn failure(category: &str, status: Option<u64>, message: &str) -> Failure {
    let (kind, is_busy) = sort(category, status, message).unwrap_or((FailureKind::Service, false));
    failed(kind, is_busy)
}

/// What a `system` message with the subtype `api_retry` stands for: that it is tried again,
/// or, where the wait is too long to sit out, the failure that it will end in.
pub(crate) fn retry(line: &Value) -> TurnEvent {
    let category = text(&line["error"]);
    if line["retry_delay_ms"].as_u64().unwrap_or(0) > LONGEST_RETRY_MS {
        TurnEvent::Failed(failure(category, line["error_status"].as_u64(), ""))
    } else {
        let attempt = line["attempt"].as_u64().unwrap_or(1);
        TurnEvent::Retrying(format!(
            "The coach cannot be reached; trying again ({attempt})."
        ))
    }
}
