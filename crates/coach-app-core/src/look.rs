//! The coach's look at a ride, which he takes by himself once the ride is saved: which
//! rides are looked at, what of it is kept with the ride and what the rider is shown. The
//! turn in which he looks is run by the chat (`coach-chat`), which also writes the
//! conversation it is made in.

use coach_core::model::settings::{
    COACH_LOOKS_AT_RIDES, COACH_LOOKS_WITH_KEYS, COACH_PROVIDER, is_key_provider,
};
use coach_core::model::{Conversation, Id, LookState, Record, Ride, RideLook, RideOrigin, Source};
use coach_store::{Reader, Writer};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ToSpan as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::watch;

use crate::app::{App, Core, lock};
use crate::coach::{CoachLine, shortened};
use crate::error::Result;
use crate::reply::Reply;
use crate::ride_link;
use crate::system::CoachConnection;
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
/// The same, where why follows.
const NOT_LOOKED_BECAUSE: &str = "Your coach could not look at this ride:";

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
    /// That it was not made for want of a coach: to be installed, or signed in to, in
    /// Settings > Coach.
    pub wants_settings: bool,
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
    /// Whether its look is still to be made.
    pub is_pending: bool,
    /// Whether it ended less than a day ago: only then is it looked at by itself.
    pub is_fresh: bool,
    /// When it ended, in words: "Tue 22 Dec, 18:41".
    pub ended_text: String,
}

/// What an earlier run has left of its looks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftToLookAt {
    /// The ride that is to be looked at, if one is.
    pub ride: Option<Id<Ride>>,
    /// The conversations of the looks that are not made after all.
    pub given_up: Vec<Id<Conversation>>,
}

/// When a ride ended.
fn ended(ride: &Ride) -> Timestamp {
    let started = ride.facts.started_at;
    let ran = SignedDuration::from_secs(ride.facts.elapsed_s.into());
    started.saturating_add(ran).unwrap_or(started)
}

fn is_fresh(ride: &Ride, now: Timestamp) -> bool {
    now.duration_since(ended(ride)) < FRESH
}

/// Whether the coach looks at a ride by itself: the one place that says so. With a coach
/// that a subscription pays it is the rider's switch; with one that his key pays it is off
/// unless he turned it on for that provider.
pub(crate) fn looks_by_itself(
    reader: &Reader<'_>,
) -> std::result::Result<bool, coach_store::Error> {
    let provider = reader.setting(&COACH_PROVIDER)?;
    if is_key_provider(&provider) {
        let turned_on = reader.setting(&COACH_LOOKS_WITH_KEYS)?;
        return Ok(turned_on.split_whitespace().any(|one| one == provider));
    }
    reader.setting(&COACH_LOOKS_AT_RIDES)
}

/// Takes the looks that wait off their rides where none are made; says their conversations.
pub(crate) fn drop_unless_looking(
    writer: &mut Writer<'_>,
) -> std::result::Result<Vec<Id<Conversation>>, coach_store::Error> {
    if looks_by_itself(writer)? {
        return Ok(Vec::new());
    }
    drop_pending(writer)
}

/// Takes the looks that are still to be made off their rides; says their conversations.
fn drop_pending(
    writer: &mut Writer<'_>,
) -> std::result::Result<Vec<Id<Conversation>>, coach_store::Error> {
    let mut conversations = Vec::new();
    for ride in writer.all::<Ride>()? {
        if let Some(look) = &ride.data.look
            && look.state == LookState::Pending
        {
            conversations.extend(look.conversation);
            writer.set_ride_look(ride.id, None)?;
        }
    }
    Ok(conversations)
}

fn command(value: Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(command) => Some(command),
        _ => None,
    }
}

/// The look as the page of the ride shows it; none if none was ever wanted, or if it was
/// not made and rides are not looked at.
pub(crate) fn shown(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Ride>,
) -> Result<Option<CoachLook>> {
    let Some(look) = &record.data.look else {
        return Ok(None);
    };
    // A look that was made is the rider's, whatever he chooses later.
    if look.state != LookState::Ready && !looks_by_itself(reader)? {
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
            command(json!({"open": {"conversation": id, "asked": true}}))
        }
        _ => None,
    };
    Ok(Some(CoachLook {
        state,
        text: (state == LookWord::Ready).then(|| look.text.clone()),
        problem_text: is_failed.then(|| not_looked(core, record.id)),
        wants_settings: is_failed
            && matches!(
                core.states.system.latest().coach,
                CoachConnection::NotInstalled | CoachConnection::NotSignedIn
            ),
        retry: if is_failed {
            command(json!({"look_again": {"ride": record.id}}))
        } else {
            None
        },
        ask,
    }))
}

/// Why there is no look at a ride, as far as that is known, and what to do about it; and
/// that it was tried again, if the rider asked.
fn not_looked(core: &Core, ride: Id<Ride>) -> String {
    let why = match &core.states.system.latest().coach {
        CoachConnection::NotInstalled => format!(
            "{NOT_LOOKED_BECAUSE} the coach is not installed. Install it and sign in, in \
             Settings > Coach."
        ),
        CoachConnection::NotSignedIn => format!(
            "{NOT_LOOKED_BECAUSE} you are not signed in to Claude. Sign in, in Settings > \
             Coach."
        ),
        CoachConnection::Failed(why) => format!("{NOT_LOOKED} {why}"),
        CoachConnection::Unknown | CoachConnection::Ready => NOT_LOOKED.to_owned(),
    };
    match lock(&core.tried_again).get(&ride) {
        Some(at) => format!("Tried again at {}. {why}", at.strftime("%H:%M")),
        None => why,
    }
}

/// The latest look that is made, for the coach's line on the home page.
pub(crate) fn line(core: &Core, reader: &Reader<'_>) -> Result<Option<CoachLine>> {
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
        let is_wanted = looks_by_itself(writer)?
            && ride.origin == RideOrigin::App
            && ride.facts.timer_s >= SHORTEST_LOOKED_AT_S
            && is_fresh(&ride, at)
            && ride.look.is_none();
        if is_wanted {
            let look = RideLook {
                state: LookState::Pending,
                text: String::new(),
                at,
                conversation: None,
                retried: false,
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

    /// Changes each time a ride is deleted.
    #[must_use]
    pub fn rides_deleted(&self) -> watch::Receiver<u64> {
        self.core().deleted.subscribe()
    }

    /// What an earlier run has left to be looked at, taken up as it is to be at a start.
    ///
    /// The latest ride that was noted is looked at, if it ended less than a day ago and its
    /// look is pending, or failed and was not tried again yet. Every other look that is
    /// pending is not made any more: it becomes a failed one, which the rider can ask for.
    /// With the setting off, the pending ones are taken off.
    pub fn ride_left_to_look_at(&self) -> Reply<LeftToLookAt> {
        self.submit(|core| {
            let at = core.now().timestamp();
            Ok(core.store.write(|writer| {
                if !looks_by_itself(writer)? {
                    let given_up = drop_pending(writer)?;
                    return Ok(LeftToLookAt {
                        ride: None,
                        given_up,
                    });
                }
                let rides = writer.all::<Ride>()?;
                let noted = rides.iter().filter(|ride| ride.data.look.is_some());
                let latest = noted.max_by_key(|ride| ride.data.facts.started_at);
                let chosen = latest.filter(|ride| {
                    let is_open = ride.data.look.as_ref().is_some_and(|look| {
                        look.state == LookState::Pending
                            || look.state == LookState::Failed && !look.retried
                    });
                    is_open && is_fresh(&ride.data, at)
                });
                let chosen = chosen.map(|ride| ride.id);
                let mut left = LeftToLookAt {
                    ride: chosen,
                    given_up: Vec::new(),
                };
                for ride in rides {
                    let Some(mut look) = ride.data.look else {
                        continue;
                    };
                    if chosen == Some(ride.id) {
                        if look.state == LookState::Failed {
                            look.state = LookState::Pending;
                            look.retried = true;
                            look.at = at;
                            writer.set_ride_look(ride.id, Some(look))?;
                        }
                    } else if look.state == LookState::Pending {
                        left.given_up.extend(look.conversation);
                        look.state = LookState::Failed;
                        look.retried = true;
                        look.at = at;
                        writer.set_ride_look(ride.id, Some(look))?;
                    }
                }
                Ok(left)
            })?)
        })
    }

    /// Takes every look that is still to be made off its ride, as when the rider switches
    /// looking off; says their conversations.
    pub fn drop_pending_looks(&self) -> Reply<Vec<Id<Conversation>>> {
        self.submit(|core| Ok(core.store.write(drop_pending)?))
    }

    /// What the chat needs of a ride to look at it; none if it is gone.
    pub fn ride_to_look_at(&self, id: Id<Ride>) -> Reply<Option<RideToLookAt>> {
        self.submit(move |core| {
            let now = core.now().timestamp();
            Ok(core.store.read(|reader| {
                let Some(ride) = reader.find(id)? else {
                    return Ok(None);
                };
                let look = ride.data.look.as_ref();
                let conversation = look.and_then(|look| look.conversation);
                let conversation = match conversation {
                    Some(id) => reader.find(id)?.map(|record| record.id),
                    None => None,
                };
                Ok(Some(RideToLookAt {
                    title: ride_link::shown_name(core, reader, &ride)?,
                    date: ride.data.facts.date,
                    conversation,
                    is_pending: look.is_some_and(|look| look.state == LookState::Pending),
                    is_fresh: is_fresh(&ride.data, now),
                    ended_text: core.moment_text(ended(&ride.data).as_millisecond()),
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
                let Some(ride) = writer.find(id)? else {
                    return Ok(());
                };
                let retried = ride.data.look.is_some_and(|look| look.retried);
                let look = look.map(|(state, text, conversation)| RideLook {
                    state,
                    text,
                    at,
                    conversation,
                    retried,
                });
                writer.set_ride_look(id, look)?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Notes that the look at a ride was not made for want of a coach to ask: it counts as
    /// not tried, so the app makes it once the coach can be asked, here or at a later start.
    pub fn keep_the_look_for_the_coach(&self, id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                let look = writer.find(id)?.and_then(|ride| ride.data.look);
                if let Some(mut look) = look {
                    look.retried = false;
                    writer.set_ride_look(id, Some(look))?;
                }
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Notes that the app is not to try the look at a ride again by itself.
    pub fn leave_the_look_to_the_rider(&self, id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                let look = writer.find(id)?.and_then(|ride| ride.data.look);
                if let Some(mut look) = look {
                    look.retried = true;
                    writer.set_ride_look(id, Some(look))?;
                }
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Notes that the rider has asked for the look at a ride again.
    pub fn note_the_look_asked_again(&self, id: Id<Ride>) {
        let at = self.core().now();
        lock(&self.core().tried_again).insert(id, at);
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
                taken_up: false,
            };
            let record = core
                .store
                .write(|writer| writer.insert(Source::App, conversation))?;
            Ok(record.id)
        })
    }

    /// Whether the coach works where nobody is there to answer him: a proposal of his then
    /// does not wait, and no change of his is carried out without asking.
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
