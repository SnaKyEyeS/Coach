//! The toolbox and the server are one way to a tool: the same list, the same answers, the
//! same record, also for a call that is refused, cancelled or waits for the rider.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_mcp::{ServeOptions, ToolOutcome, Toolbox};
use common::Bench;
use rmcp::model::{CallToolRequest, CallToolRequestParams, ClientRequest};
use rmcp::service::PeerRequestOptions;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(60);

async fn bench() -> (Bench, Toolbox) {
    let bench = Bench::with_wait(WAIT).await;
    let options = ServeOptions {
        answer_wait: Some(WAIT),
    };
    let toolbox = Toolbox::new(bench.app.clone(), options, CancellationToken::new());
    (bench, toolbox)
}

async fn through(toolbox: &Toolbox, tool: &str, arguments: Value) -> ToolOutcome {
    toolbox
        .call(tool, arguments, CancellationToken::new())
        .await
}

/// The latest record of a call, without when it was made.
async fn last_record(bench: &Bench) -> (String, String, String) {
    let calls = bench.app.coach_calls(1).await.unwrap();
    let call = calls.first().expect("a record");
    (
        call.tool.clone(),
        call.arguments.clone(),
        call.outcome.clone(),
    )
}

/// Both ways, one after the other, and the record each left.
async fn same(bench: &Bench, toolbox: &Toolbox, tool: &str, arguments: Value) -> ToolOutcome {
    let served = bench.call(tool, arguments.clone()).await;
    let first = last_record(bench).await;
    let boxed = through(toolbox, tool, arguments).await;
    assert_eq!(
        (boxed.text.as_str(), boxed.is_error),
        (served.text.as_str(), served.is_error),
        "{tool}"
    );
    assert_eq!(last_record(bench).await, first, "{tool}");
    boxed
}

#[tokio::test]
async fn the_list_is_the_server_s() {
    let (bench, toolbox) = bench().await;
    let served = bench.client.list_all_tools().await.unwrap();
    let boxed = toolbox.list();
    assert_eq!(served.len(), boxed.len());
    for (served, boxed) in served.iter().zip(&boxed) {
        assert_eq!(served.name, boxed.name);
        assert_eq!(served.description.as_deref(), Some(boxed.description));
        assert_eq!(*served.input_schema, boxed.schema, "{}", boxed.name);
        let annotations = served.annotations.as_ref().unwrap();
        assert_eq!(annotations.read_only_hint, Some(!boxed.writes));
        assert_eq!(served.title.as_deref(), Some(boxed.label));
    }
}

#[tokio::test]
async fn a_call_and_a_refused_one_are_the_same() {
    let (bench, toolbox) = bench().await;
    assert!(
        !same(&bench, &toolbox, "get_rider", json!({}))
            .await
            .is_error
    );
    assert!(
        !same(&bench, &toolbox, "get_calendar", json!({}))
            .await
            .is_error
    );
    let wrong = json!({"from": "yesterday"});
    assert!(same(&bench, &toolbox, "get_calendar", wrong).await.is_error);
    let none = same(&bench, &toolbox, "no_such_tool", json!({})).await;
    assert_eq!(none.text, "there is no tool \"no_such_tool\"");
}

#[tokio::test]
async fn an_address_is_taken_out_on_either_way() {
    let (bench, toolbox) = bench().await;
    let arguments = json!({"date": "a.rider@example.org"});
    same(&bench, &toolbox, "get_rider", arguments).await;
    let (_, kept, outcome) = last_record(&bench).await;
    assert!(
        !kept.contains('@') && !outcome.contains('@'),
        "{kept} {outcome}"
    );
}

fn proposal(ftp: u32) -> Value {
    json!({"reason": "Tested.", "changes": [{"set_profile": {"value": {"ftp_w": ftp}}}]})
}

/// Declines the proposal of this figure when it comes, with these words.
async fn decline_the_one_of(bench: &Bench, ftp: u32, words: &str) {
    // Each proposal of a test has a figure of its own, in what it says to change.
    let figure = ftp.to_string();
    let mut proposals = bench.app.proposals();
    let state = proposals
        .until(|state| {
            let mut pending = state.pending.iter();
            pending.any(|one| format!("{one:?}").contains(&figure))
        })
        .await
        .expect("a proposal");
    let mut pending = state.pending.iter();
    let one = pending.find(|one| format!("{one:?}").contains(&figure));
    let id = one.unwrap().id;
    bench.app.decline(id, words).await.unwrap();
}

/// The answer without what is made anew each time.
fn without_ids(text: &str) -> Value {
    let mut answer: Value = serde_json::from_str(text).unwrap();
    answer.as_object_mut().unwrap().remove("proposal_id");
    answer
}

#[tokio::test]
async fn a_proposal_waits_for_the_rider_on_either_way() {
    let (bench, toolbox) = bench().await;
    let (served, ()) = tokio::join!(
        bench.call("propose", proposal(221)),
        decline_the_one_of(&bench, 221, "Not yet.")
    );
    let (boxed, ()) = tokio::join!(
        through(&toolbox, "propose", proposal(219)),
        decline_the_one_of(&bench, 219, "Not yet.")
    );
    assert!(!served.is_error && !boxed.is_error, "{}", boxed.text);
    assert_eq!(
        without_ids(&served.text)["outcome"],
        without_ids(&boxed.text)["outcome"]
    );
    assert_eq!(without_ids(&boxed.text)["outcome"], "declined");
    assert_eq!(last_record(&bench).await.2, "declined");
}

#[tokio::test]
async fn a_cancelled_wait_leaves_the_proposal_and_records_the_call() {
    let (bench, toolbox) = bench().await;
    // Over the server.
    let request = CallToolRequestParams::new("propose")
        .with_arguments(proposal(222).as_object().unwrap().clone());
    let handle = bench
        .client
        .send_cancellable_request(
            ClientRequest::CallToolRequest(CallToolRequest::new(request)),
            PeerRequestOptions::no_options(),
        )
        .await
        .unwrap();
    let mut proposals = bench.app.proposals();
    proposals.until(|state| state.pending.len() == 1).await;
    handle.cancel(None).await.unwrap();
    let served = loop {
        if bench.app.coach_calls(1).await.unwrap().len() == 1 {
            break last_record(&bench).await;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };

    // In the program.
    let cancel = CancellationToken::new();
    let call = toolbox.call("propose", proposal(223), cancel.clone());
    let cancels = async {
        proposals.until(|state| state.pending.len() == 2).await;
        cancel.cancel();
    };
    let (answer, ()) = tokio::join!(call, cancels);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(without_ids(&answer.text)["outcome"], "pending");
    assert_eq!(served.2, "pending");
    assert_eq!(last_record(&bench).await.2, "pending");
    assert_eq!(bench.app.proposals().latest().pending.len(), 2);
}

#[tokio::test]
async fn stopping_ends_a_wait() {
    let bench = Bench::with_wait(WAIT).await;
    let stopped = CancellationToken::new();
    let options = ServeOptions {
        answer_wait: Some(WAIT),
    };
    let toolbox = Toolbox::new(bench.app.clone(), options, stopped.clone());
    let mut proposals = bench.app.proposals();
    let (answer, ()) = tokio::join!(through(&toolbox, "propose", proposal(224)), async {
        proposals.until(|state| !state.pending.is_empty()).await;
        stopped.cancel();
    });
    assert_eq!(without_ids(&answer.text)["outcome"], "pending");
}

#[tokio::test]
async fn the_resources_are_the_server_s() {
    let (bench, toolbox) = bench().await;
    let served = bench.client.list_all_resources().await.unwrap();
    let boxed = toolbox.resources();
    assert_eq!(served.len(), boxed.len());
    for (served, boxed) in served.iter().zip(&boxed) {
        assert_eq!(served.uri, boxed.uri);
        let (text, _) = toolbox.read_resource(boxed.uri).await.unwrap();
        let read = bench
            .client
            .read_resource(rmcp::model::ReadResourceRequestParams::new(boxed.uri))
            .await
            .unwrap();
        let read = serde_json::to_value(read).unwrap();
        assert_eq!(read["contents"][0]["text"], text.as_str(), "{}", boxed.uri);
    }
    assert!(toolbox.read_resource("coach://nothing").await.is_err());
}
