//! Whether a ride that was taken in from a file was a planned session.
//!
//! The app asks where the day leaves no doubt: a ride from a file that fulfils no session,
//! on a day with one session still to do and no other such ride. It never links by itself.
//! The question is derived from the store each time; what the rider has ticked or closed
//! lasts as long as the app, what he has refused is kept with the ride.

use std::collections::{BTreeMap, BTreeSet};

use coach_core::model::{Id, PlannedSession, Record, Ride, RideOrigin, SessionStatus};
use coach_store::imports::ImportNote;
use coach_store::{Reader, Writer};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::calendar::{Moved, make_move};
use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::ride::{in_hand, write_sparing};
use crate::view::format::day;
use crate::wire::Span;

/// A ride and the session it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RideLink {
    /// The ride.
    pub ride: Id<Ride>,
    /// The session.
    pub session: Id<PlannedSession>,
}

/// What the rider did with the question in this run.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    unticked: BTreeSet<Id<Ride>>,
    /// Closed: asked again when the app is started again.
    put_off: BTreeSet<Id<Ride>>,
}

/// The question whether rides were planned sessions.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkQuestionState {
    /// The question, while there is one.
    pub question: Option<LinkQuestion>,
}

/// The question, of one ride or of several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkQuestion {
    /// Which ride it is, where it is one: "Imported ride · Sat 2 Jan · 2 h 31".
    pub caption_text: Option<String>,
    /// "Was this Long ride, Zone 2?", "Were these your planned sessions?".
    pub title_text: String,
    /// A line for each ride, where they are several; none for one.
    pub rows: Vec<LinkRow>,
    /// Links those that are ticked, and takes the others as refused.
    pub link: Offer,
    /// That it was not, where it is one ride.
    pub refuse: Option<Offer>,
    /// Closes it until the app is started again.
    pub put_off: Offer,
}

/// A ride and its session in the question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkRow {
    /// The ride.
    pub ride: Id<Ride>,
    /// "Tue 29 Dec · 1 h 12".
    pub ride_text: String,
    /// The session's name.
    pub session_text: String,
    /// It is to be linked.
    pub is_ticked: bool,
    /// Ticks it, or takes the tick away.
    pub tick: Offer,
}

/// A ride from a file that may have been a session, and that session.
struct Pair {
    ride: Record<Ride>,
    session: Record<PlannedSession>,
}

/// The rides to ask about, the oldest first.
fn pairs(core: &Core, reader: &Reader<'_>) -> Result<Vec<Pair>, coach_store::Error> {
    let ridden = in_hand(core);
    let mut days: BTreeMap<Date, Vec<Record<PlannedSession>>> = BTreeMap::new();
    for session in reader.all::<PlannedSession>()? {
        if session.data.status == SessionStatus::Planned && !ridden.contains(&session.id) {
            days.entry(session.data.date).or_default().push(session);
        }
    }
    days.retain(|_, sessions| sessions.len() == 1);
    let (Some(first), Some(last)) = (days.keys().next(), days.keys().next_back()) else {
        return Ok(Vec::new());
    };
    let mut rides: BTreeMap<Date, Vec<Record<Ride>>> = BTreeMap::new();
    for ride in reader.rides_between(*first, *last)? {
        let data = &ride.data;
        if data.origin == RideOrigin::Import
            && !data.link_refused
            && days.contains_key(&data.facts.date)
            && reader.session_of_ride(ride.id)?.is_none()
        {
            rides.entry(data.facts.date).or_default().push(ride);
        }
    }
    let pairs = rides.into_iter().filter_map(|(date, mut rides)| {
        let ride = rides.pop().filter(|_| rides.is_empty())?;
        let session = days.remove(&date)?.pop()?;
        Some(Pair { ride, session })
    });
    Ok(pairs.collect())
}

/// "Sat 2 Jan · 2 h 31".
fn which(ride: &Ride) -> String {
    let time = Span::length(std::time::Duration::from_secs(ride.facts.timer_s.into()));
    format!("{} · {}", day(ride.facts.date), time.text)
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> crate::error::Result<LinkQuestionState> {
    let mut pairs = pairs(core, reader)?;
    let memory = lock(&core.links);
    pairs.retain(|pair| !memory.put_off.contains(&pair.ride.id));
    if pairs.is_empty() {
        return Ok(LinkQuestionState::default());
    }
    let is_ticked = |pair: &Pair| !memory.unticked.contains(&pair.ride.id);
    let is_one = pairs.len() == 1;
    let rows: Vec<LinkRow> = pairs
        .iter()
        .filter(|_| !is_one)
        .map(|pair| {
            let ticked = is_ticked(pair);
            let tick = Command::TickLink {
                ride: pair.ride.id,
                is_ticked: !ticked,
            };
            LinkRow {
                ride: pair.ride.id,
                ride_text: which(&pair.ride.data),
                session_text: pair.session.data.title.clone(),
                is_ticked: ticked,
                tick: Offer::new(Action::Choose, "", tick),
            }
        })
        .collect();
    let chosen: Vec<RideLink> = pairs
        .iter()
        .filter(|pair| is_one || is_ticked(pair))
        .map(|pair| RideLink {
            ride: pair.ride.id,
            session: pair.session.id,
        })
        .collect();
    let all: Vec<Id<Ride>> = pairs.iter().map(|pair| pair.ride.id).collect();
    let refused = all
        .iter()
        .filter(|ride| !chosen.iter().any(|link| link.ride == **ride))
        .copied()
        .collect();
    let label = match (is_one, chosen.len()) {
        (true, _) => "Link".to_owned(),
        (false, 0) => "None of them".to_owned(),
        (false, count) => format!("Link {count}"),
    };
    let (caption_text, title_text) = match pairs.first().filter(|_| is_one) {
        Some(pair) => (
            Some(format!("Imported ride · {}", which(&pair.ride.data))),
            format!("Was this {}?", pair.session.data.title),
        ),
        None => (None, "Were these your planned sessions?".to_owned()),
    };
    let link = Command::LinkRides {
        links: chosen,
        refused,
    };
    let refuse = is_one.then(|| {
        let command = Command::LinkRides {
            links: Vec::new(),
            refused: all.clone(),
        };
        Offer::new(Action::No, "No", command)
    });
    let put_off = Command::PutOffLink { rides: all };
    Ok(LinkQuestionState {
        question: Some(LinkQuestion {
            caption_text,
            title_text,
            rows,
            link: Offer::new(Action::Link, label, link),
            refuse,
            put_off: Offer::new(Action::PutAway, "Not now", put_off),
        }),
    })
}

/// The name a ride has of its own: that of the file it came from does not count, so
/// that a ride which was a session goes by the session's name.
pub(crate) fn own_name<'a>(core: &Core, ride: &'a Ride) -> Option<&'a str> {
    let title = ride.annotations.title.as_deref()?;
    (file_name(core, ride).as_deref() != Some(title)).then_some(title)
}

/// What the file of an imported ride called it.
pub(crate) fn file_name(core: &Core, ride: &Ride) -> Option<String> {
    let is_import = ride.origin == RideOrigin::Import;
    is_import
        .then(|| ImportNote::of(&core.store.ride_dir(ride))?.title)
        .flatten()
}

/// What the bar says of rides that were linked: "Linked to Long ride, Zone 2 · moved to
/// Sun 3", "Linked 2 rides". To be read before they are.
fn said(reader: &Reader<'_>, links: &[RideLink]) -> Result<String, coach_store::Error> {
    let [link] = links else {
        return Ok(format!("Linked {} rides", links.len()));
    };
    let session = reader.get(link.session)?.data;
    let date = reader.get(link.ride)?.data.facts.date;
    let moved = match session.date == date {
        true => String::new(),
        false => format!(" · moved to {}", crate::calendar::short_day(date)),
    };
    Ok(format!("Linked to {}{moved}", session.title))
}

impl App {
    /// The question whether rides were planned sessions.
    #[must_use]
    pub fn link_question(&self) -> Watch<LinkQuestionState> {
        self.core().states.link_question.watch()
    }

    /// Says which rides were which sessions, and which were none. Answers with how to
    /// take the links back.
    pub fn link_rides(&self, links: Vec<RideLink>, refused: Vec<Id<Ride>>) -> Reply<Option<Moved>> {
        self.submit(move |core| {
            let change = |writer: &mut Writer<'_>| {
                for link in &links {
                    let session = writer.get(link.session)?.data;
                    let is_taken = writer.session_of_ride(link.ride)?.is_some();
                    if session.status != SessionStatus::Planned || is_taken {
                        return Err(coach_store::Error::CannotLink);
                    }
                    writer.fulfil_session(link.session, link.ride)?;
                }
                for &ride in &refused {
                    writer.refuse_link(ride)?;
                }
                Ok(())
            };
            let Some(first) = links.first() else {
                write_sparing(core, change)?;
                return Ok(None);
            };
            let text = core.store.read(|reader| Ok(said(reader, &links)))??;
            make_move(core, first.session.to_string(), text, change)
        })
    }

    /// Parts a ride and the session it was said to be: the session is to do again, on
    /// the day it was on before. He is not asked about the ride again.
    pub fn unlink_ride(&self, ride: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            write_sparing(core, |writer| {
                if let Some(session) = writer.session_of_ride(ride)? {
                    writer.edit(session.id, PlannedSession::release_ride)?;
                    writer.refuse_link(ride)?;
                }
                Ok(())
            })
        })
    }

    /// Ticks a ride in the question, or takes the tick away.
    pub fn tick_link(&self, ride: Id<Ride>, is_ticked: bool) -> Reply<()> {
        self.submit(move |core| {
            // The lock is let go before the question is made again, which takes it.
            {
                let unticked = &mut lock(&core.links).unticked;
                match is_ticked {
                    true => unticked.remove(&ride),
                    false => unticked.insert(ride),
                };
            }
            core.show_link_question();
            Ok(())
        })
    }

    /// Closes the question about these rides until the app is started again.
    pub fn put_off_link(&self, rides: Vec<Id<Ride>>) -> Reply<()> {
        self.submit(move |core| {
            lock(&core.links).put_off.extend(rides);
            core.show_link_question();
            Ok(())
        })
    }
}
