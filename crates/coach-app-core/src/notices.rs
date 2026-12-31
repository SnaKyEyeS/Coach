//! What went wrong in the background, where no command was there to say it.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::reply::Watch;

/// How many notices are kept; older ones give way.
const MOST: usize = 20;

/// The notices the rider has not put away, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NoticesState {
    /// The notices.
    pub notices: Arc<[Notice]>,
    /// How many there have been so far.
    pub counted: u64,
}

/// Something the rider should know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// Its number, to put it away.
    pub id: u64,
    /// When it happened.
    pub at_unix_ms: i64,
    /// That in words: "Fri 25 Dec, 17:31".
    pub at_text: String,
    /// It matters at once: the trainer may still hold a load.
    pub is_urgent: bool,
    /// What.
    pub text: String,
    /// What can be done about it.
    pub offers: Vec<Offer>,
}

impl Core {
    pub(crate) fn notice(&self, text: impl Into<String>) {
        self.add_notice(text.into(), false);
    }

    pub(crate) fn urgent(&self, text: impl Into<String>) {
        self.add_notice(text.into(), true);
    }

    /// Takes back a notice of these words, where one stands: it is not true any more.
    pub(crate) fn forget_notice(&self, text: &str) {
        self.states.notices.change(|state| {
            let left = state.notices.iter().filter(|notice| notice.text != text);
            state.notices = left.cloned().collect();
        });
    }

    fn add_notice(&self, text: String, is_urgent: bool) {
        let at = self.now().timestamp().as_millisecond();
        let at_text = self.moment_text(at);
        self.states.notices.change(|state| {
            // The same trouble over and over is one.
            let mut notices: Vec<_> = state.notices.to_vec();
            notices.retain(|notice| notice.text != text);
            state.counted += 1;
            let id = state.counted;
            let put_away = Command::DismissNotice { id };
            notices.push(Notice {
                id,
                at_unix_ms: at,
                at_text,
                offers: vec![Offer::new(Action::PutAway, "Close", put_away)],
                is_urgent,
                text,
            });
            let too_many = notices.len().saturating_sub(MOST);
            state.notices = notices.drain(too_many..).collect();
        });
    }
}

impl App {
    /// What went wrong in the background.
    #[must_use]
    pub fn notices(&self) -> Watch<NoticesState> {
        self.core().states.notices.watch()
    }

    /// Tells the rider something that whoever runs the app did or found.
    pub fn tell_rider(&self, text: impl Into<String>) {
        self.core().notice(text);
    }

    /// Puts a notice away.
    pub fn dismiss_notice(&self, id: u64) {
        self.core().states.notices.change(|state| {
            let left = state.notices.iter().filter(|notice| notice.id != id);
            state.notices = left.cloned().collect();
        });
    }
}
