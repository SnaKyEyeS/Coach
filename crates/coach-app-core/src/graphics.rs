//! Which graphics card the interface runs on: the quality of the worlds decides it.
//! "High" is for the dedicated card, "Low" and "Medium" for the integrated one.
//!
//! The engine takes the card by a number when it starts, and the numbering is the
//! system's: it can change with its settings. So a card is told by what it is. The
//! interface says on which number it started and what runs there ([`App::report_graphics`]),
//! and this module remembers the answers beside the data, which are of this computer.
//! If the card is not the one the quality wants, the interface is told to start again on
//! another number, at its start only, until the card fits or every number was tried.
//! Then it stays where it is, and the computer is known to have no such card.
//!
//! Some files of the data directory are shared with the launcher (`packaging/launch.sh`),
//! which knows nothing else of this:
//!
//! - `graphics-card`: the number to start on next time;
//! - `graphics-card-restart`: the number to start on again, now that the interface ends;
//! - `graphics-card-untold`: made by the launcher before each start, removed when the
//!   interface has told its card;
//! - `graphics-card-failed`: the number of an interface that ended without telling, as on
//!   a card that cannot open a window. The launcher then starts on number 0, and that
//!   number is not asked for again until another quality is chosen.
//!
//! `graphics-card.json` is what was seen. Deleting it has the cards looked at afresh.

use std::collections::BTreeMap;
use std::fs;

use coach_core::model::settings::WORLDS_QUALITY;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::reply::Reply;

const SEEN: &str = "graphics-card.json";
const START: &str = "graphics-card";
const RESTART: &str = "graphics-card-restart";
const UNTOLD: &str = "graphics-card-untold";
const FAILED: &str = "graphics-card-failed";

/// Card numbers that are tried: more than a computer has.
const NUMBERS: u32 = 4;
/// Starts in a row that the core asks for. More means that the numbers change under it.
const MOST_RESTARTS: u32 = 5;

/// What can be told of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsKind {
    /// Part of the processor.
    Integrated,
    /// A card of its own.
    Dedicated,
    /// Drawn by the processor, a virtual card, or not said.
    #[default]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Card {
    kind: GraphicsKind,
    name: String,
    /// No interface came up on this number.
    #[serde(default)]
    is_unusable: bool,
}

/// What was seen on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct Seen {
    /// Number to what runs there.
    cards: BTreeMap<u32, Card>,
    /// Starts asked for since a card was last kept.
    restarts: u32,
    /// The quality chosen at the last report.
    #[serde(default)]
    quality: String,
}

impl Seen {
    fn number_of(&self, kind: GraphicsKind) -> Option<u32> {
        let found = self.cards.iter().find(|(_, card)| card.kind == kind);
        found.map(|(number, _)| *number)
    }

    /// The number of the best card seen for one of the kind `wanted`: one of that kind,
    /// else another graphics card before anything else.
    fn best(&self, wanted: GraphicsKind) -> Option<u32> {
        let kinds = [
            wanted,
            GraphicsKind::Integrated,
            GraphicsKind::Dedicated,
            GraphicsKind::Other,
        ];
        kinds.into_iter().find_map(|kind| self.number_of(kind))
    }

    /// Whether there is nothing left to try. A number beyond the last card gives a card
    /// that a lower number gives too: once one does, and all below it were tried, those
    /// are all there are.
    fn has_seen_all(&self) -> bool {
        let is_beyond = |number: &u32, card: &Card| {
            let mut below = self.cards.range(..number);
            below.any(|(_, lower)| lower.name == card.name)
                && self.cards.range(..number).count() == *number as usize
        };
        self.cards.len() >= NUMBERS as usize
            || self
                .cards
                .iter()
                .any(|(number, card)| is_beyond(number, card))
    }

    fn is_missing(&self, kind: GraphicsKind) -> bool {
        self.number_of(kind).is_none() && self.has_seen_all()
    }

    /// Takes in what became of the start before this one, and the quality chosen now:
    /// with another one, numbers that failed are tried again.
    fn recall(&mut self, quality: &str, failed: Option<u32>) {
        if self.quality != quality {
            self.cards.retain(|_, card| !card.is_unusable);
            quality.clone_into(&mut self.quality);
        }
        if let Some(number) = failed {
            let card = Card {
                kind: GraphicsKind::Other,
                name: format!("unusable {number}"),
                is_unusable: true,
            };
            self.cards.insert(number, card);
        }
    }

    /// Takes in that `card` runs on `number`, and says on which number to start again for a
    /// card of the kind `wanted`; none to stay.
    fn decide(
        &mut self,
        wanted: GraphicsKind,
        number: u32,
        card: Card,
        may_restart: bool,
    ) -> Option<u32> {
        // Another card on a number than before: the cards or their order have changed.
        if self.cards.get(&number).is_some_and(|known| *known != card) {
            self.cards.clear();
        }
        let kind = card.kind;
        self.cards.insert(number, card);
        let untried = (0..NUMBERS).find(|number| !self.cards.contains_key(number));
        let next = if kind == wanted {
            None
        } else if self.number_of(wanted).is_none()
            && !self.has_seen_all()
            && let Some(untried) = untried
        {
            Some(untried)
        } else {
            // The card wanted; or, there being none, back to the best of those there are.
            self.best(wanted)
                .filter(|best| self.cards[best].kind != kind)
        };
        let next = next.filter(|_| may_restart && self.restarts < MOST_RESTARTS);
        self.restarts = if next.is_some() { self.restarts + 1 } else { 0 };
        next
    }
}

/// The card that a quality of the worlds is drawn on.
fn wanted(quality: &str) -> GraphicsKind {
    if quality == "high" {
        GraphicsKind::Dedicated
    } else {
        GraphicsKind::Integrated
    }
}

/// The interface that is running, as it has told.
#[derive(Debug, Default)]
pub(crate) struct Running {
    /// The card it is on; none before it has told.
    card: Option<GraphicsKind>,
    /// Whether it was started by a launcher that starts it again on another card.
    can_move: bool,
    /// The quality last drawn that its card was right for.
    fitting: Option<String>,
}

impl Running {
    /// Whether `quality` is only drawn once the app has been started again.
    fn is_waiting(&self, quality: &str, seen: &Seen) -> bool {
        let wanted = wanted(quality);
        self.card
            .is_some_and(|card| self.can_move && card != wanted && !seen.is_missing(wanted))
    }

    /// The interface is on a card of this kind.
    fn is_on(&mut self, card: GraphicsKind, can_move: bool) {
        if self.card != Some(card) {
            self.fitting = None;
        }
        self.card = Some(card);
        self.can_move = can_move;
    }

    /// The quality the worlds are drawn in now, of the one that is chosen: while a change
    /// waits for the next start, what was drawn before it, and never "high" on the wrong
    /// card.
    fn drawn(&mut self, chosen: &str, seen: &Seen) -> String {
        if !self.is_waiting(chosen, seen) {
            // Before the interface has told its card, nothing is known to be right for it.
            if self.card.is_some() {
                self.fitting = Some(chosen.to_owned());
            }
            return chosen.to_owned();
        }
        self.fitting.clone().unwrap_or_else(|| {
            let other = if chosen == "high" { "medium" } else { chosen };
            other.to_owned()
        })
    }

    /// What the settings say under the quality.
    fn note(&self, chosen: &str, seen: &Seen) -> &'static str {
        let Some(card) = self.card else { return "" };
        if self.is_waiting(chosen, seen) {
            "Applies the next time you open Coach."
        } else if wanted(chosen) == GraphicsKind::Dedicated && card != GraphicsKind::Dedicated {
            "No dedicated graphics card found. High may not run smoothly."
        } else {
            ""
        }
    }
}

fn seen(core: &Core) -> Seen {
    let file = core.store.data_dir().root().join(SEEN);
    let text = fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Writes a file of the data directory; whether it could be done.
fn write(core: &Core, name: &str, content: &str) -> bool {
    fs::write(core.store.data_dir().root().join(name), content).is_ok()
}

/// Says where the next start is to be, for the quality chosen.
fn remember_start(core: &Core, chosen: &str, seen: &Seen) {
    if !seen.cards.is_empty() {
        let number = seen.best(wanted(chosen)).unwrap_or(0);
        write(core, START, &format!("{number}\n"));
    }
}

/// The quality the worlds are drawn in now. Also keeps the next start in step with the
/// quality that is chosen.
pub(crate) fn drawn(core: &Core, chosen: &str) -> String {
    let seen = seen(core);
    remember_start(core, chosen, &seen);
    lock(&core.graphics).drawn(chosen, &seen)
}

/// What the settings say under the quality of the worlds; empty if nothing.
pub(crate) fn note(core: &Core, chosen: &str) -> &'static str {
    lock(&core.graphics).note(chosen, &seen(core))
}

impl App {
    /// The interface tells which card it runs on. `number` is the one it was started on,
    /// by a launcher that can start it on another; none otherwise. `is_at_start` when the
    /// interface has just started: only then is it moved, and never during a ride.
    ///
    /// Gives whether the interface is to end now, to be started again.
    pub fn report_graphics(
        &self,
        number: Option<u32>,
        name: String,
        kind: GraphicsKind,
        is_at_start: bool,
    ) -> Reply<bool> {
        self.submit(move |core| {
            let chosen = core
                .store
                .read(|reader| Ok(reader.setting(&WORLDS_QUALITY)))
                .map_err(crate::AppError::from)??;
            lock(&core.graphics).is_on(kind, number.is_some());
            let root = core.store.data_dir().root().to_owned();
            // Both may well not be there.
            let failed = fs::read_to_string(root.join(FAILED))
                .ok()
                .and_then(|text| text.trim().parse().ok());
            let _ = fs::remove_file(root.join(FAILED));
            let _ = fs::remove_file(root.join(UNTOLD));
            let mut is_restarting = false;
            if let Some(number) = number {
                let mut seen = seen(core);
                let is_riding = lock(&core.ride).is_some() || core.states.ride.latest().is_active();
                let may_restart = is_at_start && !is_riding;
                let card = Card {
                    kind,
                    name,
                    is_unusable: false,
                };
                seen.recall(&chosen, failed.filter(|failed| *failed != number));
                let next = seen.decide(wanted(&chosen), number, card, may_restart);
                let kept = serde_json::to_string(&seen).unwrap_or_default();
                // Without its memory the core would ask again and again.
                if write(core, SEEN, &kept)
                    && let Some(next) = next
                {
                    is_restarting = write(core, RESTART, &format!("{next}\n"));
                }
            }
            core.show_graphics();
            Ok(is_restarting)
        })
    }
}

#[cfg(test)]
#[path = "graphics_tests.rs"]
mod tests;
