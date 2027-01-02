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
use crate::providers::{AgentEntry, builtin_agents};
use crate::service::ChatEvent;

/// Claude's agent as the app's list has it: what a card tells of it is what the program
/// tells.
static AGENT: LazyLock<AgentEntry> =
    LazyLock::new(|| builtin_agents().unwrap_or_default().remove(0));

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
        is_found: false,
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
        (
            "ready",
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
        (
            "found_ready",
            card(&About {
                is_found: true,
                account: Some(&ready),
                ..claude()
            }),
        ),
        (
            "found_sign_in",
            card(&About {
                is_found: true,
                account: Some(&signed_out),
                ..claude()
            }),
        ),
        (
            "found_failed",
            card(&About {
                is_found: true,
                account: Some(&silent),
                ..claude()
            }),
        ),
        (
            "found_download_failed",
            card(&About {
                is_found: true,
                account: Some(&silent),
                failed: Some(&download),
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
            // A ready card signed in with the app's own account offers a sign-out too, and
            // one of a program that is not the app's and is not ready the app's own.
            let most = match *name {
                "ready"
                | "found_ready"
                | "found_sign_in"
                | "found_failed"
                | "found_download_failed" => 2,
                _ => 1,
            };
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
            (
                "found_download_failed",
                Failed,
                "The download did not finish; check your connection.",
                "Try again"
            ),
            (
                "found_failed",
                Failed,
                "Claude Code does not answer.",
                "Try again"
            ),
            ("found_ready", Ready, "Ready", "Look again"),
            ("found_sign_in", SignIn, signed_out, "Sign in"),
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
    // Where the program is not the app's, the app's own is offered beside whatever else.
    let beside = |name: &str| {
        let offers = &examples[name].offers;
        let offers = offers
            .iter()
            .map(|offer| (offer.label.as_str(), offer.is_advised));
        offers.collect::<Vec<_>>()
    };
    assert_eq!(
        beside("found_sign_in"),
        [("Sign in", true), ("Install", false)]
    );
    assert_eq!(
        beside("found_failed"),
        [("Try again", false), ("Install", true)]
    );
    assert_eq!(
        beside("found_download_failed"),
        [("Try again", true), ("Look again", false)]
    );
    assert_eq!(
        beside("found_ready"),
        [("Look again", false), ("Sign out", false)]
    );
    // It is said, and of no other.
    for (name, card) in &examples {
        assert_eq!(
            card.origin_text.is_some(),
            name.starts_with("found"),
            "{name}"
        );
    }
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
        "providers.json: make it again with `COACH_WRITE_GOLDEN=1 cargo test -p coach-chat --lib` \
         and look at the difference"
    );
}

/// Where the app keeps the sign-in, "Sign out" is offered and the note of it shown while somebody
/// is signed in, and neither otherwise. A sign-in that the app does not keep is only told of.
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
    let another = card(&About {
        account: Some(&signed_out),
        sign_in_note: "Kept elsewhere.",
        keeps_sign_in: false,
        ..claude()
    });
    assert!(!has_sign_out(&another));
    assert_eq!(another.sign_in_note, "Kept elsewhere.");
}

/// Every state the card of a found program can have, by all that it is made from: each says
/// something, and each leaves the rider something to press but where it is being looked for, which
/// ends by itself. Where the program is not ready and nothing runs, one of it is an installation
/// of the app's own, if there is one for this computer.
#[test]
fn no_state_of_a_found_program_is_a_dead_end() {
    let says = |kind, words: &str| Status::Unavailable(Failure::new(kind, words));
    let accounts = [
        None,
        Some(Status::Ready {
            version: "1.0".to_owned(),
        }),
        Some(Status::Unavailable(Failure::not_logged_in())),
        Some(says(FailureKind::NotLoggedIn, sign_in::FAILED[1])),
        Some(says(FailureKind::NotInstalled, "It is not there.")),
        Some(says(FailureKind::Stalled, "It does not answer.")),
        Some(says(FailureKind::Stopped, "It cannot be started.")),
    ];
    let unfit = Failure::new(FailureKind::NotIsolated, "It failed a safety check.");
    let no_download = failed_install(InstallErrorKind::NotOffered, "It did not finish.");
    let no_start = failed_install(InstallErrorKind::DoesNotRun, "It does not run here.");
    let steps = [
        None,
        Some(Step::Downloading { done: 0, total: 1 }),
        Some(Step::Checking),
    ];
    for account in &accounts {
        for failed in [None, Some(&no_download), Some(&no_start)] {
            for unfit in [None, Some(&unfit)] {
                for installing in steps {
                    for is_signing_in in [false, true] {
                        for download in [None, Some(244_064_373)] {
                            let card = card(&About {
                                is_found: true,
                                account: account.as_ref(),
                                failed,
                                unfit,
                                installing,
                                is_signing_in,
                                download,
                                ..claude()
                            });
                            let seen = format!("{account:?} {failed:?} {unfit:?} {card:#?}");
                            assert!(!card.status_text.is_empty(), "{seen}");
                            assert!(card.origin_text.is_some(), "{seen}");
                            let is_looked_for = card.status == CardStatus::Checking;
                            assert!(is_looked_for || !card.offers.is_empty(), "{seen}");
                            let is_still = installing.is_none() && !is_signing_in && !is_looked_for;
                            let has_install = card.offers.iter().any(|offer| {
                                let command = format!("{:?}", offer.command);
                                command.to_lowercase().contains("install")
                            });
                            // One that the app fetched and that does not run here is not
                            // fetched again at once.
                            if is_still
                                && card.status != CardStatus::Ready
                                && card.status != CardStatus::DoesNotRun
                                && download.is_some()
                            {
                                assert!(has_install, "{seen}");
                            }
                        }
                    }
                }
            }
        }
    }
}
