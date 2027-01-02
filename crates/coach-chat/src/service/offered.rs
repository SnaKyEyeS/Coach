//! The chat's side of the providers: which backend answers, which one the card shown is of,
//! and what is told of them.
//!
//! A provider that the rider has chosen and that is not ready does not replace the one that
//! answers: its card has its own backend, to be asked how it stands and to sign in with.
//! It takes over once it says that it is ready: as soon as nothing of the one before runs,
//! and at the latest when something begins ([`hand_over`](Service::hand_over)).

use std::collections::BTreeSet;
use std::path::PathBuf;

use coach_core::model::settings::{CLAUDE_COACH, Setting};
use coach_mcp::Endpoint;

use super::{ChatEvent, Done, Purpose, Service, TurnOutcome};
use crate::backend::{ChatBackend, Failure, FailureKind, SignInStep, Status};
use crate::providers::{Desk, PageWords, Presence, ProviderCards};
use crate::scripted::ScriptedBackend;

/// What follows when a provider's program has been looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Then {
    /// The chat's first: the backend that answers can be made.
    Start,
    /// The rider looks again: the card shown is asked how it stands.
    CheckStatus,
    /// The cards were asked for.
    Card,
    /// Nothing but what every look is followed by.
    Nothing,
}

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
    /// The coach the store has as the one in use.
    in_use: String,
    /// The program the answering backend was made with.
    program: Option<PathBuf>,
    shown: Option<Shown>,
    /// Whether nothing is known yet of the program of the one that answers: until then the
    /// backend stands for none.
    is_starting: bool,
    /// The providers whose backend is being asked how it stands.
    asking: BTreeSet<String>,
    told: Option<ProviderCards>,
}

fn program_of(desk: &Desk, id: &str) -> Option<PathBuf> {
    match desk.presence(id)? {
        Presence::Present { program, .. } => program,
        Presence::Broken { program } => Some(program),
        Presence::Missing => None,
    }
}

impl Offered {
    /// With the backend that answers to begin with, of what is known of it. Nothing is waited
    /// for: its program is looked for beside the chat.
    pub(super) fn begin(
        desk: Desk,
        server: Endpoint,
        chosen: &str,
        in_use: &str,
    ) -> (Self, Box<dyn ChatBackend>) {
        desk.tidy_once();
        // A chat that ended in a sign-in left it behind.
        desk.set_signing_in(None);
        let chosen = desk.or_first(chosen);
        // After a start of the app, the one that was in use until the chosen one is ready.
        let before = desk
            .answering()
            .or_else(|| desk.provider(in_use).map(|_| in_use.to_owned()));
        let answering = desk.or_first(&before.unwrap_or_else(|| chosen.clone()));
        desk.set_answering(&answering);
        let is_starting = desk.presence(&answering).is_none();
        let program = program_of(&desk, &answering);
        let backend = if is_starting {
            Box::new(ScriptedBackend::new())
        } else {
            backend(&desk, &server, &answering, program.as_deref())
        };
        let offered = Self {
            desk,
            server,
            chosen,
            answering,
            in_use: in_use.to_owned(),
            program,
            shown: None,
            is_starting,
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
        None => Box::new(ScriptedBackend::new()),
    }
}

impl Service {
    /// The provider whose card is shown. A chat with one backend has Claude's.
    pub(super) fn shown_id(&self) -> String {
        self.offered
            .as_ref()
            .map_or_else(|| CLAUDE_COACH.to_owned(), |offered| offered.chosen.clone())
    }

    /// The provider that answers.
    pub(super) fn answering_id(&self) -> String {
        self.offered.as_ref().map_or_else(
            || CLAUDE_COACH.to_owned(),
            |offered| offered.answering.clone(),
        )
    }

    /// Whether there is no backend yet.
    pub(super) fn is_starting(&self) -> bool {
        self.offered
            .as_ref()
            .is_some_and(|offered| offered.is_starting)
    }

    /// Looks for the program of the one that answers, as every chat does that starts.
    pub(super) fn first_look(&mut self) {
        let Some(offered) = &self.offered else {
            return;
        };
        let then = if offered.is_starting {
            Then::Start
        } else {
            Then::Nothing
        };
        let id = offered.answering.clone();
        // A chosen one that does not answer is asked too: it may be ready by now.
        let other = Some(offered.chosen.clone()).filter(|chosen| *chosen != id);
        self.look_for(&id, then);
        if let Some(chosen) = other {
            self.look_for(&chosen, Then::Card);
        }
    }

    /// Looks for a provider's program beside the loop; one look at a time for each.
    pub(super) fn look_for(&mut self, id: &str, then: Then) {
        let Some(offered) = &self.offered else {
            return;
        };
        let desk = offered.desk.clone();
        let waiting = self.looking.entry(id.to_owned()).or_default();
        let is_looked_for = !waiting.is_empty();
        waiting.push(then);
        if is_looked_for {
            return;
        }
        let id = id.to_owned();
        self.tasks.spawn(async move {
            desk.look_now(&id).await;
            Done::Looked(id)
        });
    }

    /// A program has been looked for: what waited for that follows.
    pub(super) async fn looked(&mut self, id: &str) {
        for then in self.looking.remove(id).unwrap_or_default() {
            match then {
                Then::Start => self.start_backend().await,
                Then::CheckStatus => {
                    self.settle().await;
                    self.ask_status(Purpose::Rider, id);
                }
                Then::Card => {
                    self.settle().await;
                    self.ask_card(id);
                }
                Then::Nothing => {}
            }
        }
    }

    /// Makes the backend that answers, and does what waited for it.
    async fn start_backend(&mut self) {
        let Some(offered) = &mut self.offered else {
            return;
        };
        offered.is_starting = false;
        offered.program = program_of(&offered.desk, &offered.answering);
        self.backend = backend(
            &offered.desk,
            &offered.server,
            &offered.answering,
            offered.program.as_deref(),
        );
        self.started = None;
        if let Some(failure) = self.backend.missing() {
            self.tell(ChatEvent::connection(&Status::Unavailable(failure)));
        }
        for command in std::mem::take(&mut self.held) {
            self.carry_out(command).await;
        }
        if self.at.is_some() && self.ready != Some(true) {
            self.ask_the_coach(Purpose::Pane);
        }
    }

    /// What the end of a turn says of whether the coach passes its checks: one that fails
    /// them is not ready, until a turn is answered.
    pub(super) fn note_fitness(&self, outcome: TurnOutcome, failure: Option<&Failure>) {
        let Some(offered) = &self.offered else {
            return;
        };
        let id = &offered.answering;
        match failure {
            Some(failure)
                if matches!(
                    failure.kind,
                    FailureKind::NotIsolated | FailureKind::Outdated | FailureKind::NoTools
                ) =>
            {
                offered.desk.set_unfit(id, Some(failure.clone()));
            }
            None if outcome == TurnOutcome::Answered => offered.desk.set_unfit(id, None),
            _ => {}
        }
    }

    /// The backend of the card shown, which may not be the one that answers.
    pub(super) fn shown_backend(&mut self) -> &mut Box<dyn ChatBackend> {
        self.make_shown();
        match self.offered.as_mut().and_then(|o| o.shown.as_mut()) {
            Some(shown) => &mut shown.backend,
            None => &mut self.backend,
        }
    }

    /// The backend of a provider: of the one that answers or of the one whose card is shown,
    /// for no other has one.
    pub(super) fn backend_of(&mut self, id: &str) -> Option<&mut Box<dyn ChatBackend>> {
        if id == self.answering_id() {
            return Some(&mut self.backend);
        }
        (id == self.shown_id()).then(|| self.shown_backend())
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
            if before.id == offered.chosen && before.program != program {
                offered.desk.forget_said(&before.id);
            }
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

    /// Has the coach whose session this is delete it: a session means nothing to another.
    pub(super) fn delete_session(&mut self, coach: &str, session: &str) {
        if coach == self.answering_id() {
            return self.backend.delete_session(session);
        }
        let Some(offered) = &mut self.offered else {
            return;
        };
        if let Some(shown) = offered.shown.as_mut().filter(|shown| shown.id == coach) {
            return shown.backend.delete_session(session);
        }
        // One that the chat has no backend of gets one for this alone.
        if offered.desk.provider(coach).is_none() {
            return;
        }
        let program = program_of(&offered.desk, coach);
        let mut other = backend(&offered.desk, &offered.server, coach, program.as_deref());
        other.delete_session(session);
        tokio::spawn(other.shutdown());
    }

    /// Waits for what the store was told of the coach in use, so that the settings read
    /// after are that one's.
    pub(super) async fn switched(&mut self) {
        if let Some(noted) = self.switching.take()
            && let Err(error) = noted.await
        {
            self.fail(FailureKind::Storage, error);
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
        if let Err(error) = self.app.choose_coach_provider(id.clone()).await {
            self.fail(crate::backend::FailureKind::Storage, error);
            return;
        }
        if let Some(offered) = &mut self.offered
            && offered.chosen != id
        {
            offered.chosen = id;
            // Of the card that is left: it is over now, however long its program takes to end.
            if let Some(running) = &self.sign_in {
                running.cancel.cancel();
                self.sign_in_step(Some(SignInStep::Cancelled)).await;
            }
        }
        self.list_providers().await;
    }

    /// Tells the cards, and has the one shown looked at again.
    pub(super) async fn list_providers(&mut self) {
        let Some(offered) = &mut self.offered else {
            self.tell(ChatEvent::Providers(ProviderCards {
                chosen: String::new(),
                cards: Vec::new(),
                words: PageWords::default(),
            }));
            return;
        };
        offered.desk.set_listed();
        offered.told = None;
        let id = offered.chosen.clone();
        // Told at once as it is known, and again if the look finds it otherwise.
        self.look_for(&id, Then::Card);
        self.settle().await;
    }

    /// Asks a provider how it stands, for its card, unless it is being asked. Only one that
    /// is really asked is noted so: its answer is what ends that, and until then it is not
    /// asked again.
    pub(super) fn ask_card(&mut self, id: &str) {
        let Some(offered) = &self.offered else {
            return;
        };
        // Without a backend of its own there is nothing yet to ask.
        if offered.is_starting && id == offered.answering {
            return;
        }
        let is_there = matches!(offered.desk.presence(id), Some(Presence::Present { .. }));
        if !is_there || offered.asking.contains(id) {
            return;
        }
        if self.ask_status(Purpose::Card, id)
            && let Some(offered) = &mut self.offered
        {
            offered.asking.insert(id.to_owned());
        }
    }

    /// The program that the backend of `id` was made with.
    pub(super) fn program_asked(&self, id: &str) -> Option<PathBuf> {
        let offered = self.offered.as_ref()?;
        if id == offered.answering {
            return offered.program.clone();
        }
        let shown = offered.shown.as_ref().filter(|shown| shown.id == id);
        shown.and_then(|shown| shown.program.clone())
    }

    /// Whether what `program` says of `id` is still of the coach: not once the chat has
    /// left it for another.
    pub(super) fn is_of_the_coach(&self, id: &str, program: Option<&std::path::Path>) -> bool {
        let Some(offered) = &self.offered else {
            return true;
        };
        let has_backend =
            id == offered.answering || offered.shown.as_ref().is_some_and(|one| one.id == id);
        !has_backend || self.program_asked(id).as_deref() == program
    }

    /// A status of `id` has come from a program that has been left.
    pub(super) fn left_unsaid(&mut self, id: &str) {
        if let Some(offered) = &mut self.offered {
            offered.asking.remove(id);
        }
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
        let is_other = self.hand_over();
        self.switched().await;
        if is_other {
            self.prewarm().await;
        }
        let offers = self.backend.offers();
        let Some(offered) = &self.offered else {
            return;
        };
        if let Some(offers) = offers {
            offered.desk.set_offers(&offered.answering, offers);
        }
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

    /// Gives the chat to the backend that is to have it: the chosen provider's once that is
    /// ready, of the program that is there now. Not in the middle of a turn, nor under a
    /// sign-in, nor before the first is found: what runs is let end by the one that began it.
    ///
    /// Nothing else changes which backend answers, but for the chat's start. It is asked for
    /// when something may have ended, so that the rider is told soon, and by all that begins
    /// something, since one thing can end and the next begin with nothing in between. True if
    /// another provider has taken over.
    pub(super) fn hand_over(&mut self) -> bool {
        self.make_shown();
        if self.turn.is_some() || self.sign_in.is_some() || self.is_starting() {
            return false;
        }
        let is_other = self.take_over();
        self.renew();
        is_other
    }

    /// The chosen provider answers from now on, if it is ready.
    fn take_over(&mut self) -> bool {
        let Some(offered) = &mut self.offered else {
            return false;
        };
        let Some(status @ Status::Ready { .. }) = offered.desk.account(&offered.chosen) else {
            return false;
        };
        let Some(shown) = offered.shown.take() else {
            return false;
        };
        offered.answering = shown.id;
        offered.program = shown.program;
        offered.desk.set_answering(&offered.answering);
        // The one place where the coach in use changes.
        let is_another = offered.in_use != offered.answering;
        offered.in_use.clone_from(&offered.answering);
        let id = offered.answering.clone();
        self.switching = Some(self.app.use_coach(id, is_another));
        let mut before = std::mem::replace(&mut self.backend, shown.backend);
        tokio::spawn(before.shutdown());
        self.started = None;
        self.ready = Some(true);
        self.is_suggestion_due = true;
        self.tell(ChatEvent::connection(&status));
        true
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
        // What the one before said, since the program was found too, was of itself.
        offered.desk.forget_said(&offered.answering);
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
