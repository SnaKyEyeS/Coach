//! What goes to Strava of a ride: the words and the file. With a link the app sends them
//! ([`crate::strava`]); without one they are made ready, the file in the rider's folder for
//! downloads, and he uploads it himself.
//!
//! The words say what was ridden and where, and nothing of who made them: neither they nor the
//! file have the app's name in them (the owner). What he says of an upload by hand is kept as
//! the state of the ride with Strava, and nothing of it waits to be sent.
//!
//! **Positions.** A ride in a world that is laid somewhere has them ([`crate::worlds`]). On an
//! imported route they are left out for now: until it has been seen that Strava takes such a
//! file as a virtual ride, one on a real road could pass for a ride outdoors, among the times
//! of those who were there.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use coach_core::course::{AfterTheEnd, Course, CoursePoint, LatLon};
use coach_core::model::settings::STRAVA_PUBLISH;
use coach_core::model::{CourseInfo, EntityLink, Id, Record, Ride, SyncState};
use coach_core::units::{Metres, Watts};
use coach_record::{Position, Ride as Replayed, fit};
use coach_store::Reader;
use coach_sync::strava::{NAME, UPLOAD_PAGE};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::context::{CourseChoice, RideContext};
use crate::course::{self, Loaded};
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::review::{self, RideReview};
use crate::route_preview::RoutePreview;
use crate::view::format::{height, power};
use crate::{sentence, sync, worlds};

/// Where the files go without a folder for downloads, in the data directory.
const FOLDER: &str = "for-strava";
/// Longest name of a file, in characters, without its ending.
const LONGEST: usize = 80;
/// So many files of one name, and then something is wrong.
const MOST: u32 = 99;
/// Metres between two points of the road as it was ridden, at least.
const APART_M: f64 = 2.0;

const UNTRIED: &str = "Keep it private at first and check Strava calls it a Virtual Ride.";
const OWN_HEIGHTS: &str = "Strava may show a different profile and climb.";
const REAL_ROAD: &str = "No map on Strava: real-road rides are sent without positions.";
const LOST: &str = "This ride's world is gone: no name or map.";
const NOT_RECORDED: &str = "No positions recorded: no map on Strava.";

/// The ride that is made ready for Strava.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StravaPostState {
    /// It; none if none is.
    pub post: Option<StravaPost>,
}

/// What there is to upload, and to paste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StravaPost {
    /// Which ride.
    pub ride_id: Id<Ride>,
    /// The title: "The Hairpins · Sweet spot 3 × 12".
    pub title: String,
    /// The description, in a few lines.
    pub description: String,
    /// The path of the file.
    pub file_path: String,
    /// Its name.
    pub file_name: String,
    /// The path of its folder.
    pub folder_path: String,
    /// The page to upload it on, to open in the browser.
    pub upload_url: String,
    /// What to know before, each in a sentence or two.
    pub notes: Vec<String>,
    /// The road as he rode it, every lap one after the other, in the shape routes have
    /// everywhere. It is what is in the file: its map is empty if that has no positions. None
    /// without a road.
    pub preview: Option<Arc<RoutePreview>>,
    /// What he says of it afterwards: it is there, or it is not. One of them holds.
    pub offers: Vec<Offer>,
}

/// What is asked once a ride is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicationQuestion {
    /// The question: "Publish to Strava?"
    pub text: String,
    /// The answers. No is chosen already: going on without a word means it.
    pub offers: Vec<Offer>,
}

/// Where a ride was.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    /// In a world, laid at a real place if it has one.
    World {
        name: String,
        laid_at: Option<String>,
    },
    /// Along an imported route.
    Route { name: String },
    /// In a world that is not among those there are.
    Lost,
    /// On no road that has a name.
    Nowhere,
}

impl Place {
    /// Where a ride was, and the road there, if it can still be read.
    fn of(core: &Core, record: &Record<Ride>) -> Result<(Self, Option<Loaded>)> {
        let of = &record.data.annotations;
        if let Some(world) = &of.world {
            return Ok(match worlds::find(core, world) {
                None => (Self::Lost, None),
                Some((card, road)) => {
                    let place = Self::World {
                        name: card.name,
                        laid_at: card.place_text,
                    };
                    (place, Some(road))
                }
            });
        }
        let Some(id) = of.course else {
            return Ok((Self::Nowhere, None));
        };
        let course: Option<Record<CourseInfo>> = core.store.read(|reader| reader.find(id))?;
        let Some(course) = course else {
            return Ok((Self::Nowhere, None));
        };
        let road = course::load(core, &CourseChoice::Library(id)).ok();
        let place = Self::Route {
            name: course.data.name,
        };
        Ok((place, road))
    }

    fn name(&self) -> Option<&str> {
        match self {
            Self::World { name, .. } | Self::Route { name } => Some(name),
            Self::Lost | Self::Nowhere => None,
        }
    }

    /// Whether the positions of a ride there may go into the file.
    fn is_shown(&self) -> bool {
        matches!(self, Self::World { .. })
    }

    /// What to know before the file is uploaded.
    fn notes(&self, has_places: bool) -> Vec<String> {
        let notes: &[&str] = match self {
            _ if has_places => &[UNTRIED, OWN_HEIGHTS],
            Self::World {
                name,
                laid_at: None,
            } => {
                return vec![format!("No map on Strava for {name} yet.")];
            }
            Self::World { .. } => &[NOT_RECORDED],
            Self::Route { .. } => &[REAL_ROAD],
            Self::Lost => &[LOST],
            Self::Nowhere => &[],
        };
        notes.iter().map(|note| (*note).to_owned()).collect()
    }
}

/// The title: where, then what. Neither is said twice.
fn title(place: &Place, name: Option<&str>) -> String {
    match (place.name(), name) {
        (Some(place), Some(name)) if place != name => format!("{place} · {name}"),
        (Some(only), _) | (None, Some(only)) => only.to_owned(),
        (None, None) => "Indoor ride".to_owned(),
    }
}

/// What was ridden, a line for each kind of fact.
fn description(place: &Place, workout: &str, ride: &RideReview) -> String {
    let figures = &ride.figures;
    let place = match place {
        Place::World {
            laid_at: Some(place),
            ..
        } => format!("Indoor ride at {place}"),
        _ => "Indoor ride".to_owned(),
    };
    let distance = figures.distance_m.filter(|metres| *metres >= 50.0);
    let climbed = figures.ascent_m.filter(|metres| *metres >= 0.5);
    let road = [
        Some(figures.duration.text.clone()),
        distance.map(|metres| format!("{:.1} km", metres / 1000.0)),
        climbed.map(|metres| format!("{} climbed", height(metres))),
    ];
    let done = ride.efforts.iter().filter(|effort| effort.is_completed);
    let (done, all) = (done.count(), ride.efforts.len());
    let workout = (!workout.is_empty()).then(|| {
        // A test ends when the legs do: what is left of it was not left out.
        if done < all && ride.test.is_none() {
            format!("Workout: {workout} ({done} of {all} efforts done)")
        } else {
            format!("Workout: {workout}")
        }
    });
    let normalized = figures.normalized_power_w;
    let watts = figures.average_power_w.map(|average| {
        let normalized = normalized.map(|watts| format!(", normalized {}", power(watts)));
        format!(
            "Average {}{}",
            power(average),
            normalized.unwrap_or_default()
        )
    });
    let road = road.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let lines = [Some(place), Some(road), workout, watts];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// A name for a file on any system: without what separates folders, or means something.
fn file_stem(name: &str) -> String {
    let is_plain = |c: char| !c.is_control() && !r#"/\:*?"<>|"#.contains(c);
    let plain: String = name
        .chars()
        .map(|c| if is_plain(c) { c } else { ' ' })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(LONGEST).collect();
    short.trim_end_matches(['.', ' ']).to_owned()
}

/// Writes a file of this name, or of the next that is free. One that is there already with the
/// same content is that file; one with another is somebody's, and is left alone.
fn save(folder: &Path, stem: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for count in 1..=MOST {
        let path = folder.join(match count {
            1 => format!("{stem}.fit"),
            count => format!("{stem} ({count}).fit"),
        });
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                if let Err(error) = written {
                    // Half a file is worse than none.
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let size = bytes.len() as u64;
                let is_it = fs::metadata(&path).is_ok_and(|data| data.len() == size)
                    && fs::read(&path).is_ok_and(|there| there == bytes);
                if is_it {
                    return Ok(path);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// The road of a ride as it was recorded, with the places named along `road`, which is the one
/// it went along, in every lap; none if it was on no road, or it cannot be drawn.
fn ridden(ride: &Replayed, name: &str, road: Option<&Loaded>) -> Option<Loaded> {
    let mut places = ride.seconds().filter_map(|second| second.position);
    let start = places.next()?;
    let point = |place: &Position| CoursePoint {
        distance: Metres(place.distance_m - start.distance_m),
        altitude: Metres(place.altitude_m),
        position: place
            .lat
            .zip(place.lon)
            .map(|(latitude, longitude)| LatLon {
                latitude,
                longitude,
            }),
    };
    let mut points = vec![point(&start)];
    for point in places.map(|place| point(&place)) {
        // Where he stood there are many.
        if points
            .last()
            .is_some_and(|last| point.distance.0 - last.distance.0 >= APART_M)
        {
            points.push(point);
        }
    }
    let course = Course::new(points).ok()?;
    let end = start.distance_m + course.length().0;
    let named = road.map_or_else(Vec::new, |road| {
        let lap = road.course.length().0;
        let laps = match road.course.after_the_end() {
            AfterTheEnd::Over => 1,
            AfterTheEnd::Loop | AfterTheEnd::Again => (end / lap).ceil() as u32,
        };
        let all = (0..laps).flat_map(|so_far| {
            let landmarks = road.landmarks.iter();
            landmarks.map(move |one| (one.name.clone(), f64::from(so_far) * lap + one.at_m))
        });
        all.map(|(name, at)| (name, at - start.distance_m))
            .collect()
    });
    let view = course::view(name.to_owned(), &course);
    // Strava draws it on a map of its own, and what a world looks like is not in the file.
    let ridden = Loaded::new(course, view).elsewhere();
    // Those that he did not come to are left out.
    Some(ridden.with_landmarks(named).0)
}

fn answers(id: Id<Ride>, is_published: bool) -> Vec<Offer> {
    let answer = |is_published| Command::NotePublication {
        ride_id: id,
        is_published,
    };
    vec![
        Offer {
            is_chosen: is_published,
            ..Offer::new(Action::Yes, "It is on Strava", answer(true))
        },
        Offer {
            is_chosen: !is_published,
            ..Offer::new(Action::KeepHere, "Not published", answer(false))
        },
    ]
}

/// What a ride that has just been saved is asked without a link: whether he means to upload
/// it. With a link nothing is asked: the ride's row offers to send it.
pub(crate) fn question(reader: &Reader<'_>, id: Id<Ride>) -> Result<Option<PublicationQuestion>> {
    // "Always" needs a link: without one he is asked.
    if reader.setting(&STRAVA_PUBLISH)? == "never" {
        return Ok(None);
    }
    let no = Command::NotePublication {
        ride_id: id,
        is_published: false,
    };
    Ok(Some(PublicationQuestion {
        text: "Publish to Strava?".to_owned(),
        offers: vec![
            Offer {
                is_chosen: true,
                ..Offer::new(Action::KeepHere, "Do not publish", no)
            },
            prepare(id),
        ],
    }))
}

/// Sends a ride with the link there is.
pub(crate) fn send(id: Id<Ride>, label: &str) -> Offer {
    Offer::new(
        Action::Publish,
        label,
        Command::SendToStrava { ride_id: id },
    )
}

/// Makes a ride ready.
pub(crate) fn prepare(id: Id<Ride>) -> Offer {
    let command = Command::PrepareStravaPost { ride_id: id };
    Offer {
        about_text: Some("Makes the file and text. You upload it yourself.".to_owned()),
        ..Offer::new(Action::Publish, "Prepare for Strava", command)
    }
}

/// Whether the rider has said that it is there.
fn is_published(state: Option<&SyncState>) -> bool {
    state.is_some_and(|state| state.last_sync.is_some())
}

fn state_of(core: &Core, id: Id<Ride>) -> Result<Option<SyncState>> {
    let entity = EntityLink::Ride(id);
    let state = core.store.read(|reader| reader.sync_state(NAME, entity))?;
    Ok(state.map(|state| state.data))
}

/// What goes to Strava of a ride, by hand or by the app: the words and the file.
pub(crate) struct Composition {
    record: Record<Ride>,
    /// The title.
    pub(crate) title: String,
    /// The description.
    pub(crate) description: String,
    /// The FIT file, without positions where they must not go.
    pub(crate) file: Vec<u8>,
    /// The ride as it is in the file.
    ride: Replayed,
    place: Place,
    road: Option<Loaded>,
}

impl Composition {
    /// Whether it was ridden in a virtual world.
    pub(crate) fn is_virtual(&self) -> bool {
        matches!(self.place, Place::World { .. } | Place::Lost)
    }
}

pub(crate) fn compose(core: &Core, id: Id<Ride>) -> Result<Composition> {
    let (record, ride, review) = review::for_post(core, id)?;
    if let Some(why) = review::is_from_elsewhere(&record.data) {
        return Err(AppError::NotNow(why));
    }
    let (place, road) = Place::of(core, &record)?;
    let ride = if place.is_shown() {
        (*ride).clone()
    } else {
        ride.without_places()
    };
    let context = RideContext::of(&core.store.ride_dir(&record.data));
    let workout = context.and_then(|context| context.workout);
    let workout = workout.map(|workout| sentence::of(&workout.steps, ride.ftp().map(Watts), 100));
    let data = &record.data;
    let has_name = data.annotations.title.is_some()
        || data.facts.workout.is_some()
        || review.planned.is_some();
    let title = title(&place, has_name.then_some(&review.title));
    let description = description(&place, &workout.unwrap_or_default(), &review);
    let file = fit::encode(&ride).map_err(|error| AppError::Ride(error.to_string()))?;
    Ok(Composition {
        record,
        title,
        description,
        file,
        ride,
        place,
        road,
    })
}

fn make(core: &Core, id: Id<Ride>) -> Result<StravaPost> {
    let Composition {
        record,
        title,
        description,
        file,
        ride,
        place,
        road,
    } = compose(core, id)?;
    let data = &record.data;
    let of_core = || core.store.data_dir().root().join(FOLDER);
    let folder = core.options.downloads.clone().unwrap_or_else(of_core);
    let name = place.name().unwrap_or(&title);
    let stem = file_stem(&format!("{} {name}", data.facts.date));
    let path = save(&folder, &stem, &file).map_err(|error| {
        let folder = folder.display();
        AppError::Ride(format!(
            "the file could not be written to {folder}: {error}"
        ))
    })?;
    let preview = ridden(&ride, name, road.as_ref()).map(|ridden| ridden.preview());
    let file_name = path.file_name().unwrap_or_default();
    Ok(StravaPost {
        ride_id: id,
        title,
        description,
        file_name: file_name.to_string_lossy().into_owned(),
        file_path: path.display().to_string(),
        folder_path: folder.display().to_string(),
        upload_url: UPLOAD_PAGE.to_owned(),
        notes: place.notes(ride.has_places()),
        preview,
        offers: answers(id, is_published(state_of(core, id)?.as_ref())),
    })
}

/// Shows what the rider says of it as it is now, and puts it away with its ride.
pub(crate) fn refresh(core: &Core) {
    let open = core.states.strava_post.latest();
    let Some(post) = &open.post else { return };
    let id = post.ride_id;
    let is_there = core.store.read(|reader| reader.find(id));
    let post = match (is_there, state_of(core, id)) {
        (Ok(None), _) => None,
        (Ok(Some(_)), Ok(state)) => Some(StravaPost {
            offers: answers(id, is_published(state.as_ref())),
            ..post.clone()
        }),
        // What was shown stays.
        _ => return,
    };
    core.states.strava_post.publish(StravaPostState { post });
}

impl App {
    /// The ride that is made ready for Strava.
    #[must_use]
    pub fn strava_post(&self) -> Watch<StravaPostState> {
        self.core().states.strava_post.watch()
    }

    /// Makes a ride ready for Strava: writes its file to the rider's folder for downloads, and
    /// shows it with its words until [`close_strava_post`](Self::close_strava_post). Nothing
    /// leaves the computer.
    pub fn prepare_strava_post(&self, ride_id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            let post = Some(make(core, ride_id)?);
            core.states.strava_post.publish(StravaPostState { post });
            Ok(())
        })
    }

    /// Puts it away. The file stays.
    pub fn close_strava_post(&self) -> Reply<()> {
        self.submit(|core| {
            core.states.strava_post.publish(StravaPostState::default());
            Ok(())
        })
    }

    /// Notes what the rider says of a ride: that he has published it on Strava, or not and
    /// does not mean to. Nothing is sent, and nothing waits to be.
    pub fn note_publication(&self, ride_id: Id<Ride>, is_published: bool) -> Reply<()> {
        self.submit(move |core| {
            let entity = EntityLink::Ride(ride_id);
            core.store.write(|writer| {
                // Fails if there is no such ride.
                writer.get(ride_id)?;
                writer.set_sync_state(SyncState {
                    last_sync: is_published.then(|| writer.now()),
                    ..sync::new_state(NAME, entity)
                })
            })?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_has_where_and_what_and_nothing_twice() {
        let world = Place::World {
            name: "The Hairpins".to_owned(),
            laid_at: None,
        };
        for (place, name, expected) in [
            (&world, Some("Sweet spot"), "The Hairpins · Sweet spot"),
            (&world, Some("The Hairpins"), "The Hairpins"),
            (&world, None, "The Hairpins"),
            (&Place::Nowhere, Some("Sweet spot"), "Sweet spot"),
            (&Place::Nowhere, None, "Indoor ride"),
        ] {
            assert_eq!(title(place, name), expected);
        }
    }

    #[test]
    fn a_name_of_a_file_is_no_path() {
        for (name, expected) in [
            ("2026-12-22 The Hairpins", "2026-12-22 The Hairpins"),
            ("../../etc/passwd", ".. .. etc passwd"),
            ("a\\b: \"c\" <d>|e?*\n", "a b c d e"),
            ("Côte de Sainte-Catherine.", "Côte de Sainte-Catherine"),
        ] {
            assert_eq!(file_stem(name), expected);
        }
        assert_eq!(file_stem(&"x".repeat(500)).len(), LONGEST);
    }
}
