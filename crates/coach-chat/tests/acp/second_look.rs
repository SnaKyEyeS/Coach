//! What the independent reader tried on the cures of his findings: above all the rule by which
//! a call is ours. A test that is ignored shows a finding that is open.

use super::*;

fn play(steps: &Value) -> Said {
    said(&format!("fake:play {steps}"))
}

fn begins(fields: Value) -> Value {
    json!(["call", "tool_call", fields])
}

fn goes_on(fields: Value) -> Value {
    json!(["call", "tool_call_update", fields])
}

/// What comes of these steps of an agent: the decisions, as it heard them.
async fn decided(bench: &Bench, steps: &[Value]) -> Vec<String> {
    let mut backend = bench.backend();
    let mut steps = steps.to_vec();
    steps.push(json!(["end"]));
    let events = finish(backend.send(play(&Value::Array(steps)))).await;
    assert!(
        matches!(events.last(), Some(TurnEvent::Ended(_))),
        "{events:?}"
    );
    let said = text(&events);
    said.split_whitespace().map(str::to_owned).collect()
}

const YES: &str = "allow_once";
const NO: &str = "reject_once";

#[tokio::test]
async fn in_whatever_order_it_is_said_every_name_counts() {
    let ask = || json!(["ask", {"toolCallId": "a"}]);
    let ask_ours = || json!(["ask", {"toolCallId": "a", "name": "coach_get_rider"}]);
    let bash = || begins(json!({"toolCallId": "a", "title": "x", "name": "Bash"}));
    for (what, steps, expected) in [
        ("never announced", vec![ask()], vec![NO]),
        (
            "leave first, then another's",
            vec![ask_ours(), bash(), ask(), ask_ours()],
            vec![YES, NO, NO],
        ),
        (
            "leave first, then a call without a name",
            vec![
                ask_ours(),
                begins(json!({"toolCallId": "a", "title": "x"})),
                ask(),
            ],
            vec![YES, YES],
        ),
        (
            "leave was given, then it is renamed to another of ours",
            vec![
                ask_ours(),
                goes_on(json!({"toolCallId": "a", "name": "coach_propose"})),
                ask(),
                ask_ours(),
            ],
            vec![YES, NO, NO],
        ),
        (
            "refused, then it says it is ours",
            vec![
                json!(["ask", {"toolCallId": "a", "name": "Bash"}]),
                ask_ours(),
                begins(json!({"toolCallId": "a", "title": "x", "name": "coach_get_rider"})),
                ask(),
            ],
            vec![NO, NO, NO],
        ),
        (
            "what is said in another session is not said of it",
            vec![
                json!([
                    "raw",
                    r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"another","update":{"sessionUpdate":"tool_call","toolCallId":"a","title":"x","name":"coach_get_rider"}}}"#
                ]),
                ask(),
            ],
            vec![NO],
        ),
    ] {
        assert_eq!(decided(&Bench::new(&[]), &steps).await, expected, "{what}");
    }
}

#[tokio::test]
async fn an_identifier_says_nothing_of_another_turn() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let ask = json!(["ask", {"toolCallId": "a"}]);
    let call = begins(json!({"toolCallId": "a", "title": "x", "name": "coach_get_rider"}));
    for (steps, expected) in [
        (json!([call, ask, ["end"]]), "allow_once "),
        (json!([ask, ["end"]]), "reject_once "),
    ] {
        let events = finish(backend.send(play(&steps))).await;
        assert_eq!(text(&events), expected);
    }
}

#[tokio::test]
async fn two_ways_to_write_one_tool_are_one_name_and_no_other_way_is() {
    let ours = [
        "get_rider",
        "coach_get_rider",
        "coach__get_rider",
        "coach/get_rider",
        "coach.get_rider",
        "mcp__coach__get_rider",
    ];
    let mut steps = vec![begins(
        json!({"toolCallId": "a", "title": "x", "name": ours[0]}),
    )];
    for name in ours {
        steps.push(json!(["ask", {"toolCallId": "a", "name": name}]));
    }
    let others = [
        "coach_coach__get_rider",
        "coach_coach_get_rider",
        "coach__coach__get_rider",
        "mcp__coach__coach__get_rider",
        "mcp__coach__mcp__coach__get_rider",
        "coach__mcp__coach__get_rider",
        "mail__coach__get_rider",
        "mail_coach_get_rider",
        "mcp__mail__coach__get_rider",
        "mcp__coach__",
        "mcp__coach___get_rider",
        "coach___get_rider",
        "coach//get_rider",
        "coach/../get_rider",
        "coach.get.rider",
        "mcp_coach_get_rider",
        "mcp__get_rider",
        "mcp__coach_get_rider",
        "get_rider__coach",
    ];
    for name in others {
        steps.push(json!(["ask", {"toolCallId": name, "name": name}]));
    }
    let decided = decided(&Bench::new(&[]), &steps).await;
    assert_eq!(decided[..ours.len()], vec![YES; ours.len()]);
    assert_eq!(decided[ours.len()..], vec![NO; others.len()]);
}

#[tokio::test]
async fn an_agent_without_names_that_gives_one_is_held_to_it() {
    let begin =
        |kind: Value| begins(json!({"toolCallId": "a", "title": "coach/get_rider", "kind": kind}));
    let ask = || json!(["ask", {"toolCallId": "a"}]);
    for (what, steps, expected) in [
        (
            "a name that is another's",
            vec![
                begin(json!("read")),
                ask(),
                goes_on(json!({"toolCallId": "a", "name": "Bash"})),
                ask(),
            ],
            vec![YES, NO],
        ),
        (
            "the name in the request",
            vec![
                begin(json!("read")),
                json!(["ask", {"toolCallId": "a", "name": "Bash"}]),
                ask(),
            ],
            vec![NO, NO],
        ),
        (
            "the title becomes a command",
            vec![
                begin(json!("read")),
                json!(["ask", {"toolCallId": "a", "title": "rm -r ~"}]),
                ask(),
            ],
            vec![NO, NO],
        ),
        (
            "it only looked, and now it runs",
            vec![
                begin(json!("read")),
                json!(["ask", {"toolCallId": "a", "kind": "execute"}]),
                ask(),
            ],
            vec![NO, NO],
        ),
        (
            "a kind that nobody knows",
            vec![
                begin(json!("read")),
                json!(["ask", {"toolCallId": "a", "kind": "shell"}]),
            ],
            vec![NO],
        ),
        (
            "a title without a kind, in a request alone",
            vec![json!(["ask", {"toolCallId": "b", "title": "get_rider"}])],
            vec![NO],
        ),
    ] {
        let mut bench = Bench::new(&[]);
        bench.profile().names_by_title = true;
        assert_eq!(decided(&bench, &steps).await, expected, "{what}");
    }
}

/// The rule says: a field that holds no text makes the call another's. The protocol's own `name`
/// is such a field too, and a word of the agent's that cannot be read is no word for it.
#[tokio::test]
#[ignore = "finding 9: a name that cannot be read is taken for none, and the call stays ours"]
async fn a_name_that_cannot_be_read_is_not_passed_over() {
    let begin = || begins(json!({"toolCallId": "a", "title": "x", "name": "coach_get_rider"}));
    let ask = || json!(["ask", {"toolCallId": "a"}]);
    let mut heard = Vec::new();
    for said in [
        goes_on(json!({"toolCallId": "a", "name": ["Bash"]})),
        // Another call by the same identifier, without the title that the protocol asks for.
        begins(json!({"toolCallId": "a", "name": "Bash"})),
    ] {
        heard.extend(decided(&Bench::new(&[]), &[begin(), said, ask()]).await);
    }
    assert_eq!(heard, [NO, NO]);
}

/// A few thousand things said of many calls in an order that nobody chose, against the rule
/// written down a second time. What is shown is held to it as well.
#[tokio::test]
async fn what_is_decided_and_shown_follows_the_rule_whatever_is_said() {
    const NAMES: [Option<&str>; 8] = [
        None,
        None,
        Some("get_rider"),
        Some("mcp__coach__get_rider"),
        Some("coach_get_rider"),
        Some("coach_propose"),
        Some("Bash"),
        Some(""),
    ];
    let tool_of = |name: &str| match name {
        "get_rider" | "mcp__coach__get_rider" | "coach_get_rider" => Some("get_rider"),
        "coach_propose" => Some("propose"),
        _ => None,
    };
    let mut seed = 20_270_101_u64;
    let mut any = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % below as u64).unwrap()
    };
    let mut steps = Vec::new();
    // For each request: the call, and the tool if it is to be allowed.
    let mut expected = Vec::new();
    for call in 0..500 {
        let id = format!("c{call}");
        let mut names: Vec<&str> = Vec::new();
        let (mut is_known, mut was_foreign) = (false, false);
        for _ in 0..7 {
            let (name, own) = (NAMES[any(8)], NAMES[any(8)]);
            let mut fields = json!({"toolCallId": id});
            if let Some(name) = name {
                fields["name"] = json!(name);
            }
            if let Some(own) = own {
                fields["_meta"] = json!({"vendor": {"tool": own}});
            }
            let what = any(4);
            if what == 0 {
                // A new call, if there was one.
                if is_known {
                    names.clear();
                }
                fields["title"] = json!("coach_get_rider");
            }
            names.extend(name.iter().chain(&own));
            let tools: BTreeSet<_> = names.iter().map(|name| tool_of(name)).collect();
            was_foreign |= tools.len() > 1 || tools.contains(&None);
            match what {
                0 => steps.push(begins(fields)),
                1 => {
                    if any(3) == 0 {
                        fields["status"] = json!("completed");
                    }
                    steps.push(goes_on(fields));
                }
                _ => {
                    steps.push(json!(["ask", fields]));
                    let tool = tools.first().copied().flatten();
                    expected.push((id.clone(), tool.filter(|_| !was_foreign)));
                }
            }
            is_known |= what < 2;
        }
    }
    steps.push(json!(["end"]));
    let mut bench = Bench::new(&[]);
    bench.profile().tool_name = Some("/vendor/tool".to_owned());
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&Value::Array(steps)))).await;

    let mut asked = expected.iter();
    let mut open: Vec<(String, String)> = Vec::new();
    let mut allowed = 0;
    for event in &events {
        match event {
            TurnEvent::ToolStarted { call, tool } => open.push((call.clone(), tool.clone())),
            TurnEvent::ToolFinished { call, tool, .. } => {
                let place = open
                    .iter()
                    .position(|one| *one == (call.clone(), tool.clone()));
                open.remove(place.expect("what ends had begun, as the same"));
            }
            TurnEvent::Text(said) => {
                let (id, tool) = asked.next().unwrap();
                let wanted = if tool.is_some() { YES } else { NO };
                assert_eq!(said.trim_end(), wanted, "{id}");
                allowed += usize::from(tool.is_some());
                let of_it = |(call, _): &&(String, String)| {
                    call == id || call.starts_with(&format!("{id} ("))
                };
                let shown: Vec<_> = open.iter().filter(of_it).collect();
                assert!(shown.len() <= 1, "{shown:?}");
                if let Some((_, shown)) = shown.first() {
                    match tool {
                        Some(tool) => assert_eq!(shown, tool, "{id}"),
                        None => assert!(tool_of(shown).is_none(), "{id} is shown as {shown}"),
                    }
                }
            }
            _ => {}
        }
    }
    assert!(asked.next().is_none());
    assert!(allowed > 100, "{allowed}");
}

/// Busy with something else for longer than answers may wait, with many of its own under way:
/// that is no agent that does not read.
#[tokio::test]
async fn an_honest_agent_that_is_slow_to_read_is_not_ended() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(play(&json!([
        ["pause_reading", 13],
        ["ask_at_once", {"toolCallId": "a", "name": "coach_get_rider"}, 300],
        ["end"],
    ]))))
    .await;
    assert_eq!(text(&events).matches(YES).count(), 300, "{events:?}");
    // And a message that is longer than what a pipe holds.
    let events = finish(backend.send(play(&json!([["pause_reading", 13], ["end"]])))).await;
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    let first = backend.send(said("Hi"));
    assert!(matches!(
        finish(first).await.last(),
        Some(TurnEvent::Ended(_))
    ));
    let long = backend.send(said(&"long ".repeat(100_000)));
    let events = finish(long).await;
    assert!(
        matches!(events.last(), Some(TurnEvent::Ended(_))),
        "{events:?}"
    );
    assert_eq!(bench.starts(), 1);
}
