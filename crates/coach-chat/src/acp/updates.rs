//! What an agent says in a turn, made into the turn's events.

use std::collections::BTreeMap;

use agent_client_protocol::v1::schema::{
    ContentBlock, Meta, SessionUpdate, ToolCallStatus, ToolCallUpdate,
};

use super::profile::Profile;
use crate::backend::TurnEvent;

/// What a tool that is not the app's and does not say its name goes by.
const OTHER: &str = "other";
/// Longest name kept of a tool that is not the app's.
const NAMED: usize = 64;

/// Whose tool is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// This one of the app's.
    Ours(&'static str),
    /// Another's.
    Foreign,
    /// It is not said.
    Unknown,
}

/// The app's tool of this name, however the agent writes the server's before it.
fn ours(name: &str) -> Option<&'static str> {
    let find = |name: &str| {
        coach_mcp::tools()
            .iter()
            .find(|tool| tool.name == name)
            .map(|tool| tool.name)
    };
    find(name).or_else(|| {
        let rest = name.strip_prefix("mcp__").unwrap_or(name);
        let rest = rest.strip_prefix(coach_mcp::SERVER_NAME)?;
        ["__", "_", "/", "."]
            .iter()
            .find_map(|between| find(rest.strip_prefix(between)?))
    })
}

/// Whose tool a call is of. A name decides it, the agent's own field before the protocol's.
/// The title is for people to read: it can only show that a call is of the app's.
fn named(profile: &Profile, meta: Option<&Meta>, name: Option<&str>, title: Option<&str>) -> Named {
    let own = profile.tool_name.as_deref().and_then(|pointer| {
        let mut path = pointer.split('/').skip(1);
        let first = meta?.get(path.next()?)?;
        path.try_fold(first, |value, key| value.get(key))?.as_str()
    });
    match own.or(name) {
        Some(name) => ours(name).map_or(Named::Foreign, Named::Ours),
        None => title.and_then(ours).map_or(Named::Unknown, Named::Ours),
    }
}

#[derive(Debug)]
struct Call {
    tool: String,
    is_open: bool,
}

/// What is remembered of a turn from update to update.
#[derive(Debug, Default)]
pub(super) struct Reading {
    calls: BTreeMap<String, Call>,
}

/// What an update says of a call, whether it is its first or a later one.
struct Told<'a> {
    call: &'a str,
    meta: Option<&'a Meta>,
    name: Option<&'a str>,
    title: Option<&'a str>,
    status: Option<ToolCallStatus>,
}

impl Reading {
    /// Whether a tool has not returned: a proposal waits for the rider.
    pub(super) fn has_open_calls(&self) -> bool {
        self.calls.values().any(|call| call.is_open)
    }

    /// The tool of the app's that leave is asked for; none if it is another's or is not to be
    /// told.
    pub(super) fn asked_for(&self, profile: &Profile, call: &ToolCallUpdate) -> Option<String> {
        let fields = &call.fields;
        let (name, title) = (fields.name.as_deref(), fields.title.as_deref());
        match named(profile, call.meta.as_ref(), name, title) {
            Named::Ours(tool) => Some(tool.to_owned()),
            Named::Foreign => None,
            // What was said when the call began holds.
            Named::Unknown => {
                let known = self.calls.get(&*call.tool_call_id.0)?;
                ours(&known.tool).map(str::to_owned)
            }
        }
    }

    /// The events that an update stands for. One that is not known here is none.
    pub(super) fn update(&mut self, profile: &Profile, update: &SessionUpdate) -> Vec<TurnEvent> {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => match &chunk.content {
                ContentBlock::Text(text) if !text.text.is_empty() => {
                    vec![TurnEvent::Text(text.text.clone())]
                }
                _ => Vec::new(),
            },
            SessionUpdate::ToolCall(call) => self.call(
                profile,
                &Told {
                    call: &call.tool_call_id.0,
                    meta: call.meta.as_ref(),
                    name: call.name.as_deref(),
                    title: Some(&call.title),
                    status: Some(call.status),
                },
            ),
            SessionUpdate::ToolCallUpdate(call) => self.call(
                profile,
                &Told {
                    call: &call.tool_call_id.0,
                    meta: call.meta.as_ref(),
                    name: call.fields.name.as_deref(),
                    title: call.fields.title.as_deref(),
                    status: call.fields.status,
                },
            ),
            _ => Vec::new(),
        }
    }

    fn call(&mut self, profile: &Profile, told: &Told<'_>) -> Vec<TurnEvent> {
        let mut events = Vec::new();
        let call = self.calls.entry(told.call.to_owned()).or_insert_with(|| {
            let tool = match named(profile, told.meta, told.name, told.title) {
                Named::Ours(tool) => tool.to_owned(),
                // Never its title: that can be a command with a path in it.
                _ => told.name.map_or_else(
                    || OTHER.to_owned(),
                    |name| name.chars().take(NAMED).collect(),
                ),
            };
            events.push(TurnEvent::ToolStarted {
                call: told.call.to_owned(),
                tool: tool.clone(),
            });
            Call {
                tool,
                is_open: true,
            }
        });
        let failed = match told.status {
            Some(ToolCallStatus::Completed) => false,
            Some(ToolCallStatus::Failed) => true,
            _ => return events,
        };
        if std::mem::take(&mut call.is_open) {
            events.push(TurnEvent::ToolFinished {
                call: told.call.to_owned(),
                tool: call.tool.clone(),
                failed,
            });
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(reading: &mut Reading, profile: &Profile, update: Value) -> Vec<TurnEvent> {
        reading.update(
            profile,
            &serde_json::from_value(update).unwrap_or_else(|error| unreachable!("{error}")),
        )
    }

    fn started(call: &str, tool: &str) -> TurnEvent {
        TurnEvent::ToolStarted {
            call: call.to_owned(),
            tool: tool.to_owned(),
        }
    }

    fn finished(call: &str, tool: &str, failed: bool) -> TurnEvent {
        TurnEvent::ToolFinished {
            call: call.to_owned(),
            tool: tool.to_owned(),
            failed,
        }
    }

    #[test]
    fn a_tool_of_the_app_is_known_however_it_is_written() {
        for name in [
            "get_calendar",
            "mcp__coach__get_calendar",
            "coach__get_calendar",
            "coach_get_calendar",
            "coach/get_calendar",
            "coach.get_calendar",
        ] {
            assert_eq!(ours(name), Some("get_calendar"), "{name}");
        }
        for name in [
            "",
            "coach",
            "Bash",
            "get_calendar_too",
            "mcp__mail__get_calendar",
            "coachget_calendar",
            "mail/get_calendar",
        ] {
            assert_eq!(ours(name), None, "{name}");
        }
    }

    #[test]
    fn a_name_decides_before_a_title() {
        let mut profile = Profile::new("Agent", &[]);
        let meta = json!({"vendor": {"tool": {"name": "mcp__coach__propose"}}});
        let meta = meta.as_object();
        let (ours, other) = (Some("coach_get_rider"), Some("Bash"));
        assert_eq!(named(&profile, meta, ours, other), Named::Ours("get_rider"));
        // A title is anybody's words.
        assert_eq!(named(&profile, meta, other, ours), Named::Foreign);
        assert_eq!(named(&profile, meta, None, ours), Named::Ours("get_rider"));
        assert_eq!(named(&profile, meta, None, other), Named::Unknown);
        profile.tool_name = Some("/vendor/tool/name".to_owned());
        assert_eq!(named(&profile, meta, other, None), Named::Ours("propose"));
        assert_eq!(named(&profile, None, other, None), Named::Foreign);
    }

    #[test]
    fn a_call_begins_once_and_ends_once() {
        let profile = Profile::new("Agent", &[]);
        let mut reading = Reading::default();
        let mut say = |update| read(&mut reading, &profile, update);
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": "t",
            "title": "Calendar", "name": "coach_get_calendar", "status": "pending"});
        assert_eq!(say(call.clone()), [started("t", "get_calendar")]);
        assert_eq!(say(call), []);
        let update = |status: &str| json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": status});
        assert_eq!(say(update("in_progress")), []);
        assert_eq!(
            say(update("completed")),
            [finished("t", "get_calendar", false)]
        );
        // Said again, or late.
        assert_eq!(say(update("failed")), []);
        assert_eq!(say(update("in_progress")), []);
        // One whose beginning was not told.
        let whole = json!({"sessionUpdate": "tool_call_update", "toolCallId": "u",
            "title": "rm -r /home/somebody", "status": "failed"});
        assert_eq!(
            say(whole),
            [started("u", OTHER), finished("u", OTHER, true)]
        );
        assert!(!reading.has_open_calls());
    }

    #[test]
    fn leave_is_asked_for_a_tool_of_the_app_or_refused() {
        let profile = Profile::new("Agent", &[]);
        let mut reading = Reading::default();
        for (call, name) in [("ours", "coach_propose"), ("other", "Bash")] {
            read(
                &mut reading,
                &profile,
                json!({"sessionUpdate": "tool_call", "toolCallId": call, "title": "x", "name": name}),
            );
        }
        let asked = |request: Value| {
            let request = serde_json::from_value(request);
            reading.asked_for(&profile, &request.unwrap_or_else(|e| unreachable!("{e}")))
        };
        let propose = Some("propose".to_owned());
        assert_eq!(asked(json!({"toolCallId": "ours"})), propose);
        assert_eq!(
            asked(json!({"toolCallId": "ours", "title": "Change it"})),
            propose
        );
        assert_eq!(
            asked(json!({"toolCallId": "new", "name": "coach/propose"})),
            propose
        );
        assert_eq!(asked(json!({"toolCallId": "other"})), None);
        assert_eq!(asked(json!({"toolCallId": "new"})), None);
        // The id of a call of ours does not cover another tool.
        assert_eq!(asked(json!({"toolCallId": "ours", "name": "Bash"})), None);
    }
}
