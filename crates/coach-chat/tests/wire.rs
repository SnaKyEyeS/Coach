//! Commands and events of the chat as a host carries them: written as JSON, read
//! back the same. `tests/golden/` has an example of each; make them again with
//! `COACH_WRITE_GOLDEN=1 cargo test -p coach-chat --test wire`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::PathBuf;

use coach_app_core::coach::{
    ConversationLine, MessageLine, PlanOutline, PreviewPhase, PreviewSession, PreviewWeek,
    ProposalPreview, SessionChange, WeekLoad,
};
use coach_app_core::offer::{Action, Offer};
use coach_app_core::open_page::OpenPage;
use coach_app_core::wire::Span;
use coach_chat::{
    CallState, CardStatus, ChatCommand, ChatEvent, Failure, FailureKind, PageWords, ProviderCard,
    ProviderCards, Quota, Remedy, Status, Suggestion, TurnOutcome, Usage, Working, builtin_agents,
};
use coach_core::model::{Id, Speaker};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn id<T>(name: &str) -> Id<T> {
    Id::derived("2026-12-22T17:00:00Z".parse().unwrap(), name)
}

fn preview() -> ProposalPreview {
    let day = |d| jiff::civil::date(2027, 1, d);
    let week = |sessions, hours: u64, load| WeekLoad {
        sessions,
        duration: Span::length(std::time::Duration::from_secs(hours * 3600)),
        load,
        text: format!("{sessions} sessions, {hours} h, load {load}"),
    };
    ProposalPreview {
        proposal: id("proposal"),
        plan: Some(PlanOutline {
            name: "Spring".to_owned(),
            goal: Some("Gran Fondo, Sat 3 Apr".to_owned()),
            goal_text: Some("Gran Fondo, Sat 3 Apr".to_owned()),
            dates_text: Some("5 Jan to 30 Jan".to_owned()),
            phases: vec![PreviewPhase {
                name: "Base".to_owned(),
                start: Some(day(4)),
                end: Some(day(31)),
                dates_text: "4 Jan to 31 Jan".to_owned(),
            }],
            first: Some(day(5)),
            last: Some(day(30)),
            sessions: 16,
            facts_text: "Gran Fondo, Sat 3 Apr · 16 sessions".to_owned(),
        }),
        summary: vec!["16 sessions are added.".to_owned()],
        weeks: vec![PreviewWeek {
            monday: day(4),
            label: "Mon 4 Jan".to_owned(),
            monday_text: "Week of Mon 4 Jan".to_owned(),
            phase: Some("Base".to_owned()),
            before: week(0, 0, 0.0),
            after: week(4, 6, 310.0),
            head_text: "Week of Mon 4 Jan · Base".to_owned(),
            change_text: "4 sessions · 6 h · load 310, was nothing".to_owned(),
        }],
        sessions: vec![PreviewSession {
            date: day(5),
            day: "Tue 5 Jan".to_owned(),
            title: "Sweet spot 3 × 10".to_owned(),
            duration: Some(Span::length(std::time::Duration::from_secs(3600))),
            load: Some(70.0),
            change: SessionChange::Added,
            change_text: "Added".to_owned(),
            from_day: None,
            date_text: "Tue 5 Jan".to_owned(),
            from_date_text: None,
            facts_text: "Tue 5 Jan · new · 1 h · load 70".to_owned(),
        }],
        sessions_not_listed: 12,
        not_listed_text: Some("And 12 more sessions.".to_owned()),
    }
}

fn name(value: &Value) -> String {
    match value {
        Value::String(name) => name.clone(),
        Value::Object(fields) => fields.keys().next().unwrap().clone(),
        other => panic!("{other}"),
    }
}

/// Holds the examples to the types, and the golden file to the examples.
fn check<T>(file: &str, all: &[T])
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let mut examples = BTreeMap::new();
    for value in all {
        let json = serde_json::to_value(value).unwrap();
        let read: T = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(read, *value);
        examples.insert(name(&json), json);
    }
    assert_eq!(examples.len(), all.len(), "one example of each");
    // Serde names every variant it knows when it is given one it does not.
    let unknown = serde_json::from_str::<T>("\"no_such\"")
        .unwrap_err()
        .to_string();
    assert_eq!(unknown.matches('`').count() / 2 - 1, all.len(), "{unknown}");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(file);
    // Sorted: which crates are built decides whether a value keeps the order it was made in.
    examples.values_mut().for_each(Value::sort_all_objects);
    let written = serde_json::to_string_pretty(&examples).unwrap() + "\n";
    if std::env::var_os("COACH_WRITE_GOLDEN").is_some() {
        std::fs::write(&path, &written).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        kept, written,
        "{file}: make it again and look at the difference"
    );
}

#[test]
fn every_command_can_be_sent() {
    check(
        "commands.json",
        &[
            ChatCommand::CheckStatus,
            ChatCommand::List,
            ChatCommand::Open {
                conversation: id("conversation"),
                asked: true,
            },
            ChatCommand::New,
            ChatCommand::Send {
                text: "Can I move Thursday?".to_owned(),
                at: Some(OpenPage {
                    page: "calendar".to_owned(),
                    id: None,
                }),
            },
            ChatCommand::Answer {
                proposal: id("proposal"),
                words: "Not Saturday.".to_owned(),
                at: None,
            },
            ChatCommand::AskAbout {
                subject: OpenPage {
                    page: "ride".to_owned(),
                    id: Some("01a29e96-9b40-7000-8000-ffffffffffff".to_owned()),
                },
            },
            ChatCommand::Cancel,
            ChatCommand::Looking {
                at: Some(OpenPage {
                    page: "ride".to_owned(),
                    id: Some("01a29e96-9b40-7000-8000-ffffffffffff".to_owned()),
                }),
            },
            ChatCommand::LookAgain { ride: id("ride") },
            ChatCommand::Delete {
                conversation: id("conversation"),
            },
            ChatCommand::Preview {
                proposal: id("proposal"),
            },
            ChatCommand::SignIn,
            ChatCommand::SignOut,
            ChatCommand::SignInCode {
                code: "the-code-the-page-shows".to_owned(),
            },
            ChatCommand::CancelSignIn,
            ChatCommand::ListProviders,
            ChatCommand::SelectProvider {
                id: "claude".to_owned(),
            },
            ChatCommand::Install {
                id: "claude".to_owned(),
            },
            ChatCommand::CancelInstall,
            ChatCommand::Shutdown,
        ],
    );
}

#[test]
fn every_event_can_be_sent() {
    let conversation = id("conversation");
    let message = MessageLine {
        id: id("message"),
        speaker: Speaker::Coach,
        text: "Yes: to Friday.".to_owned(),
        proposals: vec![id("proposal")],
        looked_text: Some("Looked at your calendar and your rides".to_owned()),
        at_unix_ms: 1_798_000_000_000,
        said_text: "Wed 23 Dec, 04:26".to_owned(),
    };
    let limit = Failure {
        kind: FailureKind::UsageLimit,
        message: "You have reached the limit of your Claude subscription.".to_owned(),
        remedy: Remedy::Wait,
        retry_at_unix_ms: Some(1_798_010_000_000),
    };
    let signed_out = Failure::new(FailureKind::NotLoggedIn, "You are not signed in to Claude.");
    let agent = builtin_agents().unwrap().remove(0);
    check(
        "events.json",
        &[
            ChatEvent::Status(Status::Ready {
                version: "2.1.357 (Claude Code)".to_owned(),
            }),
            ChatEvent::connection(&Status::Unavailable(signed_out.clone())),
            ChatEvent::Answered {
                proposal: id("proposal"),
                taken: true,
                conversation: Some(conversation),
            },
            ChatEvent::Conversations(vec![ConversationLine {
                id: conversation,
                title: "Can I move Thursday?".to_owned(),
                started_at_unix_ms: 1_798_000_000_000,
                started_unix_ms: 1_798_000_000_000,
                started_text: "Wed 23 Dec, 04:26".to_owned(),
                group_text: "This week".to_owned(),
                day_text: "Wed 23 Dec".to_owned(),
                riders_own: true,
                delete_confirm_text: "Delete this conversation?".to_owned(),
                backend_session: None,
                ride: Some(id("ride")),
            }]),
            ChatEvent::Opened {
                conversation: Some(conversation),
                messages: vec![message.clone()],
                answering: true,
                working: Some(Working {
                    text: "Reading your calendar".to_owned(),
                    waits: false,
                }),
            },
            ChatEvent::Working {
                conversation,
                working: Some(Working {
                    text: "Waiting for your answer".to_owned(),
                    waits: true,
                }),
            },
            ChatEvent::Suggestions(vec![Suggestion {
                text: "How was my week?".to_owned(),
            }]),
            ChatEvent::Message {
                conversation,
                message,
            },
            ChatEvent::Text {
                conversation,
                text: "Yes".to_owned(),
            },
            ChatEvent::Tool {
                conversation,
                call: "toolu_1".to_owned(),
                tool: "propose".to_owned(),
                state: CallState::Waiting,
                text: "Proposing a change".to_owned(),
                waiting_text: Some("Waiting for your answer".to_owned()),
            },
            ChatEvent::ToolStarted {
                conversation,
                call: "toolu_1".to_owned(),
                tool: "propose".to_owned(),
                label: "Proposing a change (waiting for you)".to_owned(),
                done_label: "Proposed a change".to_owned(),
            },
            ChatEvent::ToolFinished {
                conversation,
                call: "toolu_1".to_owned(),
                tool: "propose".to_owned(),
                label: "Proposed a change".to_owned(),
                failed: false,
            },
            ChatEvent::Retrying {
                conversation,
                message: "The coach cannot be reached; trying again (2).".to_owned(),
                text: "The coach cannot be reached; trying again (2).".to_owned(),
            },
            ChatEvent::TurnEnded {
                conversation,
                outcome: TurnOutcome::Answered,
                usage: Some(Usage {
                    duration_ms: 2100,
                    input_tokens: 4200,
                    output_tokens: 180,
                    quota: Some(Quota {
                        window: "five_hour".to_owned(),
                        used_share: Some(0.25),
                        resets_at_unix_ms: Some(1_798_010_000_000),
                    }),
                }),
            },
            ChatEvent::Preview(Box::new(preview())),
            ChatEvent::Applied {
                proposal: id("proposal"),
                changes: vec!["Tue 29 Dec: Endurance 60 min moves to Wed 30 Dec".to_owned()],
                message: coach_app_core::coach::free_change_notice(),
                text: coach_app_core::coach::free_change_notice(),
                offers: Vec::new(),
            },
            ChatEvent::SignInPage {
                url: "https://claude.example/oauth?state=abc".to_owned(),
            },
            ChatEvent::SignInEnded { cancelled: false },
            ChatEvent::Providers(ProviderCards {
                chosen: "claude".to_owned(),
                cards: vec![ProviderCard {
                    id: agent.id.clone(),
                    name: agent.name.clone(),
                    note: agent.data_note().to_owned(),
                    // None is said of a sign-in of the app's own before there is one.
                    sign_in_note: String::new(),
                    status: CardStatus::Downloading,
                    status_text: "Downloading 112 of 244 MB".to_owned(),
                    detail_text: None,
                    progress: Some(0.5),
                    link: None,
                    link_text: None,
                    offers: vec![Offer::of_another(
                        Action::CallOff,
                        "Cancel",
                        Some(&ChatCommand::CancelInstall),
                    )],
                    models: Vec::new(),
                    efforts: Vec::new(),
                    offered_models: Vec::new(),
                    default_model_id: None,
                    offered_efforts: Vec::new(),
                }],
                words: PageWords::default(),
            }),
            ChatEvent::Failed(limit),
            ChatEvent::trouble(&signed_out, |_| String::new()),
        ],
    );
}
