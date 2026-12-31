//! The quick starts: a free ride, a race and a workout, each offering what was chosen last.
//!
//! What was chosen last is not kept by itself: it is read from the rides that are recorded,
//! with what each was started as ([`RideContext`]). So a ride that is discarded or deleted
//! stops counting, and a world or route that is gone gives way to the ride before it.

use std::fs::File;
use std::io::BufReader;
use std::sync::Arc;

use coach_core::course::Course;
use coach_core::model::{CourseInfo, Record};
use coach_core::model::{LastRace, LibraryWorkout, Ride, RideOrigin};
use coach_core::workout::Workout;
use coach_record::journal::JournalReader;
use coach_record::store::RideDir;
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use super::HomeLayout;
use crate::app::{Core, Rider};
use crate::command::Command;
use crate::context::{CourseChoice, RideContext};
use crate::error::Result;
use crate::ftp_test::FtpProtocol;
use crate::offer::{Action, Offer};
use crate::prepare::FLAT_ROAD;
use crate::prepare::{Place, RideChoice, flat_lap, imported};
use crate::race_setup;
use crate::route_preview::RoutePreview;
use crate::view::format::day;
use crate::view::strip::Block;
use crate::worlds;

/// Which of the three a quick start is, and which kind of ride was ridden last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickKind {
    /// A ride without targets.
    Free,
    /// A race.
    Race,
    /// A workout with targets.
    Workout,
}

/// A way into a ride with what was chosen last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickStart {
    /// Which.
    pub kind: QuickKind,
    /// That in words: "Free ride".
    pub label: String,
    /// The world, route or workout.
    pub title: String,
    /// Its figures in a line: "14.4 km · 429 m ↑".
    pub facts_text: String,
    /// Where it comes from: "Last ridden Wed 23 Dec", "Saved race".
    pub note_text: Option<String>,
    /// A still picture of the world; none for a route without a world and for a workout.
    pub picture_path: Option<String>,
    /// The road, for its map; none for the flat road and for a workout.
    pub preview: Option<Arc<RoutePreview>>,
    /// The shape of the workout; empty for the others.
    pub blocks: Arc<[Block]>,
    /// Chooses it for a ride; none if there is nothing to ride.
    pub ride: Option<Offer>,
    /// Another one.
    pub choose: Offer,
}

/// The road of a place, as it is shown.
struct Road {
    title: String,
    picture_path: Option<String>,
    preview: Option<Arc<RoutePreview>>,
    course: Arc<Course>,
}

/// The road of a place; none if it is not there any more.
fn road(core: &Core, place: &Place) -> Option<Road> {
    match place {
        Place::Numbers => Some(Road {
            title: FLAT_ROAD.to_owned(),
            picture_path: None,
            preview: None,
            course: flat_lap().ok()?.course,
        }),
        Place::World(world) => {
            let (card, loaded) = worlds::find(core, world)?;
            Some(Road {
                title: card.name,
                picture_path: card.picture,
                preview: Some(loaded.preview()),
                course: loaded.course,
            })
        }
        Place::Course(CourseChoice::Library(id)) => {
            let (title, course, preview) = imported(core, *id).ok()?;
            Some(Road {
                title,
                picture_path: None,
                preview: Some(preview),
                course,
            })
        }
        // Only development tools make roads up.
        Place::Course(CourseChoice::MadeUp(_)) => None,
    }
}

/// Where a ride went, as a place to choose; none if that is gone.
fn place_of(core: &Core, reader: &Reader<'_>, context: &RideContext) -> Result<Option<Place>> {
    Ok(match (&context.course, &context.world) {
        (Some(CourseChoice::Library(id)), _) => reader
            .find::<CourseInfo>(*id)?
            .map(|_| Place::Course(CourseChoice::Library(*id))),
        (Some(CourseChoice::MadeUp(_)), _) => None,
        (None, Some(world)) => worlds::card_of(core, world).map(|card| Place::World(card.id)),
        (None, None) => Some(Place::Numbers),
    })
}

/// Whether the journal of a ride begins as that of a race: a race that ended at once has no
/// result, and would else pass for a free ride.
fn was_race(dir: &RideDir) -> bool {
    let Ok(file) = File::open(dir.journal_path()) else {
        return false;
    };
    let journal = JournalReader::new(BufReader::new(file));
    journal.is_ok_and(|journal| journal.header().race.is_some())
}

/// The way to ride a ride again, as what it was and where it went; none for a ride of
/// elsewhere, an FTP test, a workout that is no longer in the library, a road or a world
/// that is gone, and a race with none saved.
pub(crate) fn again(core: &Core, reader: &Reader<'_>, ride: &Ride) -> Result<Option<Offer>> {
    if ride.origin != RideOrigin::App {
        return Ok(None);
    }
    let dir = core.store.ride_dir(ride);
    let Some(context) = RideContext::of(&dir) else {
        return Ok(None);
    };
    let Some(place) = place_of(core, reader, &context)? else {
        return Ok(None);
    };
    let facts = &ride.facts;
    let (action, choice) = if facts.race.is_some() || (facts.workout.is_none() && was_race(&dir)) {
        if reader.last_race()?.is_none() {
            return Ok(None);
        }
        (Action::RideRace, RideChoice::Race)
    } else if let Some(workout) = &context.workout {
        if FtpProtocol::of(workout).is_some() {
            return Ok(None);
        }
        let library = reader.all::<LibraryWorkout>()?;
        match library.iter().find(|kept| kept.data.workout == *workout) {
            Some(kept) => (Action::Ride, RideChoice::Workout(kept.id)),
            None => return Ok(None),
        }
    } else if facts.workout.is_some() {
        return Ok(None);
    } else {
        (Action::RideFree, RideChoice::Free)
    };
    Ok(Some(choosing(action, "Ride it again", choice, &place)))
}

/// What was ridden, or what is offered if nothing was.
struct Chosen {
    place: Place,
    /// The day it was last ridden.
    ridden: Option<jiff::civil::Date>,
    /// For the workout tile.
    workout: Option<Workout>,
}

/// The last ride of each kind, and which kind was ridden last.
#[derive(Default)]
struct Last {
    free: Option<Chosen>,
    race: Option<Chosen>,
    workout: Option<Chosen>,
    kind: Option<QuickKind>,
}

impl Last {
    /// From the rides of this app, the latest first. A test and an imported ride say nothing.
    fn of(core: &Core, rides: &[Record<Ride>]) -> Result<Self> {
        let mut last = Self::default();
        let ours = rides
            .iter()
            .filter(|ride| ride.data.origin == RideOrigin::App);
        for record in ours {
            if last.free.is_some() && last.race.is_some() && last.workout.is_some() {
                break;
            }
            last.take(core, &record.data)?;
        }
        Ok(last)
    }

    fn take(&mut self, core: &Core, ride: &Ride) -> Result<()> {
        let facts = &ride.facts;
        let dir = core.store.ride_dir(ride);
        // What the numbers of the ride say, before its files are opened.
        let kind = if facts.race.is_some() {
            QuickKind::Race
        } else if facts.workout.is_some() {
            QuickKind::Workout
        } else if self.free.is_none() || self.kind.is_none() {
            if was_race(&dir) {
                QuickKind::Race
            } else {
                QuickKind::Free
            }
        } else {
            return Ok(());
        };
        let slot = match kind {
            QuickKind::Free => &self.free,
            QuickKind::Race => &self.race,
            QuickKind::Workout => &self.workout,
        };
        if slot.is_some() && self.kind.is_some() {
            return Ok(());
        }
        let Some(context) = RideContext::of(&dir) else {
            return Ok(());
        };
        let is_test = |workout: &Workout| FtpProtocol::of(workout).is_some();
        let workout = context.workout.as_ref().filter(|workout| !is_test(workout));
        if kind == QuickKind::Workout && workout.is_none() {
            return Ok(());
        }
        self.kind.get_or_insert(kind);
        let place = core
            .store
            .read(|reader| Ok(place_of(core, reader, &context)))??;
        let Some(place) = place else {
            return Ok(());
        };
        let chosen = Chosen {
            place,
            ridden: Some(facts.date),
            workout: workout.filter(|_| kind == QuickKind::Workout).cloned(),
        };
        match kind {
            QuickKind::Free => self.free.get_or_insert(chosen),
            QuickKind::Race => self.race.get_or_insert(chosen),
            QuickKind::Workout => self.workout.get_or_insert(chosen),
        };
        Ok(())
    }
}

/// The world with the least climbing per length, to begin with; the flat road without worlds.
fn flattest(core: &Core) -> Place {
    let per_km = |climb_m: f64, length_m: f64| climb_m / length_m;
    worlds::all(core)
        .into_iter()
        .map(|(card, _)| (per_km(card.climb_m, card.length_m), card.id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Place::Numbers, |(_, id)| Place::World(id))
}

/// The offer that chooses a ride and where it goes in one command.
fn choosing(action: Action, label: &str, ride: RideChoice, place: &Place) -> Offer {
    let command = Command::Choose {
        ride,
        place: Some(place.clone()),
    };
    Offer::new(action, label, command)
}

fn ridden_text(ridden: Option<jiff::civil::Date>) -> Option<String> {
    ridden.map(|date| format!("Last ridden {}", day(date)))
}

fn free(core: &Core, chosen: Option<Chosen>, flat: &Place) -> QuickStart {
    let (place, ridden) = match chosen {
        Some(chosen) => (chosen.place, chosen.ridden),
        None => (flat.clone(), None),
    };
    let found = road(core, &place);
    let (title, facts_text, picture_path, preview) = match found {
        Some(Road {
            title,
            picture_path,
            preview,
            ..
        }) => {
            let facts = preview
                .as_ref()
                .map_or_else(|| "Level".to_owned(), |preview| preview.facts_text.clone());
            (title, facts, picture_path, preview)
        }
        None => (FLAT_ROAD.to_owned(), String::new(), None, None),
    };
    QuickStart {
        kind: QuickKind::Free,
        label: "Free ride".to_owned(),
        title,
        facts_text,
        note_text: ridden_text(ridden)
            .or_else(|| (place == *flat).then(|| "A flat one to start".to_owned())),
        picture_path,
        preview,
        blocks: Arc::default(),
        ride: Some(choosing(Action::RideFree, "Ride", RideChoice::Free, &place)),
        choose: choosing(Action::ChangePlace, "Change…", RideChoice::Free, &place),
    }
}

fn race(core: &Core, chosen: Option<Chosen>, flat: &Place) -> Result<QuickStart> {
    let place = chosen.map_or_else(|| flat.clone(), |chosen| chosen.place);
    let kept = core.store.read(|reader| reader.last_race())?;
    let is_saved = kept.is_some();
    let last = kept.unwrap_or_else(|| LastRace::first(None));
    let (title, facts_text, picture_path, preview) = match road(core, &place) {
        Some(road) => (
            road.title,
            race_setup::summary(road.course, &last),
            road.picture_path,
            road.preview,
        ),
        None => (FLAT_ROAD.to_owned(), String::new(), None, None),
    };
    Ok(QuickStart {
        kind: QuickKind::Race,
        label: "Race".to_owned(),
        title,
        facts_text,
        note_text: is_saved.then(|| "Saved race".to_owned()),
        picture_path,
        preview,
        blocks: Arc::default(),
        ride: Some(choosing(Action::RideRace, "Race", RideChoice::Race, &place)),
        choose: choosing(Action::NewRace, "New race…", RideChoice::Race, &place),
    })
}

fn workout(core: &Core, rider: &Rider, chosen: Option<Chosen>) -> QuickStart {
    let judge = rider.judge();
    let first = core.states.library.watch().latest();
    let (workout, ride, place, ridden) = match chosen {
        Some(Chosen {
            place,
            ridden,
            workout: Some(workout),
        }) => {
            let ride = RideChoice::Given(Box::new(workout.clone()));
            (Some(workout), Some(ride), place, ridden)
        }
        // The first of the library, those of the rider before the others.
        _ => match first.workouts.first() {
            Some(card) => {
                let ride = RideChoice::Workout(card.id);
                let workout = core
                    .store
                    .read(|reader| reader.find(card.id))
                    .ok()
                    .flatten()
                    .map(|record| record.data.workout);
                (workout, Some(ride), Place::Numbers, None)
            }
            None => (None, None, Place::Numbers, None),
        },
    };
    let preview = workout
        .as_ref()
        .map(|workout| core.preview(workout, &judge));
    let load = preview
        .as_ref()
        .and_then(|preview| preview.load)
        .map(|load| format!("load {}", crate::view::format::whole(load)));
    let time = workout
        .as_ref()
        .map(|workout| crate::view::format::length(workout.duration()));
    let facts: Vec<String> = [time, load].into_iter().flatten().collect();
    QuickStart {
        kind: QuickKind::Workout,
        label: "Workout".to_owned(),
        title: workout.as_ref().map_or_else(
            || "No workout yet".to_owned(),
            |workout| workout.name.clone(),
        ),
        facts_text: facts.join(" · "),
        note_text: match ridden_text(ridden) {
            _ if judge.ftp.is_none() && workout.is_some() => {
                Some("Targets need your FTP".to_owned())
            }
            ridden => ridden,
        },
        picture_path: None,
        preview: None,
        blocks: preview
            .map(|preview| Arc::clone(&preview.blocks))
            .unwrap_or_default(),
        ride: ride.map(|ride| choosing(Action::Ride, "Ride", ride, &place)),
        choose: Offer::to_ask(Action::ChooseWorkout, "Library…"),
    }
}

/// The three quick starts. Without a plan the button of the kind ridden last leads.
pub(super) fn load(
    core: &Core,
    rider: &Rider,
    rides: &[Record<Ride>],
    layout: HomeLayout,
) -> Result<Vec<QuickStart>> {
    let last = Last::of(core, rides)?;
    let kind = last.kind.unwrap_or(QuickKind::Free);
    let flat = flattest(core);
    let mut starts = vec![
        free(core, last.free, &flat),
        race(core, last.race, &flat)?,
        workout(core, rider, last.workout),
    ];
    if layout == HomeLayout::Ride
        && let Some(offer) = starts
            .iter_mut()
            .find(|start| start.kind == kind)
            .and_then(|start| start.ride.as_mut())
    {
        offer.is_advised = true;
    }
    Ok(starts)
}
