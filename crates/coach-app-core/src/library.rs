//! The library: workouts and courses, taken in from files, put in the calendar.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::Arc;

use coach_core::model::{
    CourseInfo, Document, Id, LibraryWorkout, Plan, PlanFile, PlannedSession, PlannedWorkout,
    Record, Ride, Source,
};
use coach_core::problem::{Problems, Validate as _};
use coach_core::workout::Workout;
use coach_store::Reader;
use coach_sync::format::{WorkoutFormat, read as read_workout};
use coach_sync::ride::{ImportOptions, Imported, import_ride};
use coach_sync::route::{RouteError, import_route};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::context::CourseChoice;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::prepare::RideChoice;
use crate::preview::{Judge, WorkoutPreview};
use crate::reply::{Reply, Watch};
use crate::view::format::{count, distance, height};
use crate::wire::Stored;
use crate::workout_editor::EditorOpen;

/// Most previews kept; the least that saves working them out for every change.
const MOST_PREVIEWS: usize = 1000;

/// The workouts and courses there are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LibraryState {
    /// The workouts: those of the rider first, then those that came with the app, then
    /// each plan's.
    pub workouts: Arc<[WorkoutCard]>,
    /// Every tag there is, in alphabetical order.
    pub tags: Arc<[String]>,
    /// The courses.
    pub courses: Arc<[Stored<CourseInfo>]>,
    /// The same as they are shown: the imported routes.
    pub routes: Arc<[RouteCard]>,
}

/// An imported route in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteCard {
    /// Which.
    pub id: Id<CourseInfo>,
    /// Its name.
    pub name: String,
    /// Its length.
    pub length_m: f64,
    /// That in words: "31 km".
    pub length_text: String,
    /// What it climbs.
    pub ascent_m: f64,
    /// That in words: "272 m".
    pub ascent_text: String,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// A workout of the library as a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkoutCard {
    /// Which.
    pub id: Id<LibraryWorkout>,
    /// Its revision, for whoever wants to change what he has seen.
    pub revision: u32,
    /// Its short name, such as "SS1".
    pub code: Option<String>,
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Words to find it by.
    pub tags: Vec<String>,
    /// Where it came from: made by hand, by the coach, from a file.
    pub source: Source,
    /// The plan it belongs to, with its name.
    pub plan: Option<PlanName>,
    /// The group it is listed in.
    pub group: WorkoutGroup,
    /// The heading of that group: "Your own", "Starter workouts" or the plan's name.
    pub group_text: String,
    /// What it amounts to at the rider's FTP of today.
    pub preview: Arc<WorkoutPreview>,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// The groups of the library, in the order they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutGroup {
    /// Of no plan: the rider's own, however they came.
    Own,
    /// Of no plan: those that came with the app.
    Starter,
    /// A plan's, each plan by itself.
    Plan,
}

/// A plan by its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanName {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
}

/// Which workouts to show.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryFilter {
    /// Part of the name, the code or a tag, in upper or lower case.
    pub text: String,
    /// Only those from there.
    pub source: Option<Source>,
    /// Only those with this tag.
    pub tag: Option<String>,
}

impl LibraryState {
    /// The workouts that pass a filter.
    pub fn filtered<'a>(
        &'a self,
        filter: &'a LibraryFilter,
    ) -> impl Iterator<Item = &'a WorkoutCard> {
        let text = filter.text.trim().to_lowercase();
        let has = move |card: &WorkoutCard| {
            let words = card.tags.iter().chain(card.code.iter());
            text.is_empty()
                || words
                    .chain([&card.name])
                    .any(|word| word.to_lowercase().contains(&text))
        };
        self.workouts.iter().filter(move |card| {
            has(card)
                && filter.source.is_none_or(|source| card.source == source)
                && filter
                    .tag
                    .as_ref()
                    .is_none_or(|tag| card.tags.contains(tag))
        })
    }

    /// The workout with this identifier.
    #[must_use]
    pub fn workout(&self, id: Id<LibraryWorkout>) -> Option<&WorkoutCard> {
        self.workouts.iter().find(|card| card.id == id)
    }
}

/// Previews already worked out, by everything they depend on.
pub(crate) type PreviewCache = HashMap<String, Arc<WorkoutPreview>>;

impl Core {
    /// What a workout amounts to for this rider.
    pub(crate) fn preview(&self, workout: &Workout, judge: &Judge) -> Arc<WorkoutPreview> {
        let key = format!(
            "{:?} {:?} {}",
            judge.ftp,
            judge.zones.upper_percent(),
            workout.to_json()
        );
        if let Some(known) = lock(&self.previews).get(&key) {
            return Arc::clone(known);
        }
        let preview = Arc::new(WorkoutPreview::of(workout, judge, 100));
        let mut previews = lock(&self.previews);
        if previews.len() >= MOST_PREVIEWS {
            previews.clear();
        }
        previews.insert(key, Arc::clone(&preview));
        preview
    }
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<LibraryState> {
    let judge = core.rider(reader)?.judge();
    // Each with its place in the order in which the plans were made.
    let plans: HashMap<Id<Plan>, (usize, String)> = reader
        .all::<Plan>()?
        .into_iter()
        .enumerate()
        .map(|(made, plan)| (plan.id, (made, plan.data.name)))
        .collect();
    let mut workouts: Vec<WorkoutCard> = reader
        .all::<LibraryWorkout>()?
        .into_iter()
        .map(|record| {
            let workout = record.data.workout;
            let plan = record.data.plan.map(|id| PlanName {
                id,
                name: plans
                    .get(&id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default(),
            });
            let (group, group_text) = match &plan {
                Some(plan) => (WorkoutGroup::Plan, plan.name.clone()),
                None if record.source == Source::App => {
                    (WorkoutGroup::Starter, "Starter workouts".to_owned())
                }
                None => (WorkoutGroup::Own, "Your own".to_owned()),
            };
            WorkoutCard {
                group,
                group_text,
                offers: offers(record.id, &workout.name),
                id: record.id,
                revision: record.revision,
                code: record.data.code,
                preview: core.preview(&workout, &judge),
                name: workout.name,
                description: workout.description,
                tags: workout.tags,
                source: record.source,
                plan,
            }
        })
        .collect();
    // The plans' groups in the order in which the plans were made, which their identifiers
    // do not tell of those made at one instant. Stable: within a group, as made.
    workouts.sort_by_key(|card| {
        let plan = card.plan.as_ref();
        let made = plan.and_then(|plan| plans.get(&plan.id));
        (card.group, made.map(|(made, _)| *made))
    });
    let mut tags: Vec<String> = workouts.iter().flat_map(|card| card.tags.clone()).collect();
    tags.sort();
    tags.dedup();
    let courses = reader.all::<CourseInfo>()?;
    let route = |course: &Record<CourseInfo>| RouteCard {
        id: course.id,
        name: course.data.name.clone(),
        length_m: course.data.length_m,
        length_text: distance(course.data.length_m),
        ascent_m: course.data.ascent_m,
        ascent_text: height(course.data.ascent_m),
        offers: vec![
            Offer::new(
                Action::Ride,
                "Ride it",
                Command::Choose {
                    ride: RideChoice::Course(CourseChoice::Library(course.id)),
                    place: None,
                },
            ),
            remove_route(course.id, &course.data.name),
        ],
    };
    Ok(LibraryState {
        workouts: workouts.into(),
        tags: tags.into(),
        routes: courses.iter().map(route).collect(),
        courses: courses.into_iter().map(Stored::from).collect(),
    })
}

/// What can be done with a workout.
fn offers(id: Id<LibraryWorkout>, name: &str) -> Vec<Offer> {
    let ride = RideChoice::Workout(id);
    vec![
        Offer::new(
            Action::Ride,
            "Ride it",
            Command::Choose { ride, place: None },
        ),
        Offer::new(
            Action::Edit,
            "Edit",
            Command::OpenWorkoutEditor {
                of: EditorOpen::Edit(id),
            },
        ),
        Offer::new(
            Action::Duplicate,
            "Duplicate",
            Command::OpenWorkoutEditor {
                of: EditorOpen::Duplicate(id),
            },
        ),
        Offer::to_ask(Action::Schedule, "Put in the calendar"),
        Offer::new(Action::Delete, "Delete", Command::DeleteWorkout { id }).asking(format!(
            "Delete the workout \"{name}\"? Sessions with it stay in the calendar."
        )),
    ]
}

/// Takes an imported route out of the app. Deleting always asks (the owner).
pub(crate) fn remove_route(id: Id<CourseInfo>, name: &str) -> Offer {
    Offer::new(Action::Remove, "Remove", Command::DeleteCourse { id }).asking(format!(
        "Remove \"{name}\"? Past rides and your imported file stay."
    ))
}

/// What came of taking in a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileImport {
    /// A plan with its workouts and sessions.
    Plan {
        /// The new plan.
        plan: Id<Plan>,
        /// How many workouts it has.
        workouts: usize,
        /// How many sessions it has.
        sessions: usize,
        /// A plan that says the same was here: it is that one, and nothing was made.
        is_known: bool,
        /// That in a sentence: "Imported a plan: 13 workouts, 81 sessions."
        text: String,
    },
    /// A workout.
    Workout {
        /// The new workout.
        workout: Id<LibraryWorkout>,
        /// What the file says that a workout of ours cannot hold.
        left_out: Vec<String>,
        /// All of it in a line: "Imported the workout “Openers”. Left out: the cadence."
        text: String,
    },
    /// A course; one that was there already is not taken in twice.
    Course {
        /// The course.
        course: Id<CourseInfo>,
        /// Whether the file says how high the road is. Without, it is flat.
        has_altitude: bool,
        /// What the file says that a course of ours cannot hold.
        left_out: Vec<String>,
        /// All of it in a line.
        text: String,
    },
    /// A ride of another recorder.
    Ride {
        /// The ride.
        ride: Id<Ride>,
        /// It was there already; nothing was changed.
        is_known: bool,
        /// That in a sentence.
        text: String,
    },
}

/// A sentence about what was taken in, with what had to be left out of it.
fn with_left_out(mut sentence: String, left_out: &[String]) -> String {
    if !left_out.is_empty() {
        sentence.push_str(&format!(" Left out: {}.", left_out.join("; ")));
    }
    sentence
}

/// A workout that was only looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkoutCheck {
    /// What was read.
    pub workout: Workout,
    /// What it amounts to for the rider of today.
    pub preview: Arc<WorkoutPreview>,
}

/// The kinds of file, by what is in them: extensions are often wrong.
pub(crate) fn take_in(core: &Arc<Core>, bytes: &[u8], name: &str) -> Result<FileImport> {
    let file = |problems: Problems| AppError::File {
        name: name.to_owned(),
        problems,
    };
    // What to call a workout or a course whose file has no name for it.
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let texts = |left_out: Vec<coach_core::problem::Problem>| -> Vec<String> {
        let mut said: Vec<String> = left_out.iter().map(plain::left_out).collect();
        said.dedup();
        said
    };
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
    if start.contains("<gpx") {
        // A fault of the file is told with the file's name.
        let (record, route) =
            import_route(&core.store, bytes, stem).map_err(|error| match error {
                RouteError::File(problems) => file(problems),
                error => error.into(),
            })?;
        let left_out = texts(route.left_out);
        let mut sentence = format!("Imported the route “{}”.", record.data.name);
        if !route.has_altitude {
            sentence.push_str(" No altitude: the route is flat.");
        }
        return Ok(FileImport::Course {
            course: record.id,
            has_altitude: route.has_altitude,
            text: with_left_out(sentence, &left_out),
            left_out,
        });
    }
    let format = WorkoutFormat::of(bytes);
    if format == Some(WorkoutFormat::Coach) {
        let text = String::from_utf8_lossy(bytes);
        return match Document::from_json(&text).map_err(file)? {
            Document::Plan(plan) => add_plan(core, &plan),
            Document::Workout(workout) => add_workout(core, workout, Vec::new()),
        };
    }
    match read_workout(bytes, stem) {
        Ok(import) => add_workout(core, import.workout, texts(import.left_out)),
        // A FIT file is a workout or a ride.
        Err(_) if format == Some(WorkoutFormat::Fit) => take_in_ride(core, bytes, name, None),
        Err(problems) => Err(file(problems)),
    }
}

/// Takes in a file that is to be a ride and nothing else, and notes the platform it was
/// fetched from.
pub(crate) fn take_in_ride(
    core: &Core,
    bytes: &[u8],
    name: &str,
    came_from: Option<&str>,
) -> Result<FileImport> {
    let options = ImportOptions {
        zone: core.now().time_zone().clone(),
        came_from: came_from.map(str::to_owned),
        ..ImportOptions::default()
    };
    Ok(match import_ride(&core.store, bytes, name, &options)? {
        Imported::New(record) => FileImport::Ride {
            ride: record.id,
            is_known: false,
            text: "Imported a ride: it is in the calendar.".to_owned(),
        },
        Imported::Known { ride, .. } => FileImport::Ride {
            ride,
            is_known: true,
            text: "You already have that ride.".to_owned(),
        },
    })
}

/// Takes a plan file in, unless a plan here says the same already.
fn add_plan(core: &Core, file: &PlanFile) -> Result<FileImport> {
    let (plan, is_known, text) = core.store.write(|writer| {
        if let Some(known) = writer.plan_saying(file)? {
            let text = format!("This plan is already here: {}.", known.data.name);
            return Ok((known.id, true, text));
        }
        let made = writer.import_plan(Source::Import, file)?;
        let text = format!(
            "Imported a plan: {}, {}. Not followed yet.",
            count(made.workouts, "workout", "workouts"),
            count(made.sessions, "session", "sessions")
        );
        Ok((made.plan, false, text))
    })?;
    Ok(FileImport::Plan {
        plan,
        workouts: file.workouts.len(),
        sessions: file.sessions.len(),
        is_known,
        text,
    })
}

fn add_workout(core: &Core, workout: Workout, left_out: Vec<String>) -> Result<FileImport> {
    let text = with_left_out(
        format!("Imported the workout “{}”.", workout.name),
        &left_out,
    );
    let workout = LibraryWorkout {
        code: None,
        plan: None,
        workout,
    };
    let record = core
        .store
        .write(|writer| writer.insert(Source::Import, workout))?;
    Ok(FileImport::Workout {
        workout: record.id,
        left_out,
        text,
    })
}

/// The largest file that is taken in, in MB: well over any ride or route.
const MOST_MB: u64 = 64;

/// A file to take in, refused by its size before it is read.
fn read_to_take_in(path: &std::path::Path, name: &str) -> Result<Vec<u8>> {
    let fail = |source| AppError::Io {
        name: name.to_owned(),
        source,
    };
    let too_large = || {
        AppError::Invalid(format!(
            "{name} is too large: at most {MOST_MB} MB can be taken in."
        ))
    };
    let most = MOST_MB * 1024 * 1024;
    if std::fs::metadata(path).map_err(fail)?.len() > most {
        return Err(too_large());
    }
    // Not trusted alone: what grows meanwhile, or tells no size, ends here as well.
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(fail)?;
    file.take(most + 1).read_to_end(&mut bytes).map_err(fail)?;
    if bytes.len() as u64 > most {
        return Err(too_large());
    }
    Ok(bytes)
}

impl App {
    /// The library.
    #[must_use]
    pub fn library(&self) -> Watch<LibraryState> {
        self.core().states.library.watch()
    }

    /// Takes a file in, whatever it holds: a plan, a workout (ours, ZWO, ERG, MRC,
    /// FIT), a course (GPX) or a ride (FIT). `name` is what the file is called.
    pub fn import(&self, name: impl Into<String>, bytes: Vec<u8>) -> Reply<FileImport> {
        let name = name.into();
        self.submit(move |core| take_in(core, &bytes, &name))
    }

    /// Takes in the file at this path; see [`import`](Self::import).
    pub fn import_file(&self, path: impl Into<std::path::PathBuf>) -> Reply<FileImport> {
        let path = path.into();
        self.submit(move |core| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            let name = name.to_string_lossy().into_owned();
            let bytes = read_to_take_in(&path, &name)?;
            take_in(core, &bytes, &name)
        })
    }

    /// Reads a workout in our JSON format without keeping it: every mistake with
    /// its place, or what it amounts to for this rider.
    pub fn check_workout(&self, json: impl Into<String>) -> Reply<WorkoutCheck> {
        let json = json.into();
        self.submit(move |core| {
            let file = |problems| AppError::File {
                name: "the workout".to_owned(),
                problems,
            };
            let workout = Workout::from_json(&json).map_err(file)?;
            workout.validate().map_err(file)?;
            let judge = core.store.read(|reader| Ok(core.rider(reader)))??.judge();
            Ok(WorkoutCheck {
                preview: core.preview(&workout, &judge),
                workout,
            })
        })
    }

    /// A workout of the library in full, as the tree it is.
    pub fn library_workout(&self, id: Id<LibraryWorkout>) -> Reply<Stored<LibraryWorkout>> {
        self.submit(move |core| Ok(core.store.read(|reader| reader.get(id))?.into()))
    }

    /// Puts a workout of the library in the calendar.
    pub fn schedule(&self, workout: Id<LibraryWorkout>, date: Date) -> Reply<Id<PlannedSession>> {
        self.submit(move |core| {
            let session = core.store.write(|writer| {
                let workout = writer.get(workout)?;
                let planned = PlannedWorkout::from(&workout);
                let session = PlannedSession {
                    plan: workout.data.plan,
                    ..PlannedSession::with_workout(date, planned)
                };
                writer.insert(Source::User, session)
            })?;
            Ok(session.id)
        })
    }

    /// Takes a workout out of the library. Sessions keep their copy of it.
    pub fn delete_workout(&self, id: Id<LibraryWorkout>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }

    /// Takes a course out of the library, with its file. Rides on it stay.
    pub fn delete_course(&self, id: Id<CourseInfo>) -> Reply<()> {
        self.submit(move |core| {
            let course = core.store.write(|writer| {
                let course = writer.get(id)?;
                writer.delete(id)?;
                Ok(course.data)
            })?;
            let path = core.store.data_dir().courses().join(&course.file);
            match std::fs::remove_file(path) {
                Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(AppError::Io {
                    name: course.file,
                    source,
                }),
                _ => Ok(()),
            }
        })
    }
}
