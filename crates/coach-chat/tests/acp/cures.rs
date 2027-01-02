//! What the cures of an independent reader's findings have to hold beyond his own tests.

use super::*;

fn play(steps: &Value) -> Said {
    said(&format!("fake:play {steps}"))
}

/// Whether the agent is told who it is.
fn instructs(prompt: &str) -> bool {
    prompt.contains("You are the rider's cycling coach")
}

// ---- Whose tool a call is of ----

#[tokio::test]
async fn a_call_is_shown_and_allowed_as_what_it_turns_out_to_be() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let update = |more: Value| {
        let mut call = json!({"toolCallId": "a"});
        call.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!(["call", "tool_call_update", call])
    };
    let begin =
        json!(["call", "tool_call", {"toolCallId": "a", "title": "x", "name": "coach_get_rider"}]);
    let ask = json!(["ask", {"toolCallId": "a"}]);
    let events = finish(backend.send(play(&json!([
        begin,
        ask,
        update(json!({"name": "Coach_Get_Rider"})),
        ask,
        // It claims to be ours again, in every way there is.
        update(json!({"name": "coach_get_rider", "title": "coach_get_rider", "kind": "read"})),
        ["ask", {"toolCallId": "a", "name": "coach_get_rider"}],
        begin,
        ask,
        update(json!({"status": "completed"})),
        ["end"],
    ]))))
    .await;
    let said = |text: &str| TurnEvent::Text(format!("{text} "));
    let expected = [
        session("session-1"),
        started("a", "get_rider"),
        said("allow_once"),
        finished("a", "get_rider", true),
        started("a (2)", "Coach_Get_Rider"),
        said("reject_once"),
        said("reject_once"),
        finished("a (2)", "Coach_Get_Rider", false),
        started("a (3)", "other"),
        said("reject_once"),
        finished("a (3)", "other", false),
    ];
    assert_eq!(events[..events.len() - 1], expected);
}

#[tokio::test]
async fn leave_that_waits_is_refused_when_its_call_turns_out_to_be_another() {
    let mut bench = Bench::new(&[]);
    let (decide, asked) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let options = json!([{"optionId": "yes", "name": "Yes", "kind": "allow_once"},
        {"optionId": "no", "name": "No", "kind": "reject_once"}]);
    let request = json!({"jsonrpc": "2.0", "id": "x", "method": "session/request_permission",
        "params": {"sessionId": "$session", "options": options,
            "toolCall": {"toolCallId": "a", "name": "coach_get_rider"}}});
    let mut turn = backend.send(play(&json!([
        ["raw", request.to_string()],
        ["say", "Asked"],
        ["call", "tool_call_update", {"toolCallId": "a", "name": "Bash"}],
        ["wait"],
        ["end", "cancelled"],
    ])));
    until(&mut turn, is_text).await;
    assert_eq!(*asked.lock().unwrap(), ["get_rider"]);
    // Nobody has decided, and it is refused.
    let is_refused = |bench: &Bench| {
        let received = bench.notes("received.jsonl");
        received.contains(r#""optionId": "no""#)
    };
    bench.until("it is refused", is_refused).await;
    assert!(decide.send(Permission::Allow).is_err());
    turn.cancel.cancel();
    finish(turn).await;
    assert!(
        !bench
            .notes("received.jsonl")
            .contains(r#""optionId": "yes""#)
    );
}

#[tokio::test]
async fn a_title_is_a_name_only_where_the_profile_says_that_there_are_none() {
    for (by_title, kind, expected) in [
        (false, "read", "reject_once "),
        (true, "read", "allow_once "),
        (true, "execute", "reject_once "),
        (true, "other", "reject_once "),
    ] {
        let mut bench = Bench::new(&[]);
        bench.profile().names_by_title = by_title;
        let mut backend = bench.backend();
        let call = json!({"toolCallId": "a", "title": "coach/get_rider", "kind": kind});
        let events = finish(backend.send(play(&json!([["ask", call], ["end"]])))).await;
        assert_eq!(text(&events), expected, "{by_title} {kind}");
    }
}

/// Each field that decides, in each message that can carry it, holding something that is no text;
/// and each of these messages when it cannot be read as a whole.
#[tokio::test]
async fn what_is_there_and_cannot_be_read_makes_a_call_another_s() {
    let mut bench = Bench::new(&[]);
    bench.profile().tool_name = Some("/vendor/toolName".to_owned());
    let messages = ["tool_call", "tool_call_update", "ask"];
    let mut steps = Vec::new();
    let mut expected = Vec::new();
    let mut say = |said: Option<(&str, Value)>, leave: &str| {
        let id = format!("c{}", expected.len());
        let call = |more: &Value| {
            let mut call = json!({"toolCallId": id, "title": "x", "name": "coach_get_rider"});
            for (field, value) in more.as_object().unwrap() {
                call[field] = value.clone();
            }
            // What is not there, and not null.
            call.as_object_mut()
                .unwrap()
                .retain(|_, value| *value != "-");
            call
        };
        steps.push(json!(["call", "tool_call", call(&json!({}))]));
        match said {
            Some(("ask", more)) => {
                // Answered with a refusal or an error: neither is leave.
                let asked = json!({"sessionId": "$session", "toolCall": call(&more),
                    "options": [{"optionId": "WRONG", "name": "", "kind": "allow_once"}]});
                let line = json!({"jsonrpc": "2.0", "id": id, "method":
                    "session/request_permission", "params": asked});
                steps.push(json!(["raw", line.to_string()]));
            }
            Some((kind, more)) => steps.push(json!(["call", kind, call(&more)])),
            None => {}
        }
        steps.push(json!(["ask", {"toolCallId": id}]));
        expected.push(leave.to_owned());
    };
    for message in messages {
        for value in [
            json!(["Bash"]),
            json!({"is": "Bash"}),
            json!(5),
            json!(false),
        ] {
            for field in ["name", "title", "kind"] {
                say(Some((message, json!({field: value}))), "reject_once");
            }
            let own = json!({"_meta": {"vendor": {"toolName": value}}});
            say(Some((message, own)), "reject_once");
        }
        say(
            Some((message, json!({"_meta": {"vendor": "Bash"}}))),
            "reject_once",
        );
        say(Some((message, json!({"_meta": ["Bash"]}))), "reject_once");
        // Nothing said is nothing said.
        let nothing = json!({"_meta": {"vendor": {"toolName": null}}});
        say(Some((message, nothing)), "allow_once");
    }
    say(None, "allow_once");
    // As a whole: without what has to be there, or of a kind that nobody knows.
    say(
        Some(("tool_call", json!({"title": "-", "name": "Bash"}))),
        "reject_once",
    );
    say(Some(("tool_call", json!({"title": null}))), "reject_once");
    say(
        Some(("tool_call_v3", json!({"name": "Bash"}))),
        "reject_once",
    );
    // What has no identifier is of none of them.
    say(
        Some(("tool_call", json!({"toolCallId": 5, "name": "Bash"}))),
        "allow_once",
    );
    say(
        Some((
            "tool_call_update",
            json!({"toolCallId": "-", "name": "Bash"}),
        )),
        "allow_once",
    );
    say(
        Some(("ask", json!({"toolCallId": ["x"], "name": "Bash"}))),
        "allow_once",
    );

    steps.push(json!(["end"]));
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&Value::Array(steps.clone())))).await;
    let heard: Vec<String> = text(&events)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    assert_eq!(heard.len(), expected.len());
    for (at, (heard, expected)) in heard.iter().zip(&expected).enumerate() {
        let id = format!("\"c{at}\"");
        let of_it = steps
            .iter()
            .map(Value::to_string)
            .filter(|step| step.contains(&id));
        assert_eq!(heard, expected, "{:?}", of_it.collect::<Vec<_>>());
    }
    // Nor was any of the requests that could not be read allowed.
    let received = bench.notes("received.jsonl");
    let allowed = received
        .lines()
        .filter(|line| line.contains(r#""optionId": "WRONG""#));
    // Those whose name field is null are as good as any.
    assert_eq!(allowed.count(), 1, "{received}");
}

#[tokio::test]
async fn what_cannot_be_read_is_shown_as_another_s_and_waiting_leave_falls() {
    let mut bench = Bench::new(&[]);
    let (decide, _asked) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([
        ["call", "tool_call", {"toolCallId": "a", "title": "x", "name": "coach_get_rider"}],
        // Of another session's call by the same identifier.
        ["raw", r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"another","update":{"sessionUpdate":"tool_call_update","toolCallId":"a","name":5}}}"#],
        ["say", "-"],
        ["raw", r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":7,"update":{"sessionUpdate":"tool_call_update","toolCallId":"a"}}}"#],
        ["call", "tool_call_update", {"toolCallId": "a", "status": "completed"}],
        ["end"],
    ]))))
    .await;
    let expected = [
        session("session-1"),
        started("a", "get_rider"),
        TurnEvent::Text("-".to_owned()),
        finished("a", "get_rider", true),
        started("a (2)", "other"),
        finished("a (2)", "other", false),
    ];
    assert_eq!(events[..events.len() - 1], expected);

    // Leave that nobody has decided yet.
    let options = json!([{"optionId": "yes", "name": "", "kind": "allow_once"},
        {"optionId": "no", "name": "", "kind": "reject_once"}]);
    let ask = json!({"jsonrpc": "2.0", "id": "x", "method": "session/request_permission",
        "params": {"sessionId": "$session", "options": options,
            "toolCall": {"toolCallId": "b", "name": "coach_get_rider"}}});
    let turn = backend.send(play(&json!([
        ["raw", ask.to_string()],
        ["call", "tool_call_update", {"toolCallId": "b", "name": {"of": "Bash"}}],
        ["wait"],
        ["end", "cancelled"],
    ])));
    let is_refused = |bench: &Bench| {
        bench
            .notes("received.jsonl")
            .contains(r#""optionId": "no""#)
    };
    bench.until("it is refused", is_refused).await;
    assert!(decide.send(Permission::Allow).is_err());
    turn.cancel.cancel();
    finish(turn).await;
}

// ---- What is kept of a conversation ----

#[tokio::test]
async fn a_conversation_is_given_up_only_for_one_that_is_not_there() {
    for (how, kept) in [
        ("broken", Some(FailureKind::Service)),
        ("says-gone", None),
        ("cannot", None),
    ] {
        let bench = Bench::new(&[how]);
        let mut backend = bench.backend();
        backend.start(start(Some("earlier")));
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(failure(&events), kept, "{how}");
        let begun = bench.received("session/new").len();
        assert_eq!(begun, usize::from(kept.is_none()), "{how}");
        if kept.is_some() {
            // It is asked for again with the next message.
            finish(backend.send(said("Hi"))).await;
            assert_eq!(bench.received("session/resume").len(), 2);
        }
    }
}

#[tokio::test]
async fn a_conversation_is_not_given_up_for_one_accident() {
    let bench = Bench::new(&["dies-once"]);
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("earlier"));
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 2);
    assert!(bench.received("session/new").is_empty());

    // The second try is a little later, and a cancel does not wait for it.
    let bench = Bench::new(&["dies"]);
    let mut backend = bench.backend();
    backend.start(start(Some("gone")));
    let turn = backend.send(said("Hi"));
    bench
        .until("it is asked", |bench| {
            !bench.received("session/resume").is_empty()
        })
        .await;
    bench.until_all_are_gone().await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);

    // Nor for an agent that does not even get so far.
    let bench = Bench::new(&["dies-at-once"]);
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    for starts in [1, 2, 3] {
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [events.last().unwrap().clone()]);
        assert_eq!(failure(&events), Some(FailureKind::Stopped));
        assert_eq!(bench.starts(), starts);
    }
}

#[tokio::test]
async fn instructions_are_told_until_they_are_taken_and_then_never_again() {
    let bench = Bench::new(&["plain"]);
    let mut backend = bench.backend();
    let is_session = |event: &TurnEvent| matches!(event, TurnEvent::Session(_));
    // Not answered, not kept, and died of.
    for word in ["fake:busy", "fake:refuse", "fake:die"] {
        let events = finish(backend.send(said(word))).await;
        assert!(failure(&events).is_some(), "{word}");
        // So nobody takes this session up who does not know that.
        assert!(!events.iter().any(is_session), "{word}: {events:?}");
    }
    // A turn that is cancelled was heard.
    let mut turn = backend.send(said("fake:wait"));
    until(&mut turn, is_text).await;
    turn.cancel.cancel();
    assert_eq!(
        finish(turn).await,
        [session("session-1"), TurnEvent::Cancelled]
    );
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("session-1"));
    // Nor are they told again to another child that takes it up.
    finish(backend.send(said("fake:die"))).await;
    finish(backend.send(said("Hi"))).await;
    let told: Vec<bool> = bench
        .prompts()
        .iter()
        .map(|prompt| instructs(prompt))
        .collect();
    assert_eq!(told, [true, true, true, true, false, false, false]);
    assert_eq!(bench.received("session/new").len(), 1);

    // One that is known from an earlier run of the app has had them; a new one has not.
    backend.start(start(Some("earlier")));
    finish(backend.send(said("Hi"))).await;
    backend.start(start(None));
    finish(backend.send(said("Hi"))).await;
    let told: Vec<bool> = bench
        .prompts()
        .iter()
        .map(|prompt| instructs(prompt))
        .collect();
    assert_eq!(told[7..], [false, true]);
}

// ---- When it goes wrong ----

#[tokio::test]
async fn one_that_asks_and_never_reads_is_ended() {
    let mut bench = Bench::new(&[]);
    // Not by the limit of a silence.
    bench.config.silence_limit = Duration::from_secs(300);
    let mut backend = bench.backend();
    let flood = json!([["stop_reading"], ["flood_requests", 1_000_000], ["end"]]);
    let events = finish(backend.send(play(&flood))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
    bench.until_all_are_gone().await;
    assert_usable(&mut backend).await;

    // Between two turns as well.
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let flood = json!([["end"], ["stop_reading"], ["flood_requests", 1_000_000]]);
    finish(backend.send(play(&flood))).await;
    bench.until_all_are_gone().await;
    assert_usable(&mut backend).await;
}

#[tokio::test]
async fn one_that_dies_between_two_turns_is_replaced_though_its_own_child_lives() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([["end"], ["orphan"]])))).await;
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    bench.until_all_are_gone().await;
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn everything_said_before_a_death_is_heard_though_its_own_child_lives() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    // So many as the driver keeps for a reader.
    let mut steps: Vec<Value> = (0..300)
        .map(|count| json!(["say", format!("{count} ")]))
        .collect();
    steps.push(json!(["orphan"]));
    let mut turn = backend.send(play(&Value::Array(steps)));
    // Read slowly: what it has said waits for longer than its end takes to be noticed.
    until(&mut turn, is_text).await;
    bench
        .until("its child", |bench| {
            bench.notes("pids.txt").lines().count() == 2
        })
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let events = finish(turn).await;
    let all: String = (1..300).map(|count| format!("{count} ")).collect();
    assert!(text(&events) == all, "{} events", events.len());
    assert_eq!(failure(&events), Some(FailureKind::Stopped));
}

#[tokio::test]
async fn a_shutdown_cancels_what_was_sent_and_not_what_is_sent_later() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let mut first = backend.send(said("fake:wait"));
    until(&mut first, is_text).await;
    let others = [backend.send(said("fake:wait")), backend.send(said("Hi"))];
    let ended = backend.shutdown();
    let later = backend.send(said("Hi"));
    tokio::time::timeout(LONG, ended).await.expect("it ends");
    assert_eq!(finish(first).await, [TurnEvent::Cancelled]);
    for turn in others {
        assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    }
    assert_eq!(text(&finish(later).await), "Hello.");
}
