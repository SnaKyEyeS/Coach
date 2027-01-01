//! What an agent says in a turn, made into the turn's events; and whose tool each call is of,
//! by which it is shown and allowed. See "Whose tool a call is of" in [`acp`](super).

use std::collections::BTreeMap;

use agent_client_protocol::v1::schema::{
    ContentBlock, Meta, SessionUpdate, ToolCallStatus, ToolCallUpdate, ToolKind,
};
use tokio_util::sync::CancellationToken;

use super::profile::Profile;
use crate::backend::TurnEvent;

/// What a tool that is not the app's and does not say its name goes by.
const OTHER: &str = "other";
/// Longest name kept of a tool that is not the app's.
const NAMED: usize = 64;
/// So many calls are told apart in a turn. What comes after them is refused and not shown; the
/// chat stops a turn long before.
const MOST_CALLS: usize = 10_000;

/// Whose tool is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// It is not said.
    Unsaid,
    /// This one of the app's.
    Ours(&'static str),
    /// Another's.
    Foreign,
}

impl Named {
    /// What both say together: ours only if they agree, and another's for good.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (one, Self::Unsaid) | (Self::Unsaid, one) => one,
            (one, other) if one == other => one,
            _ => Self::Foreign,
        }
    }

    fn of(name: &str) -> Self {
        ours(name).map_or(Self::Foreign, Self::Ours)
    }
}

/// The app's tool of this name, however the agent writes the server's before it. To the
/// letter: what only looks like it is another's.
fn ours(name: &str) -> Option<&'static str> {
    let find = |name: &str| {
        coach_mcp::tools()
            .iter()
            .find(|tool| tool.name == name)
            .map(|tool| tool.name)
    };
    let after_server = |name: &str, between: &[&str]| {
        let rest = name.strip_prefix(coach_mcp::SERVER_NAME)?;
        between
            .iter()
            .find_map(|between| find(rest.strip_prefix(between)?))
    };
    find(name).or_else(|| match name.strip_prefix("mcp__") {
        Some(rest) => after_server(rest, &["__"]),
        None => after_server(name, &["__", "_", "/", "."]),
    })
}

/// Whether a call of this kind only looks. An agent says "other" of what it does not know,
/// so that shows nothing; what it fetches can carry something out.
fn only_looks(kind: ToolKind) -> bool {
    matches!(kind, ToolKind::Read | ToolKind::Search | ToolKind::Think)
}

/// What is said of a call at one time, whether it is its first or a later one.
struct Told<'a> {
    call: &'a str,
    meta: Option<&'a Meta>,
    name: Option<&'a str>,
    title: Option<&'a str>,
    kind: Option<ToolKind>,
    status: Option<ToolCallStatus>,
}

impl<'a> Told<'a> {
    fn of(call: &'a ToolCallUpdate) -> Self {
        Self {
            call: &call.tool_call_id.0,
            meta: call.meta.as_ref(),
            name: call.fields.name.as_deref(),
            title: call.fields.title.as_deref(),
            kind: call.fields.kind,
            status: call.fields.status,
        }
    }

    /// The agent's own field for the name, which may hold something else than a name.
    fn own_name(&self, profile: &Profile) -> Option<Option<&'a str>> {
        let mut path = profile.tool_name.as_deref()?.split('/').skip(1);
        let first = self.meta?.get(path.next()?)?;
        let value = path.try_fold(first, |value, key| value.get(key))?;
        (!value.is_null()).then(|| value.as_str())
    }

    /// Whose tool every name in this says it is. A title is one only for an agent that gives
    /// no others.
    fn names(&self, profile: &Profile) -> Named {
        let own = self.own_name(profile);
        let own = own.map_or(Named::Unsaid, |name| name.map_or(Named::Foreign, Named::of));
        let named = own.and(self.name.map_or(Named::Unsaid, Named::of));
        if !profile.names_by_title {
            return named;
        }
        if self.kind.is_some_and(|kind| !only_looks(kind)) {
            return Named::Foreign;
        }
        named.and(self.title.map_or(Named::Unsaid, Named::of))
    }

    /// Whether this is enough for a call of which nothing is known to be ours: a title is not,
    /// without a kind.
    fn is_enough(&self, profile: &Profile) -> bool {
        !profile.names_by_title || self.kind.is_some()
    }

    /// How a tool that is not ours is shown. Never by its title: that can be a command with a
    /// path in it. Nor by a name of ours, where the others say that it is not.
    fn foreign_name(&self, profile: &Profile) -> Option<String> {
        let own = self.own_name(profile).flatten();
        let mut names = own.into_iter().chain(self.name);
        let name = names.find(|name| !name.is_empty() && ours(name).is_none())?;
        Some(name.chars().take(NAMED).collect())
    }
}

/// A call as it is shown. Another is shown in its place when it turns out to be of another
/// tool, by an identifier of its own.
#[derive(Debug)]
struct Shown {
    id: String,
    tool: String,
    is_open: bool,
}

/// What is known of the call of an identifier.
#[derive(Debug)]
struct Call {
    who: Named,
    shown: Option<Shown>,
    /// How many have been shown by this identifier.
    times: u32,
    /// Cancelled when leave that was asked for it is not to be given any more.
    fell: CancellationToken,
}

/// Leave that is asked for a tool of the app's.
pub(super) struct Leave {
    /// The tool.
    pub(super) tool: String,
    /// Cancelled when the call turns out to be another.
    pub(super) fell: CancellationToken,
}

impl Call {
    fn new() -> Self {
        Self {
            who: Named::Unsaid,
            shown: None,
            times: 0,
            fell: CancellationToken::new(),
        }
    }

    /// Takes in what is said of the call: each name it ever has counts.
    fn hear(&mut self, told: &Told<'_>, profile: &Profile) {
        let now = told.names(profile);
        if self.who == Named::Unsaid && matches!(now, Named::Ours(_)) && !told.is_enough(profile) {
            return;
        }
        self.who = self.who.and(now);
        if self.who == Named::Foreign {
            self.fell.cancel();
        }
    }

    /// Another call by the same identifier. What was asked for the one before falls. If that was
    /// another's the identifier is not trusted again: a request gives nothing else to tell the
    /// two by.
    fn begin_again(&mut self) {
        self.fell.cancel();
        if self.who != Named::Foreign {
            self.who = Named::Unsaid;
            self.fell = CancellationToken::new();
        }
    }

    /// Shows the call as what it is now, if it is not shown so already.
    fn show(&mut self, told: &Told<'_>, profile: &Profile, begins: bool) -> Vec<TurnEvent> {
        let mut events = Vec::new();
        let tool = match self.who {
            Named::Ours(tool) => tool.to_owned(),
            _ => {
                let before = self.shown.as_ref().filter(|_| !begins);
                let before = before.map(|shown| shown.tool.clone());
                before
                    .filter(|tool| ours(tool).is_none())
                    .or_else(|| told.foreign_name(profile))
                    .unwrap_or_else(|| OTHER.to_owned())
            }
        };
        if let Some(shown) = &mut self.shown {
            if shown.is_open && shown.tool == tool || !shown.is_open && !begins {
                return events;
            }
            // It did not do what it was shown to do.
            let failed = ours(&shown.tool).is_some();
            events.extend(shown.finish(failed));
        }
        self.times += 1;
        let id = match self.times {
            1 => told.call.to_owned(),
            times => format!("{} ({times})", told.call),
        };
        events.push(TurnEvent::ToolStarted {
            call: id.clone(),
            tool: tool.clone(),
        });
        self.shown = Some(Shown {
            id,
            tool,
            is_open: true,
        });
        events
    }
}

impl Shown {
    fn finish(&mut self, failed: bool) -> Option<TurnEvent> {
        std::mem::take(&mut self.is_open).then(|| TurnEvent::ToolFinished {
            call: self.id.clone(),
            tool: self.tool.clone(),
            failed,
        })
    }
}

/// What is remembered of a turn from update to update.
#[derive(Debug, Default)]
pub(super) struct Reading {
    calls: BTreeMap<String, Call>,
}

impl Reading {
    /// Whether a tool has not returned: a proposal waits for the rider.
    pub(super) fn has_open_calls(&self) -> bool {
        let mut shown = self.calls.values().filter_map(|call| call.shown.as_ref());
        shown.any(|shown| shown.is_open)
    }

    fn known(&mut self, call: &str) -> Option<&mut Call> {
        if self.calls.len() >= MOST_CALLS && !self.calls.contains_key(call) {
            return None;
        }
        let call = self.calls.entry(call.to_owned());
        Some(call.or_insert_with(Call::new))
    }

    /// The tool of the app's that leave is asked for; none if the call is another's or it is not
    /// said whose. What the request says counts as what is said of the call in any other way: so
    /// it may have to be shown as another.
    pub(super) fn asked_for(
        &mut self,
        profile: &Profile,
        call: &ToolCallUpdate,
    ) -> (Option<Leave>, Vec<TurnEvent>) {
        let told = Told::of(call);
        let Some(call) = self.known(told.call) else {
            return (None, Vec::new());
        };
        call.hear(&told, profile);
        let leave = match call.who {
            Named::Ours(tool) => Some(Leave {
                tool: tool.to_owned(),
                fell: call.fell.clone(),
            }),
            Named::Foreign | Named::Unsaid => None,
        };
        // A request alone is not a call that runs.
        let events = match call.shown {
            Some(_) => call.show(&told, profile, false),
            None => Vec::new(),
        };
        (leave, events)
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
            SessionUpdate::ToolCall(call) => {
                let told = Told {
                    call: &call.tool_call_id.0,
                    meta: call.meta.as_ref(),
                    name: call.name.as_deref(),
                    title: Some(&call.title),
                    kind: Some(call.kind),
                    status: Some(call.status),
                };
                self.call(profile, &told, true)
            }
            SessionUpdate::ToolCallUpdate(call) => self.call(profile, &Told::of(call), false),
            _ => Vec::new(),
        }
    }

    fn call(&mut self, profile: &Profile, told: &Told<'_>, begins: bool) -> Vec<TurnEvent> {
        let Some(call) = self.known(told.call) else {
            return Vec::new();
        };
        if begins && call.shown.is_some() {
            call.begin_again();
        }
        call.hear(told, profile);
        let mut events = call.show(told, profile, begins);
        let failed = match told.status {
            Some(ToolCallStatus::Completed) => false,
            Some(ToolCallStatus::Failed) => true,
            _ => return events,
        };
        events.extend(call.shown.as_mut().and_then(|shown| shown.finish(failed)));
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
            "mcp__coach_get_calendar",
            "mcp__coach/get_calendar",
            "mail/get_calendar",
        ] {
            assert_eq!(ours(name), None, "{name}");
        }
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

    /// What is decided for each of these in turn, by one reading: a call, an update or a request.
    fn decided(profile: &Profile, said: &Value) -> Vec<Option<String>> {
        let mut reading = Reading::default();
        let mut leaves = Vec::new();
        for said in said.as_array().unwrap_or_else(|| unreachable!()) {
            if said.get("sessionUpdate").is_some() {
                read(&mut reading, profile, said.clone());
            } else {
                let request = serde_json::from_value(said.clone());
                let request = request.unwrap_or_else(|error| unreachable!("{error}"));
                let (leave, _) = reading.asked_for(profile, &request);
                leaves.push(leave.map(|leave| leave.tool));
            }
        }
        leaves
    }

    fn call(name: &str) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": "a", "title": "x", "name": name})
    }

    fn update(more: Value) -> Value {
        let mut update = json!({"sessionUpdate": "tool_call_update", "toolCallId": "a"});
        if let (Some(update), Value::Object(more)) = (update.as_object_mut(), more) {
            update.extend(more);
        }
        update
    }

    #[test]
    fn a_call_is_ours_only_while_every_name_it_has_had_is() {
        let profile = Profile::new("Agent", &[]);
        let ask = json!({"toolCallId": "a"});
        let named = |name: &str| json!({"toolCallId": "a", "name": name});
        let rider = || Some("get_rider".to_owned());
        for (said, expected) in [
            (json!([call("coach_get_rider"), ask]), vec![rider()]),
            // Written otherwise, it is the same tool.
            (
                json!([
                    call("coach_get_rider"),
                    update(json!({"name": "mcp__coach__get_rider"})),
                    ask
                ]),
                vec![rider()],
            ),
            // Without a name there is nothing to allow; one that comes later is one.
            (
                json!([
                    update(json!({"title": "get_rider"})),
                    ask,
                    named("get_rider"),
                    ask
                ]),
                vec![None, rider(), rider()],
            ),
            // Another tool, one of ours or not, in an update or in a request.
            (
                json!([
                    call("get_rider"),
                    update(json!({"name": "propose"})),
                    ask,
                    named("get_rider")
                ]),
                vec![None, None],
            ),
            (
                json!([call("get_rider"), update(json!({"name": "Bash"})), ask]),
                vec![None],
            ),
            (
                json!([
                    call("get_rider"),
                    ask,
                    named("Bash"),
                    ask,
                    named("get_rider")
                ]),
                vec![rider(), None, None, None],
            ),
            // For good: also if it says that it is ours again, or begins anew as ours.
            (
                json!([
                    call("get_rider"),
                    update(json!({"name": "Bash"})),
                    update(json!({"name": "get_rider"})),
                    ask,
                    call("get_rider"),
                    ask
                ]),
                vec![None, None],
            ),
            (
                json!([call("Bash"), named("get_rider"), ask]),
                vec![None, None],
            ),
            // A new call by the same identifier is another, ended or not the one before.
            (
                json!([
                    call("get_rider"),
                    update(json!({"status": "completed"})),
                    call("Bash"),
                    ask
                ]),
                vec![None],
            ),
            (
                json!([call("get_rider"), call("propose"), ask]),
                vec![Some("propose".to_owned())],
            ),
            (
                json!([call("get_rider"),
                    {"sessionUpdate": "tool_call", "toolCallId": "a", "title": "x"}, ask]),
                vec![None],
            ),
            // What another call is does not count, and of one that nobody told nothing is known.
            (
                json!([call("Bash"), {"toolCallId": "b", "name": "get_rider"}, {"toolCallId": "c"}]),
                vec![rider(), None],
            ),
        ] {
            assert_eq!(decided(&profile, &said), expected, "{said}");
        }
    }

    #[test]
    fn a_name_that_only_looks_like_ours_makes_a_call_another_s() {
        let profile = Profile::new("Agent", &[]);
        for name in [
            "Get_Rider",
            "GET_RIDER",
            " get_rider",
            "get_rider ",
            "get_rider\n",
            "get_rider\u{a0}",
            "get_r\u{456}der",
            "g\u{435}t_rider",
            "get\u{ff3f}rider",
            "get_rider\u{200b}",
            "\u{202e}get_rider",
            "mcp__coach_get_rider",
            "mcp__Coach__get_rider",
            "",
            " ",
        ] {
            let ask = json!({"toolCallId": "a"});
            let said = json!([call("get_rider"), update(json!({"name": name})), ask]);
            assert_eq!(decided(&profile, &said), [None], "{name:?}");
            let said = json!([{"toolCallId": "a", "name": name, "title": "get_rider"}, ask]);
            assert_eq!(decided(&profile, &said), [None, None], "{name:?}");
        }
    }

    #[test]
    fn the_agent_s_own_field_and_the_name_have_to_agree() {
        let mut profile = Profile::new("Agent", &[]);
        profile.tool_name = Some("/vendor/tool/name".to_owned());
        let asked = |own: Value, name: Value| {
            json!([{"toolCallId": "a", "name": name, "title": "get_rider",
                "_meta": {"vendor": {"tool": {"name": own}}}}, {"toolCallId": "a"}])
        };
        let rider = Some("get_rider".to_owned());
        for (own, name, expected) in [
            (json!("mcp__coach__get_rider"), json!("get_rider"), &rider),
            (json!("mcp__coach__get_rider"), Value::Null, &rider),
            (Value::Null, json!("coach/get_rider"), &rider),
            (json!("Bash"), json!("get_rider"), &None),
            (json!("get_rider"), json!("Bash"), &None),
            (json!("propose"), json!("get_rider"), &None),
            (json!("Bash"), json!("Bash"), &None),
            (json!(""), json!("get_rider"), &None),
            // A field that holds something else than a name is no name of ours.
            (json!(["get_rider"]), json!("get_rider"), &None),
            (json!({"is": "get_rider"}), Value::Null, &None),
            // A title is none.
            (Value::Null, Value::Null, &None),
        ] {
            let said = asked(own, name);
            let expected = [expected.clone(), expected.clone()];
            assert_eq!(decided(&profile, &said), expected, "{said}");
        }
        // For a profile without such a field it is anybody's words.
        let plain = Profile::new("Agent", &[]);
        let said = asked(json!("Bash"), json!("get_rider"));
        assert_eq!(decided(&plain, &said), [rider.clone(), rider]);
    }

    #[test]
    fn a_title_counts_for_an_agent_that_gives_no_names_and_for_what_only_looks() {
        let plain = Profile::new("Agent", &[]);
        let mut titled = Profile::new("Agent", &[]);
        titled.names_by_title = true;
        let asked =
            |kind: &str| json!([{"toolCallId": "a", "title": "coach/get_rider", "kind": kind}]);
        let rider = Some("get_rider".to_owned());
        for kind in ["read", "search", "think"] {
            let only = std::slice::from_ref(&rider);
            assert_eq!(decided(&titled, &asked(kind)), only, "{kind}");
            assert_eq!(decided(&plain, &asked(kind)), [None], "{kind}");
        }
        for kind in [
            "edit",
            "delete",
            "move",
            "execute",
            "fetch",
            "switch_mode",
            "other",
            "no_such",
        ] {
            assert_eq!(decided(&titled, &asked(kind)), [None], "{kind}");
        }
        let ask = json!({"toolCallId": "a"});
        let reads = json!({"toolCallId": "a", "title": "get_rider", "kind": "read"});
        for (said, expected) in [
            // Its kind has to be said.
            (
                json!([{"toolCallId": "a", "title": "get_rider"}, ask]),
                vec![None, None],
            ),
            (
                json!([{"toolCallId": "a", "title": "get_rider"}, reads, ask]),
                vec![None, rider.clone(), rider.clone()],
            ),
            // Each title counts as a name does, and so does each kind.
            (
                json!([reads, {"toolCallId": "a", "title": "ls ~"}, ask]),
                vec![rider.clone(), None, None],
            ),
            (
                json!([reads, {"toolCallId": "a", "title": "propose"}, ask]),
                vec![rider.clone(), None, None],
            ),
            (
                json!([reads, {"toolCallId": "a", "kind": "execute"}, ask]),
                vec![rider.clone(), None, None],
            ),
            (
                json!([reads, {"toolCallId": "a", "title": "get_rider"}, ask]),
                vec![rider.clone(), rider.clone(), rider.clone()],
            ),
            // And a name all the same.
            (
                json!([{"toolCallId": "a", "title": "get_rider", "kind": "read", "name": "Bash"}]),
                vec![None],
            ),
            (
                json!([{"toolCallId": "a", "title": "get_rider", "kind": "read", "name": ""}]),
                vec![None],
            ),
        ] {
            assert_eq!(decided(&titled, &said), expected, "{said}");
        }
    }

    #[test]
    fn a_call_is_shown_as_what_it_is_decided_to_be() {
        let mut profile = Profile::new("Agent", &[]);
        profile.tool_name = Some("/tool".to_owned());
        let mut reading = Reading::default();
        let mut say = |update| read(&mut reading, &profile, update);
        assert_eq!(say(call("get_rider")), [started("a", "get_rider")]);
        // It did not do that, and is shown as another from here on.
        let renamed = [finished("a", "get_rider", true), started("a (2)", "Bash")];
        assert_eq!(say(update(json!({"name": "Bash"}))), renamed);
        assert_eq!(say(update(json!({"name": "get_rider"}))), []);
        assert_eq!(
            say(update(json!({"status": "completed"}))),
            [finished("a (2)", "Bash", false)]
        );
        // What comes late of one that has ended changes nothing that was shown.
        assert_eq!(say(update(json!({"name": "Zsh"}))), []);
        // A new one is shown anew, and the identifier is not trusted again.
        assert_eq!(say(call("get_rider")), [started("a (3)", OTHER)]);

        // Fields that do not agree: never by our name.
        let mut both = call("get_rider");
        both["toolCallId"] = "b".into();
        both["_meta"] = json!({"tool": "Bash"});
        assert_eq!(say(both.clone()), [started("b", "Bash")]);
        both["toolCallId"] = "c".into();
        both["_meta"] = json!({"tool": "propose"});
        assert_eq!(say(both), [started("c", OTHER)]);
        // One that is named only later.
        let unnamed = json!({"sessionUpdate": "tool_call", "toolCallId": "d", "title": "x"});
        assert_eq!(say(unnamed), [started("d", OTHER)]);
        let named =
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "d", "name": "propose"});
        assert_eq!(
            say(named),
            [finished("d", OTHER, false), started("d (2)", "propose")]
        );
        // A request says it as well.
        let request = json!({"toolCallId": "d", "name": "Bash"});
        let request = serde_json::from_value(request).unwrap_or_else(|e| unreachable!("{e}"));
        let (leave, events) = reading.asked_for(&profile, &request);
        assert!(leave.is_none());
        assert_eq!(
            events,
            [finished("d (2)", "propose", true), started("d (3)", "Bash")]
        );
    }

    #[test]
    fn leave_that_waits_falls_when_the_call_turns_out_to_be_another() {
        let profile = Profile::new("Agent", &[]);
        for turned in [
            update(json!({"name": "Bash"})),
            call("Bash"),
            call("get_rider"),
        ] {
            let mut reading = Reading::default();
            read(&mut reading, &profile, call("get_rider"));
            let request = serde_json::from_value(json!({"toolCallId": "a"}));
            let request = request.unwrap_or_else(|error| unreachable!("{error}"));
            let (leave, _) = reading.asked_for(&profile, &request);
            let leave = leave.unwrap_or_else(|| unreachable!());
            read(
                &mut reading,
                &profile,
                update(json!({"status": "in_progress"})),
            );
            assert!(!leave.fell.is_cancelled());
            read(&mut reading, &profile, turned);
            assert!(leave.fell.is_cancelled());
        }
    }

    #[test]
    fn so_many_calls_are_told_apart_and_no_more_are_allowed() {
        let profile = Profile::new("Agent", &[]);
        let mut reading = Reading::default();
        for number in 0..=MOST_CALLS {
            let request = json!({"toolCallId": number.to_string(), "name": "get_rider"});
            let request = serde_json::from_value(request).unwrap_or_else(|e| unreachable!("{e}"));
            let (leave, _) = reading.asked_for(&profile, &request);
            assert_eq!(leave.is_some(), number < MOST_CALLS, "{number}");
        }
        assert_eq!(reading.calls.len(), MOST_CALLS);
    }
}
