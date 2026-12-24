//! Rides recorded elsewhere, from FIT files.
//!
//! An imported ride becomes a directory among the others:
//!
//! ```text
//! rides/2026-12-20T09-00-00Z/
//!     original.fit    the file as it came, never changed: the master record
//!     import.json     what it was called, its hash, what recorded it
//!     journal.jsonl   made from it, see below
//!     state.json      finished
//! ```
//!
//! From the journal the index makes the numbers, as for any ride; the calendar,
//! the analysis and the uploads need not know the difference. It can be made
//! again from the original at any time.
//!
//! # The same ride twice
//!
//! A file is not taken in if
//!
//! 1. the very same file was imported before (by its hash), or
//! 2. it covers at least half of the time of a ride that is there, or that ride
//!    half of its: nobody rides twice at once. That finds a ride recorded by the
//!    app and by a head unit, and one downloaded again from a platform that has
//!    rewritten the file. The second case can be overruled
//!    ([`ImportOptions::keep_overlapping`]).

mod activity;
mod journal;

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;

use coach_core::model::{Id, ProfileField, ProfileValue, Record, Ride, RiderOn};
use coach_core::units::Watts;
use coach_record::journal::{Athlete, JournalWriter};
use coach_record::store::{JOURNAL, RideDir, RideState};
use coach_store::imports::{ImportNote, NOTE_FILE, ORIGINAL_FILE};
use coach_store::{Reader, Store};
use jiff::civil::Date;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp};

use activity::Activity;
pub use activity::ActivityError;
use journal::Journal;

use crate::hash::hex_hash;
use crate::route;

/// How to take rides in.
#[derive(Debug, Clone)]
pub struct ImportOptions {
    /// Where the rider was, for files that do not say: decides the day in the
    /// calendar.
    pub zone: TimeZone,
    /// Take a ride in although another one was going on at the time.
    pub keep_overlapping: bool,
    /// The platform the file was fetched from; none for a file of the rider's.
    pub came_from: Option<String>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            zone: TimeZone::system(),
            keep_overlapping: false,
            came_from: None,
        }
    }
}

/// Why a file was not taken in again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Twin {
    /// It is the same file.
    SameFile,
    /// It was ridden at the same time.
    SameTime,
}

/// What became of a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Imported {
    /// It is a new ride.
    New(Box<Record<Ride>>),
    /// The ride is there already. Nothing was changed.
    Known {
        /// Which one it is.
        ride: Id<Ride>,
        /// How that is known.
        because: Twin,
    },
}

/// Why a file cannot be taken in. Nothing was changed.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The file is not a ride.
    #[error(transparent)]
    Activity(#[from] ActivityError),
    /// The ride has power, and there is no FTP to judge it by: neither in the
    /// profile nor in the file.
    #[error("the ride has power but your FTP is not known: set it in your profile first")]
    NoFtp,
    /// The files of the ride cannot be written.
    #[error("the ride could not be written: {0}")]
    Io(#[from] io::Error),
    /// The store refused.
    #[error(transparent)]
    Store(#[from] coach_store::Error),
}

/// Takes in a ride from a FIT file. `file_name` is what the file is called, to
/// tell the rider later.
///
/// # Errors
/// [`ImportError`].
pub fn import_ride(
    store: &Store,
    bytes: &[u8],
    file_name: &str,
    options: &ImportOptions,
) -> Result<Imported, ImportError> {
    let activity = Activity::read(bytes)?;
    let hash = hex_hash(bytes);
    let smoothing = route::smoothing(store)?;
    let first = activity.records.first().map_or(0, |record| record.at);
    let first = Timestamp::from_second(first).unwrap_or_default();
    let offset = activity
        .utc_offset_s
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or_else(|| options.zone.to_offset(first));
    let date = offset.to_datetime(first).date();
    let athlete = store.read(|reader| athlete(reader, date, &activity))?;
    let athlete = athlete.ok_or(ImportError::NoFtp)?;
    let journal = journal::write(&activity, athlete, offset.seconds(), smoothing);

    if let Some((ride, because)) = twin(store, &hash, &journal, date)?
        && !(because == Twin::SameTime && options.keep_overlapping)
    {
        return Ok(Imported::Known { ride, because });
    }
    let note = ImportNote {
        file_name: file_name.chars().take(200).collect(),
        hash,
        title: Some(title(&activity)),
        recorder: activity.recorder,
        came_from: options.came_from.clone(),
        imported_at: Some(Timestamp::now()),
    };
    let dir = write(store, bytes, &note, &journal)?;
    match store.index_ride(&dir) {
        Ok(record) => Ok(Imported::New(Box::new(record))),
        Err(error) => {
            // Without a place in the index it would turn up at the next start.
            let _ = fs::remove_dir_all(dir.path());
            Err(error.into())
        }
    }
}

/// The figures of the rider for the day of the ride: those of the profile, or its
/// oldest if it begins later, or the FTP in the file. `None` if an FTP is needed
/// and there is none.
fn athlete(
    reader: &Reader<'_>,
    date: Date,
    activity: &Activity,
) -> Result<Option<Athlete>, coach_store::Error> {
    let profile = reader.profile()?;
    let rider: RiderOn = profile.on(date);
    let oldest = |field| profile.series(field).next().map(|entry| &entry.value);
    let watts = |watts: u16| i16::try_from(watts).ok();
    let ftp = if activity.is_indoor {
        rider.ftp_indoors()
    } else {
        rider.ftp
    };
    let ftp_w = ftp
        .map(|Watts(watts)| watts)
        .or_else(|| match oldest(ProfileField::Ftp)? {
            ProfileValue::Ftp(ftp) => watts(*ftp),
            _ => None,
        })
        .or_else(|| activity.threshold_w.and_then(watts));
    let weight_kg = rider
        .weight_kg
        .or_else(|| match oldest(ProfileField::Weight)? {
            ProfileValue::Weight(kg) => Some(*kg),
            _ => None,
        });
    let ftp_w = if activity.has_power() {
        ftp_w
    } else {
        // Nothing depends on it.
        Some(ftp_w.unwrap_or(0))
    };
    Ok(ftp_w.map(|ftp_w| Athlete {
        ftp_w,
        weight_kg: weight_kg.map(|kg| kg as f32),
    }))
}

/// What to call the ride until the rider gives it a name.
fn title(activity: &Activity) -> String {
    activity.workout.clone().unwrap_or_else(|| {
        let kind = if activity.is_indoor {
            "Indoor ride"
        } else if activity.has_positions() {
            "Outdoor ride"
        } else {
            "Ride"
        };
        kind.to_owned()
    })
}

/// The ride of the index that this one is, if it is there.
fn twin(
    store: &Store,
    hash: &str,
    journal: &Journal,
    date: Date,
) -> Result<Option<(Id<Ride>, Twin)>, coach_store::Error> {
    let span = |start: Timestamp, seconds: i64| (start.as_second(), start.as_second() + seconds);
    let end = journal.entries.last().map_or(0, |entry| entry.at.0 / 1000);
    let new = span(journal.header.started_at, i64::try_from(end).unwrap_or(0));
    // Rides last up to two days, and the day may be another in another zone.
    let around = |days: i64| date.saturating_add(SignedDuration::from_hours(24 * days));
    let rides = store.read(|reader| reader.rides_between(around(-3), around(3)))?;
    let mut same_time = None;
    for ride in rides {
        let note = ImportNote::of(&store.ride_dir(&ride.data));
        if note.is_some_and(|note| note.hash == hash) {
            return Ok(Some((ride.id, Twin::SameFile)));
        }
        let facts = &ride.data.facts;
        let old = span(facts.started_at, facts.elapsed_s.into());
        if same_time.is_none() && is_same_time(old, new) {
            same_time = Some((ride.id, Twin::SameTime));
        }
    }
    Ok(same_time)
}

/// Whether two rides share at least half of the shorter one.
fn is_same_time(a: (i64, i64), b: (i64, i64)) -> bool {
    let shared = a.1.min(b.1) - a.0.max(b.0);
    let shorter = (a.1 - a.0).min(b.1 - b.0);
    shared > 0 && shared * 2 >= shorter
}

/// Writes the directory of the ride. It appears among the others whole or not at
/// all: half of one would look like a ride that was interrupted.
fn write(
    store: &Store,
    bytes: &[u8],
    note: &ImportNote,
    journal: &Journal,
) -> Result<RideDir, ImportError> {
    let workshop = store.data_dir().root().join("incoming").join(&note.hash);
    match fs::remove_dir_all(&workshop) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    fs::create_dir_all(&workshop)?;
    let result = fill(&workshop, bytes, note, journal)
        .and_then(|()| publish(&workshop, store, journal.header.started_at));
    if result.is_err() {
        // The first error is the one to report.
        let _ = fs::remove_dir_all(&workshop);
    }
    Ok(result?)
}

fn fill(directory: &Path, bytes: &[u8], note: &ImportNote, journal: &Journal) -> io::Result<()> {
    let put = |name: &str, bytes: &[u8]| {
        let mut file = File::create_new(directory.join(name))?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    put(ORIGINAL_FILE, bytes)?;
    put(NOTE_FILE, &serde_json::to_vec_pretty(note)?)?;
    let write = || {
        let mut writer = JournalWriter::create(Vec::new(), &journal.header)?;
        for entry in &journal.entries {
            writer.append(entry)?;
        }
        Ok::<_, coach_record::journal::WriteError>(writer.into_sink())
    };
    put(JOURNAL, &write().map_err(io::Error::other)?)?;
    RideDir::open(directory).write_state(&RideState {
        finished: true,
        ..RideState::default()
    })
}

/// Moves the finished directory to the others, named as they are.
fn publish(workshop: &Path, store: &Store, started_at: Timestamp) -> io::Result<RideDir> {
    let rides = store.data_dir().rides();
    fs::create_dir_all(&rides)?;
    let name = started_at.strftime("%Y-%m-%dT%H-%M-%SZ").to_string();
    let mut path = rides.join(&name);
    let mut number = 1;
    while path.exists() {
        number += 1;
        path = rides.join(format!("{name}-{number}"));
    }
    fs::rename(workshop, &path)?;
    File::open(&rides)?.sync_all()?;
    Ok(RideDir::open(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rides_at_the_same_time_are_the_same() {
        for (a, b, is_same) in [
            ((0, 3600), (0, 3600), true),
            // A head unit switched on later and off earlier.
            ((0, 3600), (300, 3300), true),
            ((0, 3600), (1800, 5400), true),
            ((0, 3600), (1900, 5500), false),
            // One after the other.
            ((0, 3600), (3600, 7200), false),
            ((0, 3600), (9000, 9600), false),
        ] {
            assert_eq!(is_same_time(a, b), is_same, "{a:?} {b:?}");
            assert_eq!(is_same_time(b, a), is_same);
        }
    }
}
