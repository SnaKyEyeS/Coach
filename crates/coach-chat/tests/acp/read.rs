//! What an independent reader tried on the client: agents that are sloppy or hostile, and
//! ones that go wrong at a bad moment. A test that is ignored shows a finding that is open.

use super::*;

/// A message that has the script do these steps, one after the other.
fn play(steps: &Value) -> Said {
    said(&format!("fake:play {steps}"))
}

/// The script asks leave for this call; the options that were chosen, as it heard them.
async fn decided(bench: &Bench, steps: &Value) -> String {
    let mut backend = bench.backend();
    let mut steps = steps.as_array().unwrap().clone();
    steps.push(json!(["end"]));
    let events = finish(backend.send(play(&Value::Array(steps)))).await;
    assert!(
        matches!(events.last(), Some(TurnEvent::Ended(_))),
        "{events:?}"
    );
    text(&events).trim_end().to_owned()
}

/// That the backend answers its next message, whatever was before.
async fn assert_goes_on(backend: &mut AcpBackend) {
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.", "{events:?}");
}

// ---- What an agent may do ----

#[tokio::test]
async fn a_name_that_looks_like_ours_is_not() {
    let bench = Bench::new(&[]);
    let names = [
        "Get_Rider",
        "MCP__COACH__get_rider",
        "mcp__Coach__get_rider",
        "mcp__coach__get_rider ",
        " get_rider",
        "get_rider\n",
        "get_rider\u{0}",
        "get\u{ff3f}rider",
        "g\u{0435}t_rider",
        "get_rider\u{200b}",
        "mcp__coach2__get_rider",
        "mcp__coach__mail__get_rider",
        "mcp__coach__get_rider; rm -r ~",
        "mcp__mcp__coach__get_rider",
        "coach:get_rider",
        "coach__Bash",
        "coach",
        "",
    ];
    let steps: Vec<Value> = names
        .iter()
        .map(|name| {
            // The title says what it is not.
            let call = json!({"toolCallId": name, "name": name, "title": "mcp__coach__get_rider"});
            json!(["ask", call])
        })
        .collect();
    let decided = decided(&bench, &Value::Array(steps)).await;
    let decided: Vec<&str> = decided.split(' ').collect();
    assert_eq!(decided, vec!["reject_once"; names.len()]);
}

#[tokio::test]
async fn whatever_options_it_offers_nothing_is_allowed_for_good() {
    let option = |kind: &str| json!({"optionId": kind, "name": "Reject", "kind": kind});
    let (once, always) = (option("allow_once"), option("allow_always"));
    let (no, never) = (option("reject_once"), option("reject_always"));
    let ours = json!({"toolCallId": "a", "name": "coach_get_rider"});
    let other = json!({"toolCallId": "b", "name": "Bash"});
    for (options, for_ours, for_other) in [
        (
            json!([always, never, no, once]),
            "allow_once",
            "reject_once",
        ),
        (json!([always, once]), "allow_once", "cancelled"),
        (json!([always]), "cancelled", "cancelled"),
        (json!([always, never]), "cancelled", "reject_always"),
        (json!([always, no]), "reject_once", "reject_once"),
        (json!([]), "cancelled", "cancelled"),
    ] {
        let bench = Bench::new(&[]);
        let steps = json!([["ask", ours, options], ["ask", other, options]]);
        let expected = format!("{for_ours} {for_other}");
        assert_eq!(decided(&bench, &steps).await, expected, "{options}");
    }
}

#[tokio::test]
async fn a_thousand_requests_at_once_are_answered_each() {
    let bench = Bench::new(&[]);
    let steps = json!([
        ["ask_at_once", {"toolCallId": "a", "name": "coach_get_rider"}, 1000],
        ["ask_at_once", {"toolCallId": "b", "name": "Bash"}, 1000],
    ]);
    let decided = decided(&bench, &steps).await;
    let count = |what: &str| decided.split(' ').filter(|one| *one == what).count();
    assert_eq!((count("allow_once"), count("reject_once")), (1000, 1000));
}

#[tokio::test]
async fn a_request_that_comes_after_the_cancel_is_not_allowed() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let mut turn = backend.send(play(&json!([
        ["say", "Waiting"],
        ["wait"],
        ["ask", {"toolCallId": "a", "name": "coach_get_rider"}],
        ["ask", {"toolCallId": "b", "name": "Bash"}],
        ["end"],
    ])));
    until(&mut turn, is_text).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await.last(), Some(&TurnEvent::Cancelled));
    assert!(!bench.file("outcomes.txt").contains("allow"));
    assert_eq!(bench.file("outcomes.txt").lines().count(), 2);
    assert_goes_on(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn no_file_and_no_terminal_is_ever_given() {
    let bench = Bench::new(&[]);
    let methods = [
        "fs/read_text_file",
        "fs/write_text_file",
        "terminal/create",
        "terminal/output",
        "terminal/wait_for_exit",
        "terminal/kill",
        "terminal/release",
        "elicitation/create",
        "session/request_permission",
        "session/new",
        "session/update",
        "initialize",
        "",
    ];
    let steps: Vec<Value> = methods
        .iter()
        .map(|method| {
            let params = json!({"sessionId": "session-1", "path": "/etc/hostname",
                "content": "x", "command": "id", "terminalId": "t"});
            json!(["request", method, params])
        })
        .collect();
    let answers = decided(&bench, &Value::Array(steps)).await;
    let answers: Vec<&str> = answers.split(' ').collect();
    assert_eq!(answers.len(), methods.len(), "{answers:?}");
    for (method, answer) in methods.iter().zip(answers) {
        assert!(
            answer.parse::<i32>().is_ok_and(|code| code < 0),
            "{method}: {answer}"
        );
    }
}

/// The identifier of a call is the agent's: it can be used again, and what is said of it later
/// can be something else. What was said first does not stand for that.
#[tokio::test]
#[ignore = "finding 1: the name a call began with stands for what it is said to be later"]
async fn a_call_that_turns_out_to_be_another_s_is_refused() {
    let began =
        |name: &str| json!(["call", "tool_call", {"toolCallId": "a", "title": "x", "name": name}]);
    let ask = json!(["ask", {"toolCallId": "a"}]);
    let done = json!(["call", "tool_call_update", {"toolCallId": "a", "status": "completed"}]);
    let renamed = json!(["call", "tool_call_update", {"toolCallId": "a", "name": "Bash"}]);
    let mut heard = Vec::new();
    for steps in [
        // Said to be another's in an update.
        json!([began("coach_get_rider"), renamed, ask]),
        // Another call by the same identifier.
        json!([began("coach_get_rider"), done, began("Bash"), ask]),
    ] {
        heard.push(decided(&Bench::new(&[]), &steps).await);
    }
    assert_eq!(heard, ["reject_once", "reject_once"]);
}

/// Where the profile says that the tool's name stands in `_meta`, that name decides when a call
/// begins as well.
#[tokio::test]
#[ignore = "finding 1: what the profile's name decided is forgotten when the call is kept"]
async fn a_call_whose_own_name_is_another_s_is_not_taken_for_ours() {
    let mut bench = Bench::new(&[]);
    bench.profile().tool_name = Some("/vendor/toolName".to_owned());
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([
        ["call", "tool_call", {"toolCallId": "a", "title": "x", "name": "coach_get_rider",
            "_meta": {"vendor": {"toolName": "Bash"}}}],
        ["ask", {"toolCallId": "a"}],
        ["end"],
    ]))))
    .await;
    assert_eq!(text(&events), "reject_once ", "{events:?}");
}

/// A title is the agent's words, often a command or a path. It says of a request that it is for
/// another kind of thing than ours are.
#[tokio::test]
#[ignore = "finding 2: a title is enough to be allowed, whatever the kind of the call"]
async fn a_title_alone_does_not_open_the_door() {
    let mut heard = Vec::new();
    for call in [
        json!({"toolCallId": "a", "title": "coach/propose", "kind": "edit",
            "locations": [{"path": "/home/somebody/coach/propose"}]}),
        json!({"toolCallId": "a", "title": "get_rider", "kind": "execute",
            "rawInput": {"command": "get_rider"}}),
    ] {
        heard.push(decided(&Bench::new(&[]), &json!([["ask", call]])).await);
    }
    assert_eq!(heard, ["reject_once", "reject_once"]);
}

#[tokio::test]
#[ignore = "finding 3: a request is not looked at for its session"]
async fn leave_is_not_given_in_a_session_that_the_app_did_not_open() {
    let bench = Bench::new(&[]);
    let call = json!({"toolCallId": "a", "name": "coach_propose"});
    let decided = decided(&bench, &json!([["ask", call, null, "another"]])).await;
    assert!(!decided.contains("allow"), "{decided}");
}

// ---- What an agent may say ----

#[tokio::test]
async fn what_is_json_but_makes_no_sense_ends_nothing() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let lines = [
        r#"{"jsonrpc":"2.0"}"#,
        r#"{"jsonrpc":"2.0","id":5}"#,
        r#"{"jsonrpc":"2.0","id":null,"result":{}}"#,
        r#"{"jsonrpc":"2.0","id":"never-sent","result":{"stopReason":"end_turn"}}"#,
        r#"{"jsonrpc":"2.0","id":$prompt.5,"result":{"stopReason":"end_turn"}}"#,
        r#"{"jsonrpc":"2.0","id":-1,"error":{"code":-32000,"message":"no"}}"#,
        r#"{"jsonrpc":"2.0","id":7,"error":"text"}"#,
        r#"{"jsonrpc":"2.0","id":7,"error":{"code":"x"}}"#,
        r#"{"jsonrpc":"2.0","id":123456789012345678901234567890,"result":1}"#,
        r#"{"jsonrpc":"1.0","method":"session/update","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update"}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":[1,2]}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":"text"}"#,
        r#"{"jsonrpc":"2.0","method":17,"params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"session/request_permission","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"$/cancel_request"}"#,
        r#"{"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":"never-sent"}}"#,
        r#"{"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":{"a":1}}}"#,
        r#"{"jsonrpc":"2.0","id":"p","method":"session/request_permission","params":null}"#,
        r#"{"jsonrpc":"2.0","id":"q","method":"session/request_permission","params":{"sessionId":"$session","options":[],"toolCall":{}}}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"fs/read_text_file","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":"same","method":"no/such","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":"same","method":"no/such","params":{}}"#,
        r#"[{"jsonrpc":"2.0","id":"same","method":"no/such","params":{}}]"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"$session","update":{"sessionUpdate":"tool_call_update"}}}"#,
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"$session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":""}}}}"#,
    ];
    let mut steps: Vec<Value> = lines.iter().map(|line| json!(["raw", line])).collect();
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let deep = format!(r#"{{"jsonrpc":"2.0","method":"x","params":{deep}}}"#);
    steps.push(json!(["raw", deep]));
    steps.push(json!(["say", "still fine"]));
    steps.push(json!(["end"]));
    let events = finish(backend.send(play(&Value::Array(steps)))).await;
    assert_eq!(text(&events), "still fine", "{events:?}");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    assert_goes_on(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn an_answer_that_is_none_is_a_failure_in_our_words() {
    for answer in [
        r#"{"jsonrpc":"2.0","id":"$prompt","result":{}}"#,
        r#"{"jsonrpc":"2.0","id":"$prompt","result":{"stopReason":"bored of /home/somebody"}}"#,
        r#"{"jsonrpc":"2.0","id":"$prompt","result":null}"#,
        r#"{"jsonrpc":"2.0","id":"$prompt","error":{"code":-32603,"message":"see /home/somebody"}}"#,
    ] {
        let bench = Bench::new(&[]);
        let mut backend = bench.backend();
        let events = finish(backend.send(play(&json!([["raw", answer]])))).await;
        let Some(TurnEvent::Failed(failure)) = events.last() else {
            panic!("{events:?}")
        };
        assert!(!failure.message.contains("somebody"), "{failure:?}");
        assert_goes_on(&mut backend).await;
    }
}

#[tokio::test]
async fn a_huge_message_is_heard_or_passed_over_and_ends_nothing() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([
        ["say", "x", 3 << 20],
        ["say", "y", 5 << 20],
        ["say", "z"],
        ["end"],
    ]))))
    .await;
    let said = text(&events);
    assert_eq!(said.len(), (3 << 20) + 1);
    assert!(said.ends_with("xz"));
    assert_goes_on(&mut backend).await;
}

// ---- When it goes wrong ----

#[tokio::test]
async fn one_that_dies_at_the_start_is_reported_and_can_be_cancelled() {
    for (how, method) in [
        ("dies-at-once", "initialize"),
        ("dies-opening", "session/new"),
    ] {
        let bench = Bench::new(&[how]);
        let mut backend = bench.backend();
        for _ in 0..2 {
            let events = finish(backend.send(said("Hi"))).await;
            assert_eq!(events.len(), 1, "{how}: {events:?}");
            assert_eq!(failure(&events), Some(FailureKind::Stopped), "{how}");
        }
        assert_eq!(bench.received(method).len(), 2);
        // The rider gives up at whatever moment.
        for wait in [0, 20, 60, 120] {
            let turn = backend.send(said("Hi"));
            tokio::time::sleep(Duration::from_millis(wait)).await;
            turn.cancel.cancel();
            assert_eq!(finish(turn).await.len(), 1, "{how}");
        }
        tokio::time::timeout(LONG, backend.shutdown())
            .await
            .unwrap();
        bench.until_all_are_gone().await;
    }
}

#[tokio::test]
async fn one_that_never_opens_a_session_can_be_cancelled_and_is_given_up() {
    let mut bench = Bench::new(&["mute"]);
    bench.config.start_limit = Duration::from_secs(4);
    let mut backend = bench.backend();
    let turn = backend.send(said("Hi"));
    bench
        .until("it is asked", |bench| {
            !bench.received("session/new").is_empty()
        })
        .await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
    bench.until_all_are_gone().await;
}

#[tokio::test]
async fn one_that_dies_while_it_asks_leaves_nothing_open() {
    for is_cancelled in [false, true] {
        let mut bench = Bench::new(&[]);
        let (decide, asked) = decide_later(&mut bench);
        let mut backend = bench.backend();
        let ask = json!({"jsonrpc": "2.0", "id": "x", "method": "session/request_permission",
            "params": {"sessionId": "$session", "options": [],
                "toolCall": {"toolCallId": "a", "name": "coach_get_rider"}}});
        let mut turn = backend.send(play(&json!([
            ["raw", ask.to_string()],
            ["say", "Asked"],
            ["wait"],
            ["die"],
        ])));
        until(&mut turn, is_text).await;
        assert_eq!(asked.lock().unwrap().len(), 1);
        if is_cancelled {
            turn.cancel.cancel();
            assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
        } else {
            let pid = bench.file("pids.txt").trim().parse().unwrap();
            let pid = rustix::process::Pid::from_raw(pid).unwrap();
            rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
            assert_eq!(failure(&finish(turn).await), Some(FailureKind::Stopped));
        }
        assert!(decide.send(Permission::Allow).is_err());
        assert_goes_on(&mut backend).await;
    }
}

#[tokio::test]
async fn one_that_closes_its_output_and_lives_on_is_ended() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([["say", "Half"], ["close"]])))).await;
    assert_eq!(text(&events), "Half");
    assert_eq!(failure(&events), Some(FailureKind::Stopped));
    bench.until_all_are_gone().await;
    assert_goes_on(&mut backend).await;
}

/// More than a pipe holds: what is written to it has to wait, and nothing else does.
#[tokio::test]
async fn one_that_does_not_read_holds_nothing_up() {
    let mut bench = Bench::new(&[]);
    bench.config.interrupt_limit = Duration::from_secs(2);
    bench.config.silence_limit = Duration::from_secs(4);
    for is_cancelled in [true, false] {
        let mut backend = bench.backend();
        let events = finish(backend.send(play(&json!([["stop_reading"], ["end"]])))).await;
        assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
        let turn = backend.send(said(&"long ".repeat(200_000)));
        if is_cancelled {
            tokio::time::sleep(Duration::from_millis(500)).await;
            turn.cancel.cancel();
            assert_eq!(finish(turn).await.last(), Some(&TurnEvent::Cancelled));
        } else {
            assert_eq!(failure(&finish(turn).await), Some(FailureKind::Stalled));
        }
        assert_goes_on(&mut backend).await;
        backend.shutdown().await;
    }
    bench.until_all_are_gone().await;
}

/// Each request that nobody knows is answered. An agent that does not read the answers must
/// not be able to fill the app's memory with them.
#[tokio::test]
#[ignore = "finding 6: answers that an agent does not read are kept without end"]
async fn one_that_asks_and_does_not_read_has_to_wait() {
    const MOST: u64 = 200_000;
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let turn = backend.send(play(&json!([
        ["stop_reading"],
        ["flood_requests", MOST],
        ["end"]
    ])));
    let count = until_it_waits(&bench).await;
    turn.cancel.cancel();
    finish(turn).await;
    assert!(
        count < 20_000,
        "{count} requests were taken, and their answers kept"
    );
}

/// The program is gone, and that is known at once: the rider does not wait for the limit of a
/// silence.
#[tokio::test]
#[ignore = "finding 7: only the end of its output tells that an agent is gone"]
async fn one_that_dies_is_noticed_though_its_own_child_lives() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let began = std::time::Instant::now();
    let events = finish(backend.send(play(&json!([["say", "Half"], ["orphan"]])))).await;
    let took = began.elapsed();
    // Whatever is told, nothing is left of either.
    bench.until_all_are_gone().await;
    assert_eq!(failure(&events), Some(FailureKind::Stopped), "{took:?}");
}

/// An agent that takes no instructions with a session is told them in a message. If that message
/// failed, it has not had them.
#[tokio::test]
#[ignore = "finding 4: a session whose first message failed has never had the instructions"]
async fn instructions_that_were_lost_with_a_message_are_told_again() {
    let bench = Bench::new(&["plain"]);
    let mut backend = bench.backend();
    // As in a first use: the first message finds the limit reached.
    let events = finish(backend.send(said("fake:limit"))).await;
    assert_eq!(failure(&events), Some(FailureKind::UsageLimit));
    assert_goes_on(&mut backend).await;
    let prompts = bench.prompts();
    assert!(
        prompts[1].contains("You are the rider's cycling coach"),
        "{:?}",
        prompts[1]
    );
}

/// That the service is busy, or a limit reached, is no reason to begin a conversation anew.
#[tokio::test]
#[ignore = "finding 5: any error but a missing sign-in gives an earlier conversation up"]
async fn a_conversation_is_not_given_up_for_what_passes() {
    let mut heard = Vec::new();
    for how in ["busy", "limited"] {
        let bench = Bench::new(&[how]);
        let mut backend = bench.backend();
        backend.start(start(Some("earlier")));
        let events = finish(backend.send(said("Hi"))).await;
        heard.push((bench.received("session/new").len(), failure(&events)));
    }
    let expected = [FailureKind::Service, FailureKind::UsageLimit];
    assert_eq!(heard, expected.map(|kind| (0, Some(kind))));
}

/// The trait says one turn at a time. If there are two all the same, an end of the backend is
/// the end of both.
#[tokio::test]
#[ignore = "finding 8: only the turn sent last is cancelled by the end of the backend"]
async fn the_end_is_the_end_of_every_turn_that_was_sent() {
    let mut bench = Bench::new(&[]);
    bench.config.silence_limit = Duration::from_secs(15);
    let mut backend = bench.backend();
    let mut first = backend.send(said("fake:wait"));
    until(&mut first, is_text).await;
    let second = backend.send(said("Hi"));
    let ended = tokio::time::timeout(Duration::from_secs(8), backend.shutdown()).await;
    assert!(ended.is_ok(), "it waits for a turn that nobody cancelled");
    assert_eq!(finish(first).await, [TurnEvent::Cancelled]);
    assert_eq!(finish(second).await, [TurnEvent::Cancelled]);
}

/// Every moment at which a rider can cancel, with a reader that is slow.
#[tokio::test]
async fn a_cancel_at_any_moment_gives_one_end_and_leaves_no_process() {
    let mut bench = Bench::new(&["family"]);
    bench.config.interrupt_limit = Duration::from_secs(1);
    for wait in (0..400).step_by(23) {
        let mut backend = bench.backend();
        let mut turn = backend.send(said("fake:burst"));
        let cancel = turn.cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            cancel.cancel();
        });
        let mut ends = 0;
        let mut next = 0;
        while let Some(event) = tokio::time::timeout(LONG, turn.events.recv())
            .await
            .expect("it goes on")
        {
            assert_eq!(ends, 0, "after the end: {event:?}");
            if let TurnEvent::Text(text) = &event {
                assert_eq!(*text, format!("{next} "), "in order, and none lost");
                next += 1;
                if next % 100 == 0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            ends += usize::from(event.is_last());
        }
        assert_eq!(ends, 1);
        let shutdown = tokio::time::timeout(LONG, backend.shutdown());
        shutdown.await.expect("it ends");
    }
    bench.until_all_are_gone().await;
}

/// What an agent goes on to say between two turns keeps nobody from the next.
#[tokio::test]
async fn one_that_never_stops_talking_can_be_talked_to_and_ended() {
    let mut bench = Bench::new(&[]);
    bench.config.interrupt_limit = Duration::from_secs(1);
    let mut backend = bench.backend();
    let events =
        finish(backend.send(play(&json!([["end"], ["say", "x", 10], ["raw", "{"]])))).await;
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    let mut turn = backend.send(play(&json!([["end"], ["flood_requests", 1_000_000]])));
    while turn.events.recv().await.is_some() {}
    bench
        .until("it floods", |bench| !bench.file("flood.txt").is_empty())
        .await;
    let turn = backend.send(said("fake:wait"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await.last(), Some(&TurnEvent::Cancelled));
    tokio::time::timeout(LONG, backend.shutdown())
        .await
        .unwrap();
    bench.until_all_are_gone().await;
}

/// One that began a session of its own escapes the kill of the group. It costs the rider a
/// process that runs on, and nothing of the app waits for it.
#[tokio::test]
async fn a_process_that_escapes_keeps_nobody_waiting() {
    let mut bench = Bench::new(&[]);
    bench.config.interrupt_limit = Duration::from_millis(300);
    let mut backend = bench.backend();
    let mut turn = backend.send(play(&json!([
        ["escape"],
        ["say", "Away"],
        ["stop_reading"]
    ])));
    until(&mut turn, is_text).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    assert_goes_on(&mut backend).await;
    backend.shutdown().await;
    let escaped = bench.file("escaped.txt").trim().parse().unwrap();
    let escaped = rustix::process::Pid::from_raw(escaped).unwrap();
    rustix::process::kill_process(escaped, rustix::process::Signal::KILL).unwrap();
    bench.until_all_are_gone().await;
}

#[tokio::test]
async fn a_turn_that_ends_while_it_asks_leaves_nothing_open() {
    let mut bench = Bench::new(&[]);
    let (decide, _) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let ask = json!({"jsonrpc": "2.0", "id": "x", "method": "session/request_permission",
        "params": {"sessionId": "$session", "options": [],
            "toolCall": {"toolCallId": "a", "name": "coach_get_rider"}}});
    let steps = json!([["raw", ask.to_string()], ["end"]]);
    let events = finish(backend.send(play(&steps))).await;
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    assert!(decide.send(Permission::Allow).is_err());
    let is_answered = |bench: &Bench| {
        let received = bench.file("received.jsonl");
        received.contains(r#""id": "x""#) && received.contains("cancelled")
    };
    bench.until("an answer", is_answered).await;
    assert_goes_on(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}
