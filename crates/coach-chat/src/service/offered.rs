//! The chat's side of the providers: which backend answers, which one the card shown is of,
//! and what is told of them.
//!
//! A provider that the rider has chosen and that is not ready does not replace the one that
//! answers: its card has its own backend, to be asked how it stands and to sign in with.
//! It takes over between turns, once it says that it is ready.

use std::collections::BTreeSet;
use std::path::PathBuf;

use coach_core::model::settings::Setting;
use coach_mcp::Endpoint;

use super::{ChatEvent, Purpose, Service};
use crate::backend::{ChatBackend, Status};
use crate::providers::{Desk, Presence, ProviderCards};

/// The chosen provider's backend, while another one answers.
struct Shown {
    id: String,
    program: Option<PathBuf>,
    backend: Box<dyn ChatBackend>,
}

/// What a chat with providers keeps of them.
pub(super) struct Offered {
    pub(super) desk: Desk,
    server: Endpoint,
    chosen: String,
    answering: String,
    /// The program the answering backend was made with.
    program: Option<PathBuf>,
    shown: Option<Shown>,
    /// The providers whose backend is being asked how it stands.
    asking: BTreeSet<String>,
    told: Option<ProviderCards>,
}

fn program_of(desk: &Desk, id: &str) -> Option<PathBuf> {
    match desk.presence(id)? {
        Presence::Present { program, .. } => program,
        Presence::Missing => None,
    }
}

impl Offered {
    /// With the backend that answers to begin with.
    pub(super) async fn begin(
        desk: Desk,
        server: Endpoint,
        chosen: &str,
    ) -> (Self, Box<dyn ChatBackend>) {
        desk.tidy_once();
        // A chat that ended in a sign-in left it behind.
        desk.set_signing_in(None);
        let chosen = desk.or_first(chosen);
        let answering = desk.or_first(&desk.answering().unwrap_or_else(|| chosen.clone()));
        desk.set_answering(&answering);
        // Waited for: a backend is made of what is found.
        desk.look_now(&answering).await;
        let program = program_of(&desk, &answering);
        let backend = backend(&desk, &server, &answering, program.as_deref());
        let offered = Self {
            desk,
            server,
            chosen,
            answering,
            program,
            shown: None,
            asking: BTreeSet::new(),
            told: None,
        };
        (offered, backend)
    }
}

fn backend(
    desk: &Desk,
    server: &Endpoint,
    id: &str,
    program: Option<&std::path::Path>,
) -> Box<dyn ChatBackend> {
    match desk.provider(id) {
        Some(provider) => provider.backend(server.clone(), program),
        // A desk without any provider: nothing answers.
        None => Box::new(crate::scripted::ScriptedBackend::new()),
    }
}

impl Service {
    /// The provider whose card is shown.
    pub(super) fn shown_id(&self) -> String {
        self.offered
            .as_ref()
            .map_or_else(String::new, |offered| offered.chosen.clone())
    }

    /// Tells the app who pays with the chosen provider.
    pub(super) async fn tell_billing(&self) {
        let Some(offered) = &self.offered else {
            return;
        };
        let provider = offered.desk.provider(&offered.chosen);
        let text = provider.and_then(|provider| provider.billing_text().map(str::to_owned));
        // A host that stops tells nobody anything.
        let _ = self.app.set_coach_billing(text).await;
    }

    /// The provider that answers.
    pub(super) fn answering_id(&self) -> String {
        self.offered
            .as_ref()
            .map_or_else(String::new, |offered| offered.answering.clone())
    }

    /// The backend of the card shown, which may not be the one that answers.
    pub(super) fn shown_backend(&mut self) -> &mut Box<dyn ChatBackend> {
        self.make_shown();
        match self.offered.as_mut().and_then(|o| o.shown.as_mut()) {
            Some(shown) => &mut shown.backend,
            None => &mut self.backend,
        }
    }

    /// Keeps a backend for the chosen provider if another one answers, and none else.
    fn make_shown(&mut self) {
        let Some(offered) = &mut self.offered else {
            return;
        };
        let program = program_of(&offered.desk, &offered.chosen);
        let is_right = offered
            .shown
            .as_ref()
            .is_some_and(|shown| shown.id == offered.chosen && shown.program == program);
        if offered.chosen != offered.answering && is_right {
            return;
        }
        // A sign-in holds its own.
        if let Some(mut before) = offered.shown.take() {
            tokio::spawn(before.backend.shutdown());
        }
        if offered.chosen != offered.answering {
            let backend = backend(
                &offered.desk,
                &offered.server,
                &offered.chosen,
                program.as_deref(),
            );
            offered.shown = Some(Shown {
                id: offered.chosen.clone(),
                program,
                backend,
            });
        }
    }

    /// Ends the backend of the card shown, if it has one of its own.
    pub(super) async fn end_shown(&mut self) {
        if let Some(mut shown) = self.offered.as_mut().and_then(|o| o.shown.take()) {
            shown.backend.shutdown().await;
        }
    }

    /// Takes the rider's choice.
    pub(super) async fn select(&mut self, id: String) {
        let Some(offered) = &self.offered else {
            return;
        };
        if offered.desk.provider(&id).is_none() {
            self.fail(
                crate::backend::FailureKind::Service,
                "There is no such coach.",
            );
            return;
        }
        let dropped = match self.app.choose_coach_provider(id.clone()).await {
            Ok(dropped) => dropped,
            Err(error) => {
                self.fail(crate::backend::FailureKind::Storage, error);
                return;
            }
        };
        // With a provider under which rides are not looked at, off means off.
        if !self.looks_by_itself().await {
            self.looking_was_switched_off().await;
        }
        for conversation in dropped {
            self.forget_unsaid(conversation).await;
        }
        if let Some(offered) = &mut self.offered
            && offered.chosen != id
        {
            offered.chosen = id;
            // Of the card that is left.
            if let Some(running) = &self.sign_in {
                running.cancel.cancel();
            }
        }
        self.tell_billing().await;
        self.list_providers().await;
    }

    /// Tells the cards, and has the one shown looked at again.
    pub(super) async fn list_providers(&mut self) {
        let Some(offered) = &mut self.offered else {
            self.tell(ChatEvent::Providers(ProviderCards {
                chosen: String::new(),
                cards: Vec::new(),
            }));
            return;
        };
        offered.desk.set_listed();
        offered.told = None;
        let id = offered.chosen.clone();
        offered.desk.look_now(&id).await;
        self.settle().await;
        self.ask_card(&id);
    }

    /// Asks the backend of the shown card how it stands, unless that is being asked.
    fn ask_card(&mut self, id: &str) {
        let Some(offered) = &mut self.offered else {
            return;
        };
        let is_there = matches!(offered.desk.presence(id), Some(Presence::Present { .. }));
        if !is_there || !offered.asking.insert(id.to_owned()) {
            return;
        }
        self.ask_status(Purpose::Card);
    }

    /// A status of `id` has come.
    pub(super) fn noted(&mut self, id: &str, status: &Status) {
        if let Some(offered) = &mut self.offered {
            offered.asking.remove(id);
            offered.desk.said(id, status);
        }
    }

    /// Brings the backends to what is known of the providers, and tells the cards if they
    /// read otherwise than last told.
    pub(super) async fn settle(&mut self) {
        if self.offered.is_none() {
            return;
        }
        self.make_shown();
        // Between turns, and not under a sign-in.
        if self.turn.is_none() && self.sign_in.is_none() {
            self.take_over().await;
            self.renew();
        }
        let Some(offered) = &self.offered else {
            return;
        };
        if !offered.desk.is_listed() {
            return;
        }
        let chosen = offered.chosen.clone();
        if offered.desk.account(&chosen).is_none() {
            self.ask_card(&chosen);
        }
        let settings = self.app.settings().latest();
        let value = |setting: &Setting<String>| settings.get(setting).unwrap_or_default();
        let Some(offered) = &mut self.offered else {
            return;
        };
        let cards = offered.desk.cards(&offered.chosen, value);
        if offered.told.as_ref() != Some(&cards) {
            offered.told = Some(cards.clone());
            self.tell(ChatEvent::Providers(cards));
        }
    }

    /// The chosen provider answers from now on, if it is ready.
    async fn take_over(&mut self) {
        let Some(offered) = &mut self.offered else {
            return;
        };
        let Some(status @ Status::Ready { .. }) = offered.desk.account(&offered.chosen) else {
            return;
        };
        let Some(shown) = offered.shown.take() else {
            return;
        };
        offered.answering = shown.id;
        offered.program = shown.program;
        offered.desk.set_answering(&offered.answering);
        let mut before = std::mem::replace(&mut self.backend, shown.backend);
        tokio::spawn(before.shutdown());
        self.started = None;
        self.ready = Some(true);
        self.is_suggestion_due = true;
        self.tell(ChatEvent::connection(&status));
        self.prewarm().await;
    }

    /// Makes the answering backend anew if its program is another: one that was installed.
    fn renew(&mut self) {
        let Some(offered) = &mut self.offered else {
            return;
        };
        let program = program_of(&offered.desk, &offered.answering);
        // One that has gone is found out by the backend itself.
        if program.is_none() || program == offered.program {
            return;
        }
        offered.program.clone_from(&program);
        let backend = backend(
            &offered.desk,
            &offered.server,
            &offered.answering,
            program.as_deref(),
        );
        let mut before = std::mem::replace(&mut self.backend, backend);
        tokio::spawn(before.shutdown());
        self.started = None;
    }
}
