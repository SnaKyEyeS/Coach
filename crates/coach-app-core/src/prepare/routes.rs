//! The worlds and their routes, to choose from before a ride.
//!
//! A world is what is seen, a route is the road through it. Without a world there is the
//! plain screen, and the road is a flat one or that of an imported file.

use std::sync::Arc;

use coach_core::course::Course;
use coach_core::model::settings::ROUTE_SMOOTHING;
use coach_core::model::{CourseInfo, Id};
use serde::{Deserialize, Serialize};

use super::reach::{Pace, Reach};
use super::{Place, Prepared, RideChoice};
use crate::app::{Core, lock};
use crate::command::Command;
use crate::context::CourseChoice;
use crate::course::{self, UNREADABLE};
use crate::error::{AppError, Result};
use crate::library::remove_route;
use crate::offer::{Action, Offer};
use crate::route_preview::{ChosenRouteState, RoutePreview, ShownRoute};
use crate::worlds;

/// The identifier of the flat road.
const FLAT: &str = "flat";
const FLAT_NAME: &str = "Flat road";
const NO_WORLD: &str = "No world";
/// The identifier of the only route a world has today.
const MAIN: &str = "main";

/// Where the ride goes, by name: for the buttons that open the picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenPlace {
    /// The world; none for the plain screen.
    pub world_id: Option<String>,
    /// Its name; "No world" for the plain screen.
    pub world_name: String,
    /// The route.
    pub route_id: String,
    /// Its name.
    pub route_name: String,
}

/// The worlds and routes to choose from, while somebody looks at them: with their previews
/// they are large, and nobody else needs them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RoutePickerState {
    /// "No world" first; none while the picker is closed.
    pub worlds: Option<Arc<[WorldChoice]>>,
}

/// A world to ride in, or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldChoice {
    /// What it is chosen by; none for the plain screen.
    pub id: Option<String>,
    /// Its name; "No world" for the plain screen.
    pub name: String,
    /// It in a line.
    pub about_text: String,
    /// The path of a still picture of it; none if it has none.
    pub picture_path: Option<String>,
    /// Whether the ride goes there.
    pub is_chosen: bool,
    /// The routes through it, one at least.
    pub routes: Vec<RouteChoice>,
}

/// A route of a world, or without one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteChoice {
    /// What it is chosen by, within its world.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Where it comes from: "Imported GPX", "Virtual road".
    pub source_text: String,
    /// It in a sentence, if there is something to say that is not in the preview.
    pub about_text: Option<String>,
    /// What to show of it; none for the flat road, and for a file that cannot be read.
    pub preview: Option<Arc<RoutePreview>>,
    /// How far the workout that is chosen gets on it; none without a workout.
    pub reach: Option<Reach>,
    /// Whether the ride goes along it.
    pub is_chosen: bool,
    /// Chooses it, and its world.
    pub choose: Offer,
    /// Takes it out of the routes; none for one that is not the rider's.
    pub remove: Option<Offer>,
}

/// The previews of the imported routes: a file is read once.
#[derive(Default)]
pub(super) struct Previews {
    /// The smoothing they were read with.
    smoothing: i64,
    known: Vec<(Id<CourseInfo>, Option<Known>)>,
}

#[derive(Clone)]
struct Known {
    preview: Arc<RoutePreview>,
    course: Arc<Course>,
}

impl Previews {
    /// None if the file cannot be read.
    fn of(&mut self, core: &Core, id: Id<CourseInfo>) -> Option<Known> {
        if let Some((_, known)) = self.known.iter().find(|(known, _)| *known == id) {
            return known.clone();
        }
        let choice = CourseChoice::Library(id);
        let read = course::load(core, &choice);
        if let Err(error) = &read {
            course::unreadable(core, &choice, error);
        }
        let known = read.ok().map(|loaded| Known {
            preview: loaded.preview(),
            course: loaded.course,
        });
        self.known.push((id, known.clone()));
        known
    }
}

/// What makes this place the one of the ride.
fn choose(world_id: Option<&str>, route_id: &str, name: &str, is_chosen: bool) -> Offer {
    let command = Command::ChooseRoute {
        world_id: world_id.map(str::to_owned),
        route_id: route_id.to_owned(),
    };
    Offer {
        is_chosen,
        ..Offer::new(Action::Choose, name, command)
    }
}

/// What is known of the imported routes, read with the smoothing of now.
fn previewed<T>(core: &Core, look: impl FnOnce(&mut Previews) -> T) -> Result<T> {
    let smoothing = core.store.read(|reader| reader.setting(&ROUTE_SMOOTHING))?;
    // Not under the lock: reading a file takes a while.
    let mut previews = std::mem::take(&mut lock(&core.prepared).previews);
    if previews.smoothing != smoothing {
        previews.known.clear();
        previews.smoothing = smoothing;
    }
    let seen = look(&mut previews);
    lock(&core.prepared).previews = previews;
    Ok(seen)
}

/// An imported route: its name, its road, and what is shown of it.
pub(crate) fn imported(
    core: &Core,
    id: Id<CourseInfo>,
) -> Result<(String, Arc<Course>, Arc<RoutePreview>)> {
    let gone = || AppError::Conflict("This route is not there any more.".to_owned());
    let info = core
        .store
        .read(|reader| reader.find(id))?
        .ok_or_else(gone)?;
    let known = previewed(core, |previews| previews.of(core, id))?;
    let unreadable = || AppError::Conflict(UNREADABLE.to_owned());
    let known = known.ok_or_else(unreadable)?;
    Ok((info.data.name, known.course, known.preview))
}

/// Whether the route that was chosen has been removed.
pub(super) fn is_gone(core: &Core, chosen: &Place) -> Result<bool> {
    let Place::Course(CourseChoice::Library(id)) = chosen else {
        return Ok(false);
    };
    Ok(core.store.read(|reader| reader.find(*id))?.is_none())
}

/// The flat road and the imported routes.
fn without_world(core: &Core, chosen: &Place, pace: Option<&Pace>) -> Result<Vec<RouteChoice>> {
    let courses = core.store.read(|reader| reader.all::<CourseInfo>())?;
    let is_flat = *chosen == Place::Numbers;
    let mut routes = vec![RouteChoice {
        id: FLAT.to_owned(),
        name: FLAT_NAME.to_owned(),
        about_text: Some("Level and without an end.".to_owned()),
        preview: None,
        reach: pace.map(|pace| pace.reach(None)),
        is_chosen: is_flat,
        choose: choose(None, FLAT, FLAT_NAME, is_flat),
        source_text: "Plain road".to_owned(),
        remove: None,
    }];
    let known = previewed(core, |previews| {
        let is_there = |id: &Id<CourseInfo>| courses.iter().any(|course| course.id == *id);
        previews.known.retain(|(id, _)| is_there(id));
        let all = courses.iter().map(|course| previews.of(core, course.id));
        all.collect::<Vec<_>>()
    })?;
    for (stored, known) in courses.into_iter().zip(known) {
        let (id, name) = (stored.id.to_string(), stored.data.name);
        let is_chosen = *chosen == Place::Course(CourseChoice::Library(stored.id));
        let problem = known.is_none().then_some(UNREADABLE);
        routes.push(RouteChoice {
            reach: pace
                .zip(known.as_ref())
                .map(|(pace, known)| pace.reach(Some(&known.course))),
            preview: known.map(|known| known.preview),
            about_text: None,
            is_chosen,
            choose: choose(None, &id, &name, is_chosen).unless(problem),
            source_text: "Imported GPX".to_owned(),
            remove: Some(remove_route(stored.id, &name)),
            name,
            id,
        });
    }
    Ok(routes)
}

/// Where the ride goes: a course that was chosen as the ride itself comes first.
fn place(prepared: &Prepared) -> Place {
    match &prepared.choice {
        Some(RideChoice::Course(course)) => Place::Course(course.clone()),
        _ => prepared.place.clone(),
    }
}

/// Where the ride goes, by name; none if that is not there any more.
pub(super) fn chosen(core: &Core) -> Result<Option<ChosenPlace>> {
    let chosen = place(&lock(&core.prepared));
    let without_world = |route_id: String, route_name: String| ChosenPlace {
        world_id: None,
        world_name: NO_WORLD.to_owned(),
        route_id,
        route_name,
    };
    Ok(match &chosen {
        Place::Numbers => Some(without_world(FLAT.to_owned(), FLAT_NAME.to_owned())),
        Place::Course(course) => {
            // A made-up road is only made for development tools.
            let id = match course {
                CourseChoice::Library(id) => id.to_string(),
                CourseChoice::MadeUp(_) => "made_up".to_owned(),
            };
            course::name_of(core, course)?.map(|name| without_world(id, name))
        }
        Place::World(world) => worlds::card_of(core, world).map(|card| ChosenPlace {
            world_id: Some(card.id),
            route_id: MAIN.to_owned(),
            route_name: card.name.clone(),
            world_name: card.name,
        }),
    })
}

/// The route that is chosen, as it is shown before a ride; none if it is not there any more.
fn shown(core: &Core) -> Result<Option<ShownRoute>> {
    let place = place(&lock(&core.prepared));
    let Some(chosen) = chosen(core)? else {
        return Ok(None);
    };
    let base = ShownRoute {
        world_id: chosen.world_id,
        route_id: chosen.route_id,
        title: chosen.route_name,
        about_text: String::new(),
        picture_path: None,
        preview: None,
        problem_text: None,
    };
    Ok(Some(match &place {
        Place::Numbers => ShownRoute {
            about_text: "A flat road, no scenery. Choose a world or one of your routes to see it \
                         here."
                .to_owned(),
            ..base
        },
        Place::World(world) => {
            let Some((card, loaded)) = worlds::find(core, world) else {
                return Ok(None);
            };
            ShownRoute {
                title: card.name,
                about_text: card.description,
                picture_path: card.picture,
                preview: Some(loaded.preview()),
                ..base
            }
        }
        Place::Course(course) => {
            let preview = match course {
                CourseChoice::Library(id) => {
                    previewed(core, |previews| previews.of(core, *id))?.map(|known| known.preview)
                }
                CourseChoice::MadeUp(_) => Some(course::load(core, course)?.preview()),
            };
            ShownRoute {
                about_text: "Your route, without a world".to_owned(),
                problem_text: preview.is_none().then(|| UNREADABLE.to_owned()),
                preview,
                ..base
            }
        }
    }))
}

/// Everything there is to choose from.
fn worlds(core: &Core) -> Result<Arc<[WorldChoice]>> {
    let chosen = place(&lock(&core.prepared));
    let pace = lock(&core.prepared).made.pace.clone();
    let pace = pace.as_ref();
    let routes = without_world(core, &chosen, pace)?;
    let known = worlds::all(core);
    let world_id = match &chosen {
        Place::World(world) => worlds::card_of(core, world).map(|card| card.id),
        Place::Numbers | Place::Course(_) => None,
    };
    let none = WorldChoice {
        id: None,
        name: NO_WORLD.to_owned(),
        about_text: "The plain screen, with the numbers and the graph.".to_owned(),
        picture_path: None,
        is_chosen: !matches!(chosen, Place::World(_)),
        routes,
    };
    let worlds = known.into_iter().map(|(card, loaded)| {
        let is_chosen = world_id.as_ref() == Some(&card.id);
        WorldChoice {
            routes: vec![RouteChoice {
                id: MAIN.to_owned(),
                name: card.name.clone(),
                about_text: None,
                reach: pace.map(|pace| pace.reach(Some(&loaded.course))),
                preview: Some(loaded.preview()),
                is_chosen,
                choose: choose(Some(&card.id), MAIN, &card.name, is_chosen),
                source_text: "Virtual road".to_owned(),
                remove: None,
            }],
            id: Some(card.id),
            name: card.name,
            about_text: card.description,
            picture_path: card.picture,
            is_chosen,
        }
    });
    Ok(std::iter::once(none).chain(worlds).collect())
}

/// Shows the route that is chosen, and the picker as it is now, if it is open.
pub(super) fn show(core: &Core) {
    match shown(core) {
        Ok(route) => {
            let state = ChosenRouteState { route };
            core.states.chosen_route.publish(state);
        }
        Err(error) => core.notice(error.to_string()),
    }
    let is_open = core.looks().routes;
    let worlds = is_open.then(|| worlds(core)).transpose();
    let worlds = worlds.unwrap_or_else(|error| {
        core.notice(error.to_string());
        None
    });
    core.states
        .route_picker
        .publish(RoutePickerState { worlds });
}

/// The place these identifiers mean.
pub(super) fn find(core: &Core, world_id: Option<&str>, route_id: &str) -> Result<Place> {
    let no_route = || AppError::Conflict("This route is not there any more.".to_owned());
    if let Some(world) = world_id {
        let gone = || AppError::Conflict("This world is not there any more.".to_owned());
        let id = worlds::card_of(core, world).ok_or_else(gone)?.id;
        return if route_id == MAIN {
            Ok(Place::World(id))
        } else {
            Err(no_route())
        };
    }
    if route_id == FLAT {
        return Ok(Place::Numbers);
    }
    let id: Id<CourseInfo> = route_id.parse().map_err(|_| no_route())?;
    core.store
        .read(|reader| reader.find(id))?
        .ok_or_else(no_route)?;
    Ok(Place::Course(CourseChoice::Library(id)))
}
