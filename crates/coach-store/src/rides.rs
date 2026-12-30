//! The index of the rides on disk.
//!
//! A ride is its journal, in its own directory (see [`coach_record::store`]).
//! The database only holds the numbers made from it, to list and to search, and
//! what the rider adds. The numbers can be made again at any time, for one ride
//! or for all: a ride keeps its identifier, which follows from its start and its
//! directory, even if the database is lost.

use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use coach_core::metrics::{CURVE_SECONDS, best_averages};
use coach_core::model::{
    BestPower, Id, JournalStamp, PlannedSession, RaceFacts, Record, Ride, RideAnnotations, RideBar,
    RideFacts, RideLook, RideOrigin, Source,
};
use coach_record::Ride as RecordedRide;
use coach_record::store::{RideDir, RideStore};
use jiff::Timestamp;
use jiff::tz::Offset;

use crate::imports::{self, ImportNote};
use crate::{Error, Store, Writer};

/// Which rides to read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reindex {
    /// Those whose journal is new or has changed.
    Changed,
    /// All, for when the way the numbers are made has changed.
    All,
}

/// What came of looking at the rides on disk.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IndexReport {
    /// Rides that were not in the index.
    pub added: Vec<Id<Ride>>,
    /// Rides whose numbers were made again and are different.
    pub updated: Vec<Id<Ride>>,
    /// Directories of rides that are being recorded, or were left so by a crash:
    /// recover them first ([`coach_record::recover`]).
    pub unfinished: Vec<String>,
    /// Rides that could not be read, with the reason. One without a single
    /// recorded second is among them.
    pub unreadable: Vec<(String, String)>,
    /// Rides in the index whose directory is not there. They stay in the index
    /// with what the rider wrote: the disk may only be away.
    pub missing: Vec<Id<Ride>>,
}

impl Store {
    /// The directory of recorded rides: where the ride session writes them.
    #[must_use]
    pub fn ride_store(&self) -> RideStore {
        RideStore::new(self.data_dir().rides())
    }

    /// The directory of a ride of the index.
    #[must_use]
    pub fn ride_dir(&self, ride: &Ride) -> RideDir {
        RideDir::open(self.data_dir().rides().join(&ride.directory))
    }

    /// Brings the index in line with the rides on disk. Slow with
    /// [`Reindex::All`]: every journal is read.
    ///
    /// # Errors
    /// [`Error`] if the directory cannot be listed or the database fails. A ride
    /// that cannot be read does not stop the others.
    pub fn index_rides(&self, which: Reindex) -> Result<IndexReport, Error> {
        let rides = self.ride_store();
        let mut report = IndexReport::default();
        let mut known: BTreeMap<String, Record<Ride>> = self
            .read(|reader| reader.all::<Ride>())?
            .into_iter()
            .map(|record| (record.data.directory.clone(), record))
            .collect();
        for dir in rides.rides().map_err(Error::io(self.data_dir().rides()))? {
            let name = directory(&dir);
            let old = known.remove(&name);
            if !dir.state().finished || dir.is_being_recorded().unwrap_or(false) {
                report.unfinished.push(name);
                continue;
            }
            let is_same = |old: &Record<Ride>| stamp(&dir).is_ok_and(|s| s == old.data.journal);
            if which == Reindex::Changed && old.as_ref().is_some_and(is_same) {
                continue;
            }
            match self.index_ride(&dir) {
                Ok(record) => match old {
                    None => report.added.push(record.id),
                    Some(old) if old.revision != record.revision => report.updated.push(record.id),
                    Some(_) => {}
                },
                Err(Error::Ride { directory, reason }) => {
                    report.unreadable.push((directory, reason));
                }
                // Its place in the index, with what the rider wrote to it.
                Err(Error::Unreadable { reason, .. }) => report.unreadable.push((name, reason)),
                Err(error) => return Err(error),
            }
        }
        report.missing = known.into_values().map(|record| record.id).collect();
        Ok(report)
    }

    /// Puts a ride into the index, or makes its numbers again. To be called when
    /// a ride has been finalised.
    ///
    /// # Errors
    /// [`Error::Ride`] if the journal cannot be read, or another [`Error`].
    pub fn index_ride(&self, dir: &RideDir) -> Result<Record<Ride>, Error> {
        // Before the database is locked: this takes a while.
        let (journal, facts) = read(dir).map_err(|reason| Error::Ride {
            directory: directory(dir),
            reason,
        })?;
        self.write(|writer| {
            let directory = directory(dir);
            let Some(old) = writer.by_key::<Ride>(&directory)? else {
                let id = Id::derived(facts.started_at, &directory);
                let note = ImportNote::of(dir);
                let (origin, source) = match note {
                    None => (RideOrigin::App, Source::App),
                    Some(_) => (RideOrigin::Import, Source::Import),
                };
                let ride = Ride {
                    directory,
                    origin,
                    journal,
                    facts,
                    annotations: RideAnnotations {
                        title: note.and_then(|note| note.title),
                        ..RideAnnotations::default()
                    },
                    look: None,
                    link_refused: false,
                };
                return writer.create_as(id, source, ride);
            };
            let ride = Ride {
                journal,
                facts,
                ..old.data
            };
            writer.replace(old.id, ride, None)
        })
    }

    /// Deletes a ride: its directory and its place in the index. A session it
    /// fulfilled is to do again.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Io`] if the files cannot be deleted, or
    /// another [`Error`].
    pub fn delete_ride(&self, id: Id<Ride>) -> Result<(), Error> {
        self.write(|writer| {
            let ride = writer.get(id)?.data;
            writer.remove(id)?;
            // Last: if it fails, the index stays as it was.
            let dir = self.ride_dir(&ride);
            if dir.path().exists() {
                let path = dir.path().to_owned();
                imports::delete(&dir)
                    .and_then(|()| dir.delete())
                    .map_err(Error::io(path))?;
            }
            Ok(())
        })
    }
}

impl Writer<'_> {
    /// Replaces what the rider added to a ride.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Invalid`], or another [`Error`].
    pub fn annotate_ride(
        &mut self,
        id: Id<Ride>,
        annotations: RideAnnotations,
    ) -> Result<Record<Ride>, Error> {
        let ride = Ride {
            annotations,
            ..self.get(id)?.data
        };
        self.replace(id, ride, None)
    }

    /// Replaces the coach's look at a ride.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Invalid`], or another [`Error`].
    pub fn set_ride_look(
        &mut self,
        id: Id<Ride>,
        look: Option<RideLook>,
    ) -> Result<Record<Ride>, Error> {
        let ride = Ride {
            look,
            ..self.get(id)?.data
        };
        self.replace(id, ride, None)
    }

    /// Notes that the rider says a ride was not a planned session.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn refuse_link(&mut self, id: Id<Ride>) -> Result<Record<Ride>, Error> {
        let ride = Ride {
            link_refused: true,
            ..self.get(id)?.data
        };
        self.replace(id, ride, None)
    }

    pub(crate) fn release_ride(&mut self, id: Id<Ride>) -> Result<(), Error> {
        if let Some(session) = self.session_of_ride(id)? {
            self.edit(session.id, PlannedSession::release_ride)?;
        }
        Ok(())
    }
}

/// The name of a ride's directory.
fn directory(dir: &RideDir) -> String {
    let name = dir.path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn stamp(dir: &RideDir) -> Result<JournalStamp, Box<dyn std::error::Error>> {
    let file = fs::metadata(dir.journal_path())?;
    Ok(JournalStamp {
        bytes: file.len(),
        modified: Timestamp::try_from(file.modified()?)?,
    })
}

/// Makes the numbers of a ride from its journal.
fn read(dir: &RideDir) -> Result<(JournalStamp, RideFacts), String> {
    // Taken first: if the journal changes meanwhile, it is read again next time.
    let stamp = stamp(dir).map_err(|error| error.to_string())?;
    let mut journal = dir.read_journal().map_err(|error| error.to_string())?;
    let ride = RecordedRide::read(&mut journal).map_err(|error| error.to_string())?;
    Ok((stamp, facts(&ride)))
}

fn facts(ride: &RecordedRide) -> RideFacts {
    let summary = ride.summary();
    let powers: Vec<_> = ride.seconds().map(|second| second.power).collect();
    let best = best_averages(&powers, &CURVE_SECONDS);
    let totals = &summary.totals;
    let header = &ride.header;
    let offset = header
        .utc_offset_s
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC);
    RideFacts {
        started_at: summary.started_at,
        date: offset.to_datetime(summary.started_at).date(),
        workout: header.workout.as_ref().map(|workout| workout.name.clone()),
        elapsed_s: seconds(summary.elapsed),
        timer_s: seconds(summary.timer),
        distance_m: summary.distance_m,
        ascent_m: summary.ascent_m,
        work_kj: totals.work_kj,
        average_power_w: totals.average_power,
        normalized_power_w: totals.normalized_power,
        max_power_w: totals.max_power,
        average_heart_rate: totals.average_heart_rate,
        max_heart_rate: totals.max_heart_rate,
        average_cadence: totals.average_cadence,
        intensity: totals.intensity_factor,
        load: totals.load,
        zone_seconds: totals.time_in_zones.map(seconds),
        shape: ride
            .shape()
            .into_iter()
            .map(|(length, watts)| RideBar {
                seconds: seconds(length),
                watts: watts.map(tenths),
            })
            .collect(),
        best_powers: CURVE_SECONDS
            .iter()
            .zip(best)
            .filter_map(|(&seconds, best)| {
                let watts = tenths(best?.value);
                // Nothing measured it, or nobody pedalled.
                (watts > 0.0).then_some(BestPower { seconds, watts })
            })
            .collect(),
        ftp_w: header.athlete.ftp_w,
        weight_kg: header.athlete.weight_kg.map(f64::from),
        race: race_facts(ride),
    }
}

fn race_facts(ride: &RecordedRide) -> Option<RaceFacts> {
    let bots = ride.header.race.as_ref()?.bots.len();
    let person = ride.race.as_ref()?.person()?;
    Some(RaceFacts {
        rank: u32::try_from(person.rank).ok()?,
        riders: u32::try_from(bots + 1).ok()?,
        is_finished: person.time_s.is_some(),
    })
}

/// Precise enough for a picture, and short to write.
fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn seconds(duration: Duration) -> u32 {
    duration.as_secs_f64().round() as u32
}
