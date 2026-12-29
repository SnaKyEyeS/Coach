//! The coach's look at a ride, which he takes by himself once the ride is saved: which
//! rides are looked at, what of it is kept with the ride and what the rider is shown. The
//! turn in which he looks is run by the chat (`coach-chat`), which also writes the
//! conversation it is made in.

use coach_core::model::settings::COACH_LOOKS_AT_RIDES;
use coach_core::model::{Conversation, Id, LookState, Record, Ride, RideLook, RideOrigin, Source};
use coach_store::Reader;
use jiff::civil::Date;
use jiff::{SignedDuration, ToSpan as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::watch;

use crate::app::{App, Core};
use crate::coach::{CoachLine, shortened};
use crate::error::Result;
use crate::reply::Reply;
use crate::view::format::day;

/// A ride that was ridden for less than this is not looked at.
pub const SHORTEST_LOOKED_AT_S: u32 = 300;
/// A ride that ended longer ago than this is not looked at by itself any more.
const FRESH: SignedDuration = SignedDuration::from_hours(24);
/// The longest text of a look, in characters.
const LONGEST_LOOK: usize = 300;
/// How old a look may be and still be said on the home page.
const LINE_DAYS: i64 = 14;
/// What the rider reads of a look that was not made.
const NOT_LOOKED: &str = "Your coach could not look at this ride.";

/// Where a look stands, for the rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookWord {
    /// It is being made: "Looking at your ride".
    Writing,
    /// See the text.
    Ready,
    /// It was not made.
    Failed,
}

/// The coach's look at a ride, on the page of the ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoachLook {
    /// Where it stands.
    pub state: LookWord,
    /// What he says of it, one short paragraph; only when ready.
    pub text: Option<String>,
    /// That it was not made, in one quiet sentence; only then.
    pub problem_text: Option<String>,
    /// To have it made after all, a command of the chat; only when it was not.
    pub retry: Option<Map<String, Value>>,
    /// To ask more about it: opens the conversation in which it is made, a command of the
    /// chat. None if there is no such conversation.
    pub ask: Option<Map<String, Value>>,
}

/// A ride that is to be looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RideToLookAt {
    /// Its name.
    pub title: String,
    /// Its day.
    pub date: Date,
    /// The conversation begun for it earlier, if it is still there.
    pub conversation: Option<Id<Conversation>>,
}

fn command(value: Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(command) => Some(command),
        _ => None,
    }
}

/// The look as the page of the ride shows it; none if the setting is off or none was ever
/// wanted.
pub(crate) fn shown(reader: &Reader<'_>, record: &Record<Ride>) -> Result<Option<CoachLook>> {
    let Some(look) = &record.data.look else {
        return Ok(None);
    };
    if !reader.setting(&COACH_LOOKS_AT_RIDES)? {
        return Ok(None);
    }
    let state = match look.state {
        LookState::Pending => LookWord::Writing,
        LookState::Ready => LookWord::Ready,
        LookState::Failed | LookState::Stopped => LookWord::Failed,
    };
    let is_failed = state == LookWord::Failed;
    let ask = match look.conversation {
        Some(id) if !is_failed && reader.find(id)?.is_some() => {
            command(json!({"open": {"conversation": id}}))
        }
        _ => None,
    };
    Ok(Some(CoachLook {
        state,
        text: (state == LookWord::Ready).then(|| look.text.clone()),
        problem_text: is_failed.then(|| NOT_LOOKED.to_owned()),
        retry: if is_failed {
            command(json!({"look_again": {"ride": record.id}}))
        } else {
            None
        },
        ask,
    }))
}

/// The latest look that is made, for the coach's line on the home page.
pub(crate) fn line(core: &Core, reader: &Reader<'_>) -> Result<Option<CoachLine>> {
    if !reader.setting(&COACH_LOOKS_AT_RIDES)? {
        return Ok(None);
    }
    let now = core.now();
    let today = now.date();
    let oldest = today.saturating_sub(LINE_DAYS.days());
    let rides = reader.rides_between(oldest, today)?;
    let looks = rides.iter().filter_map(|ride| ride.data.look.as_ref());
    let latest = looks
        .filter(|look| look.state == LookState::Ready)
        .max_by_key(|look| look.at);
    Ok(latest.map(|look| {
        let written = look.at.to_zoned(now.time_zone().clone()).date();
        CoachLine {
            text: look.text.clone(),
            at_unix_ms: look.at.as_millisecond(),
            day: day(written),
            written_text: day(written),
            undo: None,
            offers: Vec::new(),
        }
    }))
}

/// What is kept and shown of an answer about a ride: its first paragraph, without the
/// marks of markdown, and at most 300 characters that end with a sentence.
#[must_use]
pub fn look_text(answer: &str) -> String {
    let paragraphs = answer.split("\n\n").map(|paragraph| {
        let lines = paragraph.lines().map(str::trim);
        // A heading alone says nothing of the ride.
        let lines = lines.filter(|line| !line.starts_with('#'));
        let lines = lines.map(|line| {
            let line = line.trim_start_matches('>').trim_start();
            let item = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
            item.unwrap_or(line)
        });
        let text: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
        text.join(" ").replace(['*', '`'], "").replace("__", "")
    });
    let first = paragraphs
        .map(|text| text.trim().to_owned())
        .find(|t| !t.is_empty());
    first.map_or_else(String::new, |text| shortened(&text, LONGEST_LOOK))
}

/// A ride was saved by the app: it is noted as one to look at, if it is one.
pub(crate) fn ride_saved(core: &Core, id: Id<Ride>) -> Result<()> {
    let at = core.now().timestamp();
    let is_wanted = core.store.write(|writer| {
        let ride = writer.get(id)?.data;
        let is_wanted = writer.setting(&COACH_LOOKS_AT_RIDES)?
            && ride.origin == RideOrigin::App
            && ride.facts.timer_s >= SHORTEST_LOOKED_AT_S
            && ride.look.is_none();
        if is_wanted {
            let look = RideLook {
                state: LookState::Pending,
                text: String::new(),
                at,
                conversation: None,
            };
            writer.set_ride_look(id, Some(look))?;
        }
        Ok(is_wanted)
    })?;
    if is_wanted {
        core.saved.send_replace(Some(id));
    }
    Ok(())
}

impl App {
    /// Notes a ride of the index as one the app has just saved, to be looked at if it is
    /// one: what the end of a ride does by itself, for tests of what follows.
    pub fn look_after_saving(&self, id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| ride_saved(core, id))
    }

    /// Says which ride was saved last and is to be looked at, from now on.
    #[must_use]
    pub fn rides_to_look_at(&self) -> watch::Receiver<Option<Id<Ride>>> {
        self.core().saved.subscribe()
    }

    /// The ride an earlier run has left to be looked at: the latest one that was noted, if
    /// its look is not made, it ended less than a day ago and the setting is on. A look
    /// that failed is tried once more in this way; one the rider stopped is not.
    pub fn ride_left_to_look_at(&self) -> Reply<Option<Id<Ride>>> {
        self.submit(|core| {
            let now = core.now();
            let rides = core.store.read(|reader| {
                if !reader.setting(&COACH_LOOKS_AT_RIDES)? {
                    return Ok(Vec::new());
                }
                reader.rides_between(now.date().saturating_sub(2.days()), now.date())
            })?;
            let noted = rides.into_iter().filter(|ride| ride.data.look.is_some());
            let latest = noted.max_by_key(|ride| ride.data.facts.started_at);
            Ok(latest
                .filter(|ride| {
                    let facts = &ride.data.facts;
                    let ran = SignedDuration::from_secs(facts.elapsed_s.into());
                    let ended = facts
                        .started_at
                        .saturating_add(ran)
                        .unwrap_or(facts.started_at);
                    let is_open = ride.data.look.as_ref().is_some_and(|look| {
                        matches!(look.state, LookState::Pending | LookState::Failed)
                    });
                    is_open && now.timestamp().duration_since(ended) < FRESH
                })
                .map(|ride| ride.id))
        })
    }

    /// What the chat needs of a ride to look at it; none if it is gone.
    pub fn ride_to_look_at(&self, id: Id<Ride>) -> Reply<Option<RideToLookAt>> {
        self.submit(move |core| {
            Ok(core.store.read(|reader| {
                let Some(ride) = reader.find(id)? else {
                    return Ok(None);
                };
                let conversation = ride.data.look.as_ref().and_then(|look| look.conversation);
                let conversation = match conversation {
                    Some(id) => reader.find(id)?.map(|record| record.id),
                    None => None,
                };
                Ok(Some(RideToLookAt {
                    title: ride.data.title().to_owned(),
                    date: ride.data.facts.date,
                    conversation,
                }))
            })?)
        })
    }

    /// Keeps where the look at a ride stands; none takes it off the ride. A ride that is
    /// gone is left so.
    pub fn set_ride_look(
        &self,
        id: Id<Ride>,
        look: Option<(LookState, String, Option<Id<Conversation>>)>,
    ) -> Reply<()> {
        self.submit(move |core| {
            let at = core.now().timestamp();
            core.store.write(|writer| {
                if writer.find(id)?.is_none() {
                    return Ok(());
                }
                let look = look.map(|(state, text, conversation)| RideLook {
                    state,
                    text,
                    at,
                    conversation,
                });
                writer.set_ride_look(id, look)?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Begins the conversation in which a ride is looked at.
    pub fn start_look_conversation(
        &self,
        ride: Id<Ride>,
        title: impl Into<String>,
    ) -> Reply<Id<Conversation>> {
        let title = title.into();
        self.submit(move |core| {
            let conversation = Conversation {
                title,
                backend_session: None,
                ride: Some(ride),
                told: None,
            };
            let record = core
                .store
                .write(|writer| writer.insert(Source::App, conversation))?;
            Ok(record.id)
        })
    }

    /// Whether the coach works where nobody is there to answer him: a proposal of his then
    /// does not wait.
    #[must_use]
    pub fn coach_is_unattended(&self) -> bool {
        self.core()
            .unattended
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Says whether he does.
    pub fn set_coach_unattended(&self, unattended: bool) {
        let core = self.core();
        core.unattended
            .store(unattended, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_one_plain_paragraph() {
        let answer =
            "## Your ride\n\n**Well ridden:** you held `200 W`\n- through all.\n\nDetails.";
        assert_eq!(
            look_text(answer),
            "Well ridden: you held 200 W through all."
        );
        assert_eq!(look_text(""), "");
        let long = format!("A short one. {}", "very ".repeat(100));
        assert_eq!(look_text(&long), "A short one.");
    }
}
