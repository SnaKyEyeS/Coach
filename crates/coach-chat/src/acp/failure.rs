//! What went wrong, in words for the rider. What an agent says itself is only sorted.

use std::io;

use agent_client_protocol::ErrorCode;
use jiff::Timestamp;
use serde_json::Value;

use super::profile::{AgentError, Profile};
use crate::backend::{Failure, FailureKind};

/// The limit of an account is reached. A draft of the protocol, so not among the crate's codes.
const QUOTA_EXCEEDED: i32 = -32003;
/// The service is at capacity. A draft as well.
const OVERLOADED: i32 = -32004;

/// Which kind of failure an error is, for an agent that does not say so in its own way.
fn sort(error: &AgentError) -> FailureKind {
    let message = error.message.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
    let code = error.code;
    if code == ErrorCode::AUTH_REQUIRED.value() {
        FailureKind::NotLoggedIn
    } else if code == QUOTA_EXCEEDED {
        FailureKind::UsageLimit
    } else if code == OVERLOADED {
        FailureKind::Service
    // The protocol has no code for the rest: an agent passes on what its service said.
    } else if has(&["credit balance", "upgrade your plan", "billing"]) {
        FailureKind::NoPlan
    } else if has(&["not logged in", "/login", "unauthorized", "authentication"]) {
        FailureKind::NotLoggedIn
    } else if has(&["model"]) && has(&["not found", "not available", "does not exist"]) {
        FailureKind::NoModel
    } else if has(&[
        "usage limit",
        "rate limit",
        "hit your limit",
        "session limit",
        "weekly limit",
        "quota",
    ]) {
        FailureKind::UsageLimit
    } else {
        FailureKind::Service
    }
}

/// Every text in a value, however deep. The names of its fields are none.
fn texts<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, found)),
        _ => {}
    }
}

/// Whether one text says that there is no such session.
fn says_lost(text: &str) -> bool {
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    (has(&["session", "conversation", "thread"])
        && has(&["not found", "no such", "does not exist"]))
        || has(&["no session found", "no conversation found"])
}

/// Whether the error may as well be of a program that ended as of a session that is not there:
/// Claude's adapter answers both with the protocol's "not found".
pub(super) fn may_have_ended(error: &AgentError) -> bool {
    error.code == ErrorCode::RESOURCE_NOT_FOUND.value() && is_lost(error)
}

/// Whether an agent that was to take a session up says that there is no such session, or that it
/// cannot do that at all. Everything else may pass. It may say it in its message or anywhere in
/// what it adds: the protocol's library puts the words of an error that it did not foresee into
/// `data.details`.
///
/// The protocol's code comes first: Claude's adapter answers a session that is not there with
/// `-32002` and `data.sessionId`. The same code stands for any resource, so one that names
/// another (`data.uri`) is not a lost session.
pub(super) fn is_lost(error: &AgentError) -> bool {
    let mut said = vec![error.message.as_str()];
    if let Some(data) = &error.data {
        texts(data, &mut said);
    }
    let data = error.data.as_ref();
    let is_of_another =
        data.is_some_and(|data| data.get("uri").is_some() && data.get("sessionId").is_none());
    let code = error.code;
    code == ErrorCode::METHOD_NOT_FOUND.value()
        || (code == ErrorCode::RESOURCE_NOT_FOUND.value() && !is_of_another)
        // Of an agent that has no code for it.
        || said.into_iter().any(says_lost)
}

/// An error an agent answered with.
pub(super) fn answered(profile: &Profile, error: &AgentError) -> Failure {
    let kind = (profile.failure)(error).unwrap_or_else(|| sort(error));
    let mut failure = of(profile, kind);
    if error.code == OVERLOADED {
        failure.message = format!("{} is busy. Try again in a moment.", profile.name);
    }
    if let Some(sentence) = (profile.sentence)(kind, Some(error)) {
        failure.message = sentence.to_owned();
    }
    if kind == FailureKind::UsageLimit {
        failure.retry_at_unix_ms = error
            .data
            .as_ref()
            .and_then(|data| data["resetsAt"].as_str()?.parse::<Timestamp>().ok())
            .map(Timestamp::as_millisecond);
    }
    failure
}

/// A failure of this kind, with what the rider reads.
pub(super) fn of(profile: &Profile, kind: FailureKind) -> Failure {
    if let Some(sentence) = (profile.sentence)(kind, None) {
        return Failure::new(kind, sentence);
    }
    let name = &profile.name;
    let message = match kind {
        FailureKind::NotInstalled => format!("{name} is not on this computer."),
        FailureKind::Outdated => format!("Update {name}, then try again."),
        FailureKind::NotLoggedIn => format!("{name} is not signed in."),
        FailureKind::NoPlan => format!("Your {name} account does not allow this. Check its plan."),
        FailureKind::NoModel => {
            "The coach's model is not available with your account. Choose another in the \
             settings."
                .to_owned()
        }
        FailureKind::UsageLimit => {
            format!("You have reached the limit of your {name} account for now. Try again later.")
        }
        FailureKind::Stalled => "The coach did not finish in time. Try again.".to_owned(),
        FailureKind::NoTools => format!("{name} cannot use the app's tools."),
        FailureKind::TooMuch => {
            "The coach stopped: this took too many steps. Ask for less at once.".to_owned()
        }
        FailureKind::Stopped => format!("{name} stopped without an answer. Try again."),
        _ => "Cannot reach the coach. Check your connection.".to_owned(),
    };
    Failure::new(kind, message)
}

/// Its program does not start.
pub(super) fn cannot_start(profile: &Profile, error: &io::Error) -> Failure {
    let name = &profile.name;
    match error.kind() {
        io::ErrorKind::NotFound => of(profile, FailureKind::NotInstalled),
        io::ErrorKind::PermissionDenied => Failure::new(
            FailureKind::Stopped,
            format!("{name} cannot be started: it may not be run."),
        ),
        _ => Failure::new(
            FailureKind::Stopped,
            format!("{name} cannot be started. Install it again."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn error(code: i32, message: &str) -> AgentError {
        AgentError {
            code,
            message: message.to_owned(),
            data: None,
        }
    }

    #[test]
    fn errors_are_told_apart() {
        let profile = Profile::new("Agent", &[]);
        for (code, message, kind) in [
            (-32000, "Authentication required", FailureKind::NotLoggedIn),
            (-32003, "Quota exceeded", FailureKind::UsageLimit),
            (-32004, "Overloaded", FailureKind::Service),
            (-32603, "Not logged in", FailureKind::NotLoggedIn),
            (-32603, "You've hit your limit", FailureKind::UsageLimit),
            (
                -32603,
                "Your credit balance is too low",
                FailureKind::NoPlan,
            ),
            (-32603, "The model x was not found", FailureKind::NoModel),
            (-32603, "Internal error", FailureKind::Service),
        ] {
            let failure = answered(&profile, &error(code, message));
            assert_eq!(failure.kind, kind, "{message}");
            assert!(!failure.message.contains(message), "{}", failure.message);
        }
    }

    #[test]
    fn a_session_is_lost_only_if_it_is_not_there() {
        for (code, message) in [
            (-32002, "Resource not found"),
            (-32601, "Method not found"),
            (-32603, "No conversation found with session ID: x"),
            (-32603, "Session x does not exist"),
        ] {
            assert!(is_lost(&error(code, message)), "{message}");
        }
        for (code, message) in [
            (-32000, "Authentication required"),
            (-32003, "Your session limit is reached"),
            (-32004, "Overloaded"),
            (-32603, "Internal error"),
            (-32603, "The model was not found"),
            (-32800, "Request cancelled"),
        ] {
            assert!(!is_lost(&error(code, message)), "{message}");
        }
    }

    #[test]
    fn a_lost_session_is_known_wherever_it_is_said() {
        let mut gone = error(-32603, "Internal error");
        for data in [
            json!({"details": "No conversation found with session ID: x"}),
            json!("Session x does not exist"),
            json!({"errors": [{"text": "thread not found"}]}),
        ] {
            gone.data = Some(data);
            assert!(is_lost(&gone), "{gone:?}");
        }
        for data in [
            json!({"details": "The model was not found"}),
            // Each text for itself, and no field's name.
            json!({"session": "x", "details": "not found"}),
            json!({"no conversation found": true}),
        ] {
            gone.data = Some(data);
            assert!(!is_lost(&gone), "{gone:?}");
        }
    }

    #[test]
    fn another_resource_that_is_not_there_is_no_lost_session() {
        let mut gone = error(-32002, "Resource not found");
        gone.data = Some(json!({"sessionId": "x"}));
        assert!(is_lost(&gone));
        gone.data = Some(json!({"uri": "file:///x"}));
        assert!(!is_lost(&gone));
    }

    #[test]
    fn a_limit_says_when_it_starts_afresh() {
        let mut limit = error(QUOTA_EXCEEDED, "Quota exceeded");
        limit.data = Some(json!({"resetsAt": "2027-01-15T08:00:00Z"}));
        let profile = Profile::new("Agent", &[]);
        let failure = answered(&profile, &limit);
        assert_eq!(failure.retry_at_unix_ms, Some(1_800_000_000_000));
        for data in [json!({"resetsAt": "soon"}), json!("text"), json!(null)] {
            limit.data = Some(data);
            assert_eq!(answered(&profile, &limit).retry_at_unix_ms, None);
        }
    }

    #[test]
    fn an_agent_s_own_way_of_saying_it_goes_first() {
        let mut profile = Profile::new("Agent", &[]);
        profile.failure = |error| {
            let kind = error.data.as_ref()?["kind"].as_str()?;
            (kind == "no_plan").then_some(FailureKind::NoPlan)
        };
        let mut own = error(-32603, "rate limit");
        assert_eq!(answered(&profile, &own).kind, FailureKind::UsageLimit);
        own.data = Some(json!({"kind": "no_plan"}));
        assert_eq!(answered(&profile, &own).kind, FailureKind::NoPlan);
    }
}
