//! A provider as the rider reads it: one card, with every word of it made here.
//!
//! [`card`] is a plain function of what is known of a provider, so every status has its
//! words in one place. No card holds a raw error, a path or an address with a query.

use coach_app_core::command::Command;
use coach_app_core::offer::{Action, Offer};
use coach_core::model::settings::{Setting, SettingKind, SettingValue};
use serde::{Deserialize, Serialize};

use crate::acp::sign_in;
use crate::backend::{Choosable, Failure, FailureKind, Offers, Status};
use crate::install::{InstallError, InstallErrorKind};
use crate::service::ChatCommand;

/// Where a provider stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStatus {
    /// It is being looked for, asked how it stands, or its download checked.
    Checking,
    /// Its program is not on this computer.
    NotInstalled,
    /// The app is fetching it: see `progress`.
    Downloading,
    /// The app fetched it and it does not start here.
    DoesNotRun,
    /// It is there and nobody is signed in.
    SignIn,
    /// The rider is signing in, in his browser.
    SigningIn,
    /// It can be talked to.
    Ready,
    /// Something went wrong: `status_text` says what.
    Failed,
}

/// A provider in the rider's words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderCard {
    /// What the commands name it by.
    pub id: String,
    /// What the rider knows it by.
    pub name: String,
    /// Where his data goes.
    pub note: String,
    /// Whose sign-in it is; empty if there is nothing to say of that.
    pub sign_in_note: String,
    /// Where it stands.
    pub status: CardStatus,
    /// That in a sentence.
    pub status_text: String,
    /// Its version, in a quiet line; none if that is not known.
    pub detail_text: Option<String>,
    /// That its program is not the app's own, in a quiet line; none if it is, or if there
    /// is none.
    pub origin_text: Option<String>,
    /// How much of the download is here, from 0 to 1; none unless it is downloading.
    pub progress: Option<f64>,
    /// Where he gets it himself; none unless that is of use now.
    pub link: Option<String>,
    /// What the link is called.
    pub link_text: Option<String>,
    /// What fits now, if anything: the one thing, and beside it the installation of the
    /// app's own where a program that is not the app's is not ready. The commands are the
    /// chat's.
    pub offers: Vec<Offer>,
    /// The models to choose from; empty if there is no choice. The commands are the app's.
    pub models: Vec<Offer>,
    /// The efforts to choose from, as the models.
    pub efforts: Vec<Offer>,
    /// The models its last session offered, by the agent's own names; empty if that is not
    /// known. A page of settings may offer these and "Default".
    pub offered_models: Vec<Choosable>,
    /// The identifier, among `offered_models`, of what "Default" stands for.
    pub default_model_id: Option<String>,
    /// The efforts, as the models.
    pub offered_efforts: Vec<Choosable>,
}

/// The words of the page on which the rider chooses his coach.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageWords {
    /// The heading of the chosen coach, and what the choice is called.
    pub coach: String,
    /// The heading of what the rider lets it do.
    pub may: String,
    /// What the choice of a model is called.
    pub model: String,
    /// What the choice of an effort is called.
    pub effort: String,
}

impl Default for PageWords {
    fn default() -> Self {
        Self {
            coach: "Coach".to_owned(),
            may: "What it may do".to_owned(),
            model: "Model".to_owned(),
            effort: "Effort".to_owned(),
        }
    }
}

/// The providers there are, and which one the rider has chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderCards {
    /// The chosen one's id: the card to draw.
    pub chosen: String,
    /// One for each, in the order of a list.
    pub cards: Vec<ProviderCard>,
    /// The words of the page they are chosen on.
    pub words: PageWords,
}

/// What an installation that runs is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Downloading { done: u64, total: u64 },
    Checking,
}

/// Everything a card is made from.
pub(crate) struct About<'a> {
    pub(crate) id: &'a str,
    pub(crate) name: &'a str,
    pub(crate) note: &'a str,
    pub(crate) sign_in_note: &'a str,
    /// Whether the app keeps the sign-in: then the note holds only while somebody is signed
    /// in, and he can be signed out.
    pub(crate) keeps_sign_in: bool,
    pub(crate) link: &'a str,
    /// What the app would download; none if it cannot fetch it.
    pub(crate) download: Option<u64>,
    /// Whether its program is there; none if nobody has looked.
    pub(crate) is_present: Option<bool>,
    /// Whether its program is one found on this computer, not the app's own copy.
    pub(crate) is_found: bool,
    /// Whether the app's copy of it is there and does not run.
    pub(crate) is_broken: bool,
    /// The version its program said when it was looked for.
    pub(crate) version: Option<&'a str>,
    /// What it last said of itself.
    pub(crate) account: Option<&'a Status>,
    /// Why its last turns failed its checks.
    pub(crate) unfit: Option<&'a Failure>,
    /// What its last session offered.
    pub(crate) offers: &'a Offers,
    /// The installation of this one that runs.
    pub(crate) installing: Option<Step>,
    /// Whether another one is being installed.
    pub(crate) is_other_installing: bool,
    /// Why the last installation of it did not work.
    pub(crate) failed: Option<&'a InstallError>,
    pub(crate) is_signing_in: bool,
    /// The settings of its model and effort, and what they are; none if it has no choice.
    pub(crate) choices: Option<[(&'a Setting<String>, String); 2]>,
}

/// Bytes in whole megabytes, as the download is told.
pub(crate) fn megabytes(bytes: u64) -> u64 {
    bytes.saturating_add(500_000) / 1_000_000
}

/// "2.1.357" of "2.1.357 (Claude Code)".
fn version_line(version: &str) -> Option<String> {
    let number = version
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    Some(format!("Version {number}"))
}

fn offer(action: Action, label: &str, command: ChatCommand) -> Offer {
    Offer {
        is_advised: matches!(action, Action::Install | Action::SignIn),
        ..Offer::of_another(action, label, Some(&command))
    }
}

/// The models to choose from: where the agent has said which it offers, those, by its names and
/// in its order, after the one that asks for none; until then the setting's own.
fn models(chosen: &(&Setting<String>, String), offers: &Offers) -> Vec<Offer> {
    let default_name = offers.default_name.as_deref();
    let mut named = choices(chosen, default_name);
    if offers.models.is_empty() {
        return named;
    }
    let (setting, chosen) = chosen;
    let offered = offers.models.iter().map(|model| {
        let set = Command::SetSetting {
            key: setting.spec.key.to_owned(),
            value: SettingValue::Text(model.id.clone()),
        };
        Offer {
            is_chosen: model.id == *chosen,
            ..Offer::of_another(Action::Choose, &model.name, Some(&set))
        }
    });
    let offered: Vec<Offer> = offered.collect();
    let is_offered = chosen.is_empty() || offered.iter().any(|offer| offer.is_chosen);
    // One he chose elsewhere and that is not offered stays to be seen.
    // The first of the setting's is the one that asks for none.
    let mut place = 0;
    named.retain(|offer| {
        place += 1;
        place == 1 || (!is_offered && offer.is_chosen)
    });
    named.extend(offered);
    named
}

/// The values to choose from. `default_name` is what the agent says it uses when none is asked,
/// which is said of the value that asks for none.
fn choices(
    (setting, chosen): &(&Setting<String>, String),
    default_name: Option<&str>,
) -> Vec<Offer> {
    let SettingKind::Choice { options, .. } = setting.spec.kind else {
        return Vec::new();
    };
    options
        .iter()
        .map(|option| {
            let set = Command::SetSetting {
                key: setting.spec.key.to_owned(),
                value: SettingValue::Text(option.value.to_owned()),
            };
            Offer {
                is_chosen: option.value == chosen,
                ..match default_name.filter(|_| option.value.is_empty()) {
                    Some(name) => {
                        let label = format!("{} ({name})", option.label);
                        Offer::of_another(Action::Choose, &label, Some(&set))
                    }
                    None => Offer::of_another(Action::Choose, option.label, Some(&set)),
                }
            }
        })
        .collect()
}

/// Where it stands, what is said of it, and what fits.
struct Stands {
    status: CardStatus,
    text: String,
    offer: Option<Offer>,
    progress: Option<f64>,
    has_link: bool,
}

fn stands(status: CardStatus, text: impl Into<String>) -> Stands {
    Stands {
        status,
        text: text.into(),
        offer: None,
        progress: None,
        has_link: false,
    }
}

fn cancel_install() -> Option<Offer> {
    Some(offer(Action::CallOff, "Cancel", ChatCommand::CancelInstall))
}

fn look_again() -> Option<Offer> {
    Some(offer(
        Action::TryAgain,
        "Look again",
        ChatCommand::CheckStatus,
    ))
}

fn install(about: &About<'_>) -> Offer {
    let command = ChatCommand::Install {
        id: about.id.to_owned(),
    };
    let mut install = offer(Action::Install, "Install", command);
    if about.is_other_installing {
        install.refused_text = Some("Another coach is being installed.".to_owned());
        install.is_advised = false;
    }
    install
}

fn not_installed(about: &About<'_>) -> Stands {
    let name = about.name;
    if let Some(error) = about.failed {
        let is_hopeless = error.kind == InstallErrorKind::DoesNotRun;
        let status = if is_hopeless {
            CardStatus::DoesNotRun
        } else {
            CardStatus::Failed
        };
        let mut again = install(about);
        again.action = Action::TryAgain;
        again.label = "Try again".to_owned();
        return Stands {
            offer: if is_hopeless {
                look_again()
            } else {
                Some(again)
            },
            has_link: true,
            ..stands(status, error.message.clone())
        };
    }
    match about.download {
        Some(bytes) => Stands {
            offer: Some(install(about)),
            ..stands(
                CardStatus::NotInstalled,
                format!(
                    "{name} is not installed; the download is {} MB.",
                    megabytes(bytes)
                ),
            )
        },
        None => Stands {
            offer: look_again(),
            has_link: true,
            ..stands(
                CardStatus::NotInstalled,
                format!("{name} is not installed."),
            )
        },
    }
}

/// The app's copy is there and does not run: installing it again is the cure.
fn broken(about: &About<'_>) -> Stands {
    // Why the last installation did not work says more.
    if about.failed.is_some() {
        return not_installed(about);
    }
    let name = about.name;
    match about.download {
        Some(_) => Stands {
            offer: Some(install(about)),
            ..stands(
                CardStatus::DoesNotRun,
                format!("{name} cannot be started. Install it again."),
            )
        },
        None => Stands {
            offer: look_again(),
            has_link: true,
            ..stands(CardStatus::DoesNotRun, format!("{name} cannot be started."))
        },
    }
}

fn where_it_stands(about: &About<'_>) -> Stands {
    let name = about.name;
    match about.installing {
        Some(Step::Downloading { done, total }) => {
            let (done, total) = (megabytes(done.min(total)), megabytes(total));
            let progress = (total > 0).then(|| done as f64 / total as f64);
            return Stands {
                offer: cancel_install(),
                progress,
                ..stands(
                    CardStatus::Downloading,
                    format!("Downloading {done} of {total} MB"),
                )
            };
        }
        Some(Step::Checking) => {
            return Stands {
                offer: cancel_install(),
                ..stands(CardStatus::Checking, "Checking the download.")
            };
        }
        None => {}
    }
    if about.is_signing_in {
        return Stands {
            offer: Some(offer(Action::CallOff, "Cancel", ChatCommand::CancelSignIn)),
            ..stands(CardStatus::SigningIn, "Waiting for the browser.")
        };
    }
    let is_gone = about.is_present == Some(false)
        || matches!(about.account, Some(Status::Unavailable(failure))
            if failure.kind == FailureKind::NotInstalled);
    if is_gone {
        return not_installed(about);
    }
    if about.is_broken {
        return broken(about);
    }
    // Its own could not be installed, which a found program is no cure of.
    let is_ready = matches!(about.account, Some(Status::Ready { .. })) && about.unfit.is_none();
    if about.is_found && about.failed.is_some() && !is_ready {
        return not_installed(about);
    }
    match about.account {
        None => stands(CardStatus::Checking, format!("Looking for {name}.")),
        Some(Status::Ready { .. }) => match about.unfit {
            None => Stands {
                offer: look_again(),
                ..stands(CardStatus::Ready, "Ready")
            },
            Some(failure) => failed(failure),
        },
        Some(Status::Unavailable(failure)) if failure.kind == FailureKind::NotLoggedIn => Stands {
            offer: Some(offer(
                Action::SignIn,
                if sign_in::FAILED.contains(&failure.message.as_str()) {
                    "Try again"
                } else {
                    "Sign in"
                },
                ChatCommand::SignIn,
            )),
            ..stands(CardStatus::SignIn, failure.message.clone())
        },
        Some(Status::Unavailable(failure)) => failed(failure),
    }
}

/// Something is wrong with it: what, and that it can be looked at again.
fn failed(failure: &Failure) -> Stands {
    Stands {
        offer: Some(offer(
            Action::TryAgain,
            "Try again",
            ChatCommand::CheckStatus,
        )),
        ..stands(CardStatus::Failed, failure.message.clone())
    }
}

/// The card of a provider.
pub(crate) fn card(about: &About<'_>) -> ProviderCard {
    let stands = where_it_stands(about);
    // With its program there to say so: not while it is installed, signed in to or broken.
    let is_signed_in = matches!(about.account, Some(Status::Ready { .. }))
        && matches!(stands.status, CardStatus::Ready | CardStatus::Failed);
    // A card that says something is wrong offers the cures of that, and nothing else.
    let is_ready = stands.status == CardStatus::Ready;
    let sign_out = (about.keeps_sign_in && is_signed_in && is_ready)
        .then(|| offer(Action::SignOut, "Sign out", ChatCommand::SignOut));
    let version = match about.account {
        Some(Status::Ready { version }) => Some(version.as_str()),
        _ => about.version,
    };
    // Whatever keeps a program that is not the app's from being ready, the app's own is a
    // way out of it: not while it is only looked at, which passes.
    let own = (about.is_found
        && about.failed.is_none()
        && about.download.is_some()
        && matches!(stands.status, CardStatus::SignIn | CardStatus::Failed))
    .then(|| {
        let mut own = install(about);
        // One thing is advised.
        own.is_advised &= !stands.offer.as_ref().is_some_and(|offer| offer.is_advised);
        own
    });
    // Nor does a download that failed take away what it could do before: looking again
    // forgets the failure.
    let back = (about.is_found && about.failed.is_some() && stands.status == CardStatus::Failed)
        .then(look_again)
        .flatten();
    let [models, efforts] = match &about.choices {
        Some([model, effort]) => [models(model, about.offers), choices(effort, None)],
        None => [Vec::new(), Vec::new()],
    };
    ProviderCard {
        id: about.id.to_owned(),
        name: about.name.to_owned(),
        note: about.note.to_owned(),
        sign_in_note: if about.keeps_sign_in && !is_signed_in {
            String::new()
        } else {
            about.sign_in_note.to_owned()
        },
        status: stands.status,
        status_text: stands.text,
        detail_text: (about.installing.is_none() && about.is_present != Some(false))
            .then(|| version.and_then(version_line))
            .flatten(),
        origin_text: (about.is_found && about.is_present == Some(true))
            .then(|| "Found on this computer, not installed by Coach.".to_owned()),
        progress: stands.progress,
        link: stands.has_link.then(|| about.link.to_owned()),
        link_text: stands.has_link.then(|| "How to install it".to_owned()),
        offers: stands
            .offer
            .into_iter()
            .chain(own)
            .chain(back)
            .chain(sign_out)
            .collect(),
        models,
        efforts,
        offered_models: about.offers.models.clone(),
        default_model_id: about.offers.default_model.clone(),
        offered_efforts: about.offers.efforts.clone(),
    }
}

#[cfg(test)]
mod tests;
