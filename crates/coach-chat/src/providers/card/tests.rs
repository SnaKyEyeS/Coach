//! Every status of a card, with its words. The examples are written to
//! `tests/golden/providers.json`, which the interface's fixtures are copied from; make them
//! again with `COACH_WRITE_GOLDEN=1 cargo test -p coach-chat`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::LazyLock;

use coach_core::model::settings::{COACH_EFFORT, COACH_MODEL};
use serde_json::Value;

use super::*;
use crate::backend::Offers;

static NONE: Offers = Offers {
    models: Vec::new(),
    default_model: None,
    default_name: None,
    efforts: Vec::new(),
    notes: Vec::new(),
};
use crate::backend::Failure;
use crate::providers::{AgentEntry, ClaudeCode, Provider as _, builtin_agents};
use crate::service::ChatEvent;

/// Claude's agent as the app's list has it: what a card tells of it is what the program
/// tells.
static AGENT: LazyLock<AgentEntry> =
    LazyLock::new(|| builtin_agents().unwrap_or_default().remove(0));
/// The rider's own Claude Code, which the app neither installs nor keeps a sign-in for.
static OWN: LazyLock<ClaudeCode> = LazyLock::new(|| ClaudeCode::new(AGENT.clone(), "/coach"));

fn claude<'a>() -> About<'a> {
    About {
        id: &AGENT.id,
        name: &AGENT.name,
        note: AGENT.data_note(),
        sign_in_note: AGENT.sign_in_note(),
        link: AGENT.install_link(),
        download: Some(244_064_373),
        is_present: Some(true),
        is_broken: false,
        keeps_sign_in: true,
        version: Some("2.1.357"),
        account: None,
        unfit: None,
        offers: &NONE,
        installing: None,
        is_other_installing: false,
        failed: None,
        is_signing_in: false,
        choices: Some([
            (&COACH_MODEL, "sonnet".to_owned()),
            (&COACH_EFFORT, "medium".to_owned()),
        ]),
    }
}

fn failed_install(kind: InstallErrorKind, message: &str) -> InstallError {
    InstallError {
        kind,
        message: message.to_owned(),
        link: "https://example.invalid/release".to_owned(),
    }
}

fn examples() -> BTreeMap<&'static str, ProviderCard> {
    let ready = Status::Ready {
        version: "2.1.357 (Claude Code)".to_owned(),
    };
    let signed_out = Status::Unavailable(Failure::not_logged_in());
    let sign_in_failed = Status::Unavailable(Failure::new(
        FailureKind::NotLoggedIn,
        "Signing in did not work.",
    ));
    let silent = Status::Unavailable(Failure::new(
        FailureKind::Stalled,
        "Claude Code does not answer.",
    ));
    let download = failed_install(
        InstallErrorKind::Download,
        "The download did not finish; check your connection.",
    );
    let unfit = failed_install(
        InstallErrorKind::DoesNotRun,
        "Claude Code does not run on this computer.",
    );
    let absent = || About {
        is_present: Some(false),
        version: None,
        ..claude()
    };
    let downloading = Step::Downloading {
        done: 112_200_000,
        total: 244_064_373,
    };
    [
        (
            "looking",
            card(&About {
                is_present: None,
                version: None,
                ..claude()
            }),
        ),
        ("not_installed", card(&absent())),
        (
            "not_installed_by_hand",
            card(&About {
                download: None,
                ..absent()
            }),
        ),
        (
            "not_installed_other_installing",
            card(&About {
                is_other_installing: true,
                ..absent()
            }),
        ),
        (
            "downloading",
            card(&About {
                installing: Some(downloading),
                ..absent()
            }),
        ),
        (
            "checking_download",
            card(&About {
                installing: Some(Step::Checking),
                ..absent()
            }),
        ),
        (
            "does_not_run",
            card(&About {
                failed: Some(&unfit),
                ..absent()
            }),
        ),
        (
            "failed_download",
            card(&About {
                failed: Some(&download),
                ..absent()
            }),
        ),
        (
            "sign_in",
            card(&About {
                account: Some(&signed_out),
                ..claude()
            }),
        ),
        (
            "sign_in_did_not_work",
            card(&About {
                account: Some(&sign_in_failed),
                ..claude()
            }),
        ),
        (
            "signing_in",
            card(&About {
                account: Some(&signed_out),
                is_signing_in: true,
                ..claude()
            }),
        ),
        // The rider's own Claude Code.
        (
            "ready",
            card(&About {
                account: Some(&ready),
                sign_in_note: OWN.sign_in_note(),
                keeps_sign_in: false,
                link: OWN.link(),
                download: None,
                ..claude()
            }),
        ),
        (
            "ready_signed_in",
            card(&About {
                account: Some(&ready),
                ..claude()
            }),
        ),
        (
            "failed",
            card(&About {
                account: Some(&silent),
                ..claude()
            }),
        ),
    ]
    .into()
}

#[test]
fn every_status_has_its_words_and_its_one_action() {
    let examples = examples();
    let told: Vec<(&str, CardStatus, &str, &str)> = examples
        .iter()
        .map(|(name, card)| {
            // A ready card signed in with the app's own account offers a sign-out too.
            let most = if *name == "ready_signed_in" { 2 } else { 1 };
            assert!(card.offers.len() <= most, "{name}");
            let label = card.offers.first().map_or("", |offer| offer.label.as_str());
            (*name, card.status, card.status_text.as_str(), label)
        })
        .collect();
    use CardStatus::{
        Checking, DoesNotRun, Downloading, Failed, NotInstalled, Ready, SignIn, SigningIn,
    };
    let signed_out = "Not signed in to Claude.";
    let absent = "Claude Code is not installed; the download is 244 MB.";
    assert_eq!(
        told,
        [
            (
                "checking_download",
                Checking,
                "Checking the download.",
                "Cancel"
            ),
            (
                "does_not_run",
                DoesNotRun,
                "Claude Code does not run on this computer.",
                "Look again"
            ),
            (
                "downloading",
                Downloading,
                "Downloading 112 of 244 MB",
                "Cancel"
            ),
            (
                "failed",
                Failed,
                "Claude Code does not answer.",
                "Try again"
            ),
            (
                "failed_download",
                Failed,
                "The download did not finish; check your connection.",
                "Try again"
            ),
            ("looking", Checking, "Looking for Claude Code.", ""),
            ("not_installed", NotInstalled, absent, "Install"),
            (
                "not_installed_by_hand",
                NotInstalled,
                "Claude Code is not installed.",
                "Look again"
            ),
            (
                "not_installed_other_installing",
                NotInstalled,
                absent,
                "Install"
            ),
            ("ready", Ready, "Ready", "Look again"),
            ("ready_signed_in", Ready, "Ready", "Look again"),
            ("sign_in", SignIn, signed_out, "Sign in"),
            (
                "sign_in_did_not_work",
                SignIn,
                "Signing in did not work.",
                "Try again"
            ),
            (
                "signing_in",
                SigningIn,
                "Waiting for the browser.",
                "Cancel"
            ),
        ]
    );
    let other = &examples["not_installed_other_installing"].offers[0];
    assert_eq!(
        other.refused_text.as_deref(),
        Some("Another coach is being installed.")
    );
    let progress = examples["downloading"].progress.unwrap_or_default();
    assert!((progress - 112.0 / 244.0).abs() < 1e-9);
    assert_eq!(
        examples["ready"].detail_text.as_deref(),
        Some("Version 2.1.357")
    );
}

/// Every text of a value.
fn texts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(all) => all.iter().for_each(|one| texts(one, found)),
        Value::Object(fields) => fields.values().for_each(|one| texts(one, found)),
        _ => {}
    }
}

#[test]
fn no_card_holds_a_raw_error_a_path_or_a_query() {
    let mut found = Vec::new();
    for card in examples().values() {
        texts(&serde_json::to_value(card).unwrap(), &mut found);
    }
    for text in found {
        for not in [
            "/home/", "/Users/", "~/", "?", "Error", "error:", "os error",
        ] {
            assert!(!text.contains(not), "{not} in {text}");
        }
    }
}

#[test]
fn the_examples_are_the_golden_ones() {
    let events: BTreeMap<&str, Value> = examples()
        .into_iter()
        .map(|(name, card)| {
            let event = ChatEvent::Providers(ProviderCards {
                chosen: card.id.clone(),
                cards: vec![card],
                words: PageWords::default(),
            });
            let mut event = serde_json::to_value(event).unwrap();
            event.sort_all_objects();
            (name, event)
        })
        .collect();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/providers.json");
    let written = serde_json::to_string_pretty(&events).unwrap() + "\n";
    if std::env::var_os("COACH_WRITE_GOLDEN").is_some() {
        std::fs::write(&path, &written).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        kept, written,
        "providers.json: make it again and look at the difference"
    );
}

/// Where the app keeps the sign-in, "Sign out" is offered and the note of it shown while somebody
/// is signed in, and neither otherwise. A sign-in of the rider's own program is only told of.
#[test]
fn an_app_s_own_sign_in_can_be_signed_out_of_while_it_holds() {
    let kept = || About {
        sign_in_note: "Kept here.",
        ..claude()
    };
    let ready = Status::Ready {
        version: "2.1.357".to_owned(),
    };
    let signed_out = Status::Unavailable(Failure::not_logged_in());
    let has_sign_out = |card: &ProviderCard| {
        card.offers
            .iter()
            .any(|offer| offer.action == Action::SignOut)
    };
    let signed_in = card(&About {
        account: Some(&ready),
        ..kept()
    });
    assert!(has_sign_out(&signed_in), "{:?}", signed_in.offers);
    assert_eq!(signed_in.sign_in_note, "Kept here.");
    for other in [
        card(&kept()),
        card(&About {
            account: Some(&signed_out),
            ..kept()
        }),
        card(&About {
            account: Some(&ready),
            is_signing_in: true,
            ..kept()
        }),
    ] {
        assert!(!has_sign_out(&other), "{:?}", other.offers);
        assert_eq!(other.sign_in_note, "");
    }
    let riders = card(&About {
        account: Some(&signed_out),
        sign_in_note: OWN.sign_in_note(),
        keeps_sign_in: false,
        ..claude()
    });
    assert!(!has_sign_out(&riders));
    assert!(!riders.sign_in_note.is_empty());
}
