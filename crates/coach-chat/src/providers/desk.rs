//! What is known of each provider, held apart from the chat: a chat that is started again
//! finds the cards as they were, and an installation goes on.
//!
//! The desk owns the installations: one at a time, followed to its end whoever listens.
//! Accounts and sign-ins are the chat's, which asks the backends and notes here what they
//! said. Every change is told to [`subscribe`](Desk::subscribe).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use coach_core::model::settings::Setting;
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::card::{About, PageWords, ProviderCards, Step, card, megabytes};
use super::reach::{Presence, Provider};
use crate::backend::{Failure, FailureKind, Offers, Status};
use crate::install::{InstallError, InstallEvent};

/// The least time between two tellings of a download's progress, as fast as the ride tells
/// its figures.
const PROGRESS: Duration = Duration::from_millis(200);

/// What is known of one provider.
#[derive(Default)]
struct One {
    /// None until somebody has looked.
    presence: Option<Presence>,
    /// What it last said of itself.
    account: Option<Status>,
    /// Why the last installation did not work.
    failed: Option<InstallError>,
    /// Why its last turns failed its checks, though it says that it is ready.
    unfit: Option<Failure>,
    /// What its last session offers to be chosen.
    offers: Offers,
}

impl One {
    /// What was said of a program that is gone or is another.
    fn forget_program(&mut self) {
        self.account = None;
        self.unfit = None;
        self.offers = Offers::default();
    }
}

struct Installing {
    id: String,
    step: Step,
    cancel: CancellationToken,
}

#[derive(Default)]
struct Known {
    each: BTreeMap<String, One>,
    installing: Option<Installing>,
    signing_in: Option<String>,
    /// A client has asked for the cards: from then on every change is its to hear.
    is_listed: bool,
    /// The provider whose backend answers: the last that was ready, or the first chosen.
    answering: Option<String>,
    is_tidying: bool,
    is_stopped: bool,
}

struct Inner {
    providers: Vec<Arc<dyn Provider>>,
    known: Mutex<Known>,
    changed: watch::Sender<u64>,
    tidied: watch::Sender<bool>,
}

/// The providers there are and what is known of them. Clones are the same.
#[derive(Clone)]
pub struct Desk(Arc<Inner>);

impl Desk {
    /// The first of `providers` is the one for a rider who has chosen none of them.
    #[must_use]
    pub fn new(providers: Vec<Arc<dyn Provider>>) -> Self {
        Self(Arc::new(Inner {
            providers,
            known: Mutex::default(),
            changed: watch::Sender::new(0),
            tidied: watch::Sender::new(false),
        }))
    }

    /// Cancels what is being installed and ends every program that is being asked something.
    /// Blocks until none is left: a program in a group of its own would outlive the host.
    pub fn stop(&self) {
        {
            let mut known = self.known();
            known.is_stopped = true;
            if let Some(installing) = &known.installing {
                installing.cancel.cancel();
            }
        }
        for provider in &self.0.providers {
            provider.stop();
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self) {
        self.0.changed.send_modify(|count| *count += 1);
    }

    pub(crate) fn subscribe(&self) -> watch::Receiver<u64> {
        self.0.changed.subscribe()
    }

    pub(crate) fn provider(&self, id: &str) -> Option<&Arc<dyn Provider>> {
        self.0.providers.iter().find(|provider| provider.id() == id)
    }

    /// `wanted` if there is such a provider, else the first.
    pub(crate) fn or_first(&self, wanted: &str) -> String {
        let found = self.provider(wanted).or_else(|| self.0.providers.first());
        found.map_or_else(String::new, |provider| provider.id().to_owned())
    }

    /// Removes, once and beside whoever asks, what installations of a stopped host left.
    /// None begins before that is done. Called inside a runtime.
    pub(crate) fn tidy_once(&self) {
        if std::mem::replace(&mut self.known().is_tidying, true) {
            return;
        }
        let desk = self.clone();
        spawn_blocking(move || {
            for provider in &desk.0.providers {
                provider.tidy();
            }
            desk.0.tidied.send_replace(true);
        });
    }

    /// Looks for a provider's program and waits for what is found.
    pub(crate) async fn look_now(&self, id: &str) {
        let Some(provider) = self.provider(id).map(Arc::clone) else {
            return;
        };
        if let Ok(found) = spawn_blocking(move || provider.look()).await {
            self.found(id, found);
        }
    }

    fn found(&self, id: &str, found: Presence) {
        {
            let mut known = self.known();
            let one = known.each.entry(id.to_owned()).or_default();
            match &found {
                // What it said of itself is of a program that is gone.
                Presence::Missing => one.forget_program(),
                // As is what was said of one that no longer runs.
                Presence::Broken { .. } => one.forget_program(),
                Presence::Present {
                    program, is_found, ..
                } => {
                    // Why the app's own could not be installed is said of a found one.
                    if !is_found {
                        one.failed = None;
                    }
                    let is_other = match &one.presence {
                        Some(Presence::Present {
                            program: before, ..
                        }) => before != program,
                        // What was said while there was none, that it is not installed,
                        // is not of this one.
                        Some(Presence::Missing | Presence::Broken { .. }) => true,
                        None => false,
                    };
                    if is_other {
                        one.forget_program();
                    }
                }
            }
            if one.presence.as_ref() == Some(&found) {
                return;
            }
            one.presence = Some(found);
        }
        self.changed();
    }

    /// Forgets all that a provider said of itself: it was said by a program that the chat
    /// has left since.
    pub(crate) fn forget_said(&self, id: &str) {
        if let Some(one) = self.known().each.get_mut(id) {
            one.forget_program();
        }
    }

    pub(crate) fn presence(&self, id: &str) -> Option<Presence> {
        self.known().each.get(id)?.presence.clone()
    }

    pub(crate) fn account(&self, id: &str) -> Option<Status> {
        self.known().each.get(id)?.account.clone()
    }

    /// Notes what a provider's backend said of itself.
    pub(crate) fn said(&self, id: &str, status: &Status) {
        {
            let mut known = self.known();
            let one = known.each.entry(id.to_owned()).or_default();
            let is_there = match status {
                Status::Ready { .. } => true,
                Status::Unavailable(failure) => match failure.kind {
                    FailureKind::NotInstalled => false,
                    FailureKind::NotLoggedIn => true,
                    // It says nothing of where the program is.
                    _ => !matches!(one.presence, Some(Presence::Missing)),
                },
            };
            let is_ready = matches!(status, Status::Ready { .. });
            match (&one.presence, is_there) {
                (Some(Presence::Present { .. }), true) => {}
                // Only one that answers shows that a broken copy runs after all.
                (Some(Presence::Broken { .. }), true) if !is_ready => {}
                (_, true) => {
                    one.failed = None;
                    one.presence = Some(Presence::Present {
                        program: None,
                        version: None,
                        is_found: false,
                    });
                }
                (_, false) => one.presence = Some(Presence::Missing),
            }
            one.account = Some(status.clone());
        }
        self.changed();
    }

    /// Forgets that an installation or a check failed, as the rider looks again.
    pub(crate) fn forget_failure(&self, id: &str) {
        if let Some(one) = self.known().each.get_mut(id) {
            one.failed = None;
            one.unfit = None;
        }
        self.changed();
    }

    /// Notes that a provider fails its checks, or that it no longer does.
    pub(crate) fn set_unfit(&self, id: &str, why: Option<Failure>) {
        {
            let mut known = self.known();
            let one = known.each.entry(id.to_owned()).or_default();
            if one.unfit == why {
                return;
            }
            one.unfit = why;
        }
        self.changed();
    }

    /// Notes what a provider's session offers to be chosen.
    pub(crate) fn set_offers(&self, id: &str, mut offers: Offers) {
        {
            let mut known = self.known();
            let one = known.each.entry(id.to_owned()).or_default();
            // A session that was taken up does not say what the agent uses by itself.
            if offers.default_model.is_none() {
                offers.default_model.clone_from(&one.offers.default_model);
                offers.default_name.clone_from(&one.offers.default_name);
            }
            if one.offers == offers {
                return;
            }
            one.offers = offers;
        }
        self.changed();
    }

    pub(crate) fn set_signing_in(&self, id: Option<String>) {
        self.known().signing_in = id;
        self.changed();
    }

    pub(crate) fn is_listed(&self) -> bool {
        self.known().is_listed
    }

    pub(crate) fn set_listed(&self) {
        self.known().is_listed = true;
    }

    pub(crate) fn answering(&self) -> Option<String> {
        self.known().answering.clone()
    }

    pub(crate) fn set_answering(&self, id: &str) {
        self.known().answering = Some(id.to_owned());
    }

    /// Installs one, unless an installation runs or it cannot be. Called inside a runtime.
    pub(crate) fn install(&self, id: &str) {
        let Some(provider) = self.provider(id).map(Arc::clone) else {
            return;
        };
        let Some(total) = provider.download() else {
            return;
        };
        let cancel = CancellationToken::new();
        {
            let mut known = self.known();
            if known.installing.is_some() || known.is_stopped {
                return;
            }
            known.installing = Some(Installing {
                id: id.to_owned(),
                step: Step::Downloading { done: 0, total },
                cancel: cancel.clone(),
            });
            known.each.entry(id.to_owned()).or_default().failed = None;
        }
        self.changed();
        self.tidy_once();
        tokio::spawn(self.clone().follow(provider, cancel));
    }

    pub(crate) fn cancel_install(&self) {
        if let Some(installing) = &self.known().installing {
            installing.cancel.cancel();
        }
    }

    async fn follow(self, provider: Arc<dyn Provider>, cancel: CancellationToken) {
        let mut tidied = self.0.tidied.subscribe();
        let tidied = tidied.wait_for(|&done| done);
        let may_begin = tokio::select! {
            biased;
            () = cancel.cancelled() => false,
            done = tidied => done.is_ok(),
        };
        let install = may_begin.then(|| provider.install()).flatten();
        let mut failed = None;
        if let Some(mut install) = install {
            let mut told = Instant::now();
            let mut is_cancelling = false;
            loop {
                let event = tokio::select! {
                    () = cancel.cancelled(), if !is_cancelling => {
                        is_cancelling = true;
                        install.cancel.cancel();
                        continue;
                    }
                    event = install.events.recv() => event,
                };
                match event {
                    Some(InstallEvent::Downloading { done, total }) => {
                        let step = Step::Downloading { done, total };
                        if self.step(step) && told.elapsed() >= PROGRESS {
                            told = Instant::now();
                            self.changed();
                        }
                    }
                    Some(InstallEvent::Checking) => {
                        self.step(Step::Checking);
                        self.changed();
                    }
                    Some(InstallEvent::Failed(error)) => failed = Some(error),
                    Some(InstallEvent::Done { .. } | InstallEvent::Cancelled) => {}
                    None => break,
                }
            }
        }
        // What is there now, before the card stops saying that it is being installed.
        let found = spawn_blocking({
            let provider = Arc::clone(&provider);
            move || provider.look()
        })
        .await
        .unwrap_or(Presence::Missing);
        let id = provider.id().to_owned();
        {
            let mut known = self.known();
            known.installing = None;
            let one = known.each.entry(id.clone()).or_default();
            // Said unless the app's own is there after all.
            if !matches!(
                found,
                Presence::Present {
                    is_found: false,
                    ..
                }
            ) {
                one.failed = failed;
            }
        }
        self.found(&id, found);
        // Told even if what is there is what was there: the installation is over.
        self.changed();
    }

    /// Takes the step of the installation; whether the card would read otherwise.
    fn step(&self, step: Step) -> bool {
        let mut known = self.known();
        let Some(installing) = &mut known.installing else {
            return false;
        };
        let reads = |step| match step {
            Step::Downloading { done, .. } => Some(megabytes(done)),
            Step::Checking => None,
        };
        let is_other = reads(installing.step) != reads(step);
        installing.step = step;
        is_other
    }

    /// The cards, with `chosen` as the rider's choice and `value` for what a setting is.
    pub(crate) fn cards(
        &self,
        chosen: &str,
        value: impl Fn(&Setting<String>) -> String,
    ) -> ProviderCards {
        // Asked before the lock is taken: a provider may look at its files.
        let about: Vec<_> = self
            .0
            .providers
            .iter()
            .map(|provider| (provider, provider.download(), provider.choices()))
            .collect();
        let known = self.known();
        let nothing = One::default();
        let cards = about
            .into_iter()
            .map(|(provider, download, choices)| {
                let id = provider.id();
                let one = known.each.get(id).unwrap_or(&nothing);
                let installing = known.installing.as_ref();
                let (is_present, version) = match &one.presence {
                    None => (None, None),
                    Some(Presence::Missing) => (Some(false), None),
                    Some(Presence::Broken { .. }) => (Some(true), None),
                    Some(Presence::Present { version, .. }) => (Some(true), version.as_deref()),
                };
                card(&About {
                    id,
                    name: provider.name(),
                    note: provider.note(),
                    sign_in_note: provider.sign_in_note(),
                    keeps_sign_in: provider.keeps_sign_in(),
                    link: provider.link(),
                    download,
                    is_present,
                    is_found: matches!(
                        one.presence,
                        Some(Presence::Present { is_found: true, .. })
                    ),
                    is_broken: matches!(one.presence, Some(Presence::Broken { .. })),
                    version,
                    account: one.account.as_ref(),
                    unfit: one.unfit.as_ref(),
                    offers: &one.offers,
                    installing: installing
                        .filter(|running| running.id == id)
                        .map(|running| running.step),
                    is_other_installing: installing.is_some_and(|running| running.id != id),
                    failed: one.failed.as_ref(),
                    is_signing_in: known.signing_in.as_deref() == Some(id),
                    choices: choices
                        .map(|[model, effort]| [(model, value(model)), (effort, value(effort))]),
                })
            })
            .collect();
        ProviderCards {
            chosen: chosen.to_owned(),
            cards,
            words: PageWords::default(),
        }
    }
}
