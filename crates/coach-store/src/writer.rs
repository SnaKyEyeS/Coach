//! Writing: the rules that hold for every kind of record. What is particular to
//! one part of the data is in the module of that part.

use std::collections::BTreeSet;
use std::fmt;
use std::ops::Deref;

use coach_core::model::settings::{self, SettingValue};
use coach_core::model::{
    Conversation, Former, Id, LibraryWorkout, Message, ProfileEntry, Record, Reversal, Source,
    SyncState,
};
use coach_core::problem::Report;
use coach_core::workout::Workout;
use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::Connection;

use crate::entity::{Editable, Entity};
use crate::reader::{STARTERS_MARK, source_to_text};
use crate::{Area, Error, IdSource, Reader};

/// A transaction: everything written through one writer is kept, or nothing.
/// Obtained from [`Store::write`](crate::Store::write). It reads what it has
/// written.
pub struct Writer<'a> {
    reader: Reader<'a>,
    now: Timestamp,
    today: Date,
    ids: &'a IdSource,
    touched: BTreeSet<Area>,
    /// How to take back what is written, while somebody wants to know.
    pub(crate) reversal: Option<Vec<Reversal>>,
}

// Written out: a source of identifiers has nothing to show.
impl fmt::Debug for Writer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Writer")
            .field("now", &self.now)
            .field("touched", &self.touched)
            .finish_non_exhaustive()
    }
}

impl<'a> Deref for Writer<'a> {
    type Target = Reader<'a>;

    fn deref(&self) -> &Reader<'a> {
        &self.reader
    }
}

impl<'a> Writer<'a> {
    pub(crate) fn new(
        connection: &'a Connection,
        now: Timestamp,
        today: Date,
        ids: &'a IdSource,
    ) -> Self {
        Self {
            reader: Reader::for_writing(connection),
            now,
            today,
            ids,
            touched: BTreeSet::new(),
            reversal: None,
        }
    }

    /// The time of this transaction.
    #[must_use]
    pub fn now(&self) -> Timestamp {
        self.now
    }

    /// The day where the rider is, at the time of this transaction.
    #[must_use]
    pub fn today(&self) -> Date {
        self.today
    }

    pub(crate) fn touched(&self) -> &BTreeSet<Area> {
        &self.touched
    }

    /// Stores something new.
    ///
    /// # Errors
    /// [`Error::Invalid`], [`Error::Duplicate`], or another [`Error`].
    pub fn insert<T: Editable>(&mut self, source: Source, data: T) -> Result<Record<T>, Error> {
        allow(None, &data)?;
        self.create(source, data)
    }

    /// Puts new content in place of the old. `seen` is the revision the change
    /// was made for, if it matters that nothing has happened since.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Stale`], [`Error::Invalid`],
    /// [`Error::Duplicate`], or another [`Error`].
    pub fn update<T: Editable>(
        &mut self,
        id: Id<T>,
        data: T,
        seen: Option<u32>,
    ) -> Result<Record<T>, Error> {
        let old = self.get(id)?.data;
        allow(Some(&old), &data)?;
        if let Some(refusal) = T::forbids(&old, &data) {
            return Err(refusal);
        }
        self.replace(id, data, seen)
    }

    /// Changes part of the content.
    ///
    /// # Errors
    /// As [`update`](Self::update).
    pub fn edit<T: Editable>(
        &mut self,
        id: Id<T>,
        change: impl FnOnce(&mut T),
    ) -> Result<Record<T>, Error> {
        let mut data = self.get(id)?.data;
        change(&mut data);
        self.update(id, data, None)
    }

    /// Deletes a record. What that means for others is told where each kind is
    /// written about: `following.rs` for plans.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn delete<T: Editable>(&mut self, id: Id<T>) -> Result<(), Error> {
        self.remove(id)
    }

    /// [`insert`](Self::insert) for every kind.
    pub(crate) fn create<T: Entity>(
        &mut self,
        source: Source,
        data: T,
    ) -> Result<Record<T>, Error> {
        let id = Id::from_parts(self.now, (self.ids)());
        self.create_as(id, source, data)
    }

    /// As [`create`](Self::create), under an identifier that is given.
    pub(crate) fn create_as<T: Entity>(
        &mut self,
        id: Id<T>,
        source: Source,
        data: T,
    ) -> Result<Record<T>, Error> {
        let record = Record {
            id,
            source,
            created_at: self.now,
            updated_at: self.now,
            revision: 1,
            data,
        };
        self.put(record)
    }

    /// Stores a record that is not there, as it is.
    pub(crate) fn put<T: Entity>(&mut self, record: Record<T>) -> Result<Record<T>, Error> {
        let id = record.id;
        self.check(id, &record.data, None)?;
        let sql = format!(
            "INSERT INTO {} (id, key, source, revision, created_ms, updated_ms, data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            T::TABLE
        );
        self.connection().prepare_cached(&sql)?.execute((
            id.to_string(),
            record.data.key(),
            source_to_text(record.source)?,
            record.revision,
            record.created_at.as_millisecond(),
            self.now.as_millisecond(),
            to_json(&record)?,
        ))?;
        self.touched.insert(T::AREA);
        self.note_change::<T>(id, None, Some(record.revision))?;
        T::settle(&record, self)?;
        Ok(record)
    }

    /// [`update`](Self::update) for every kind.
    pub(crate) fn replace<T: Entity>(
        &mut self,
        id: Id<T>,
        data: T,
        seen: Option<u32>,
    ) -> Result<Record<T>, Error> {
        let old = self.get(id)?;
        check_revision::<T>(seen, old.revision)?;
        if data == old.data {
            return Ok(old);
        }
        self.check(id, &data, Some(&old.data))?;
        self.note_change(id, Some(&old), Some(old.revision + 1))?;
        let record = Record {
            updated_at: self.now,
            revision: old.revision + 1,
            data,
            ..old
        };
        let sql = format!(
            "UPDATE {} SET key = ?2, revision = ?3, updated_ms = ?4, data = ?5 WHERE id = ?1",
            T::TABLE
        );
        self.connection().prepare_cached(&sql)?.execute((
            id.to_string(),
            record.data.key(),
            record.revision,
            self.now.as_millisecond(),
            to_json(&record)?,
        ))?;
        self.touched.insert(T::AREA);
        T::settle(&record, self)?;
        Ok(record)
    }

    /// [`delete`](Self::delete) for every kind.
    pub(crate) fn remove<T: Entity>(&mut self, id: Id<T>) -> Result<(), Error> {
        let old = self.get(id)?;
        T::release(id, self)?;
        self.connection()
            .prepare_cached(&format!("DELETE FROM {} WHERE id = ?1", T::TABLE))?
            .execute([id.to_string()])?;
        self.touched.insert(T::AREA);
        self.note_change(id, Some(&old), None)?;
        Ok(())
    }

    /// Keeps how to take a change back, if that is wanted.
    fn note_change<T: Entity>(
        &mut self,
        id: Id<T>,
        before: Option<&Record<T>>,
        after: Option<u32>,
    ) -> Result<(), Error> {
        let Some(reversal) = &mut self.reversal else {
            return Ok(());
        };
        let before = before
            .map(|old| {
                Ok::<_, Error>(Former {
                    source: old.source,
                    created_at: old.created_at,
                    revision: old.revision,
                    data: serde_json::to_value(&old.data).map_err(unwritable)?,
                })
            })
            .transpose()?;
        reversal.push(Reversal::Thing {
            kind: T::TABLE.to_owned(),
            id: id.to_string(),
            before,
            after,
        });
        Ok(())
    }

    /// Everything that has to hold before `data` is stored under `id`.
    fn check<T: Entity>(&self, id: Id<T>, data: &T, old: Option<&T>) -> Result<(), Error> {
        let mut report = Report::default();
        data.check(&mut report);
        data.check_against(id, self, &mut report)?;
        // What was already named may have gone since: that is no fault of this
        // change.
        let known = old.map(T::links).unwrap_or_default();
        for (place, link) in data.links() {
            if !known.contains(&(place, link)) && !self.exists(&link)? {
                report.field(place, |report| report.problem("does not exist"));
            }
        }
        report.finish().map_err(|problems| Error::Invalid {
            what: T::NAME,
            problems,
        })?;
        if let Some(key) = data.key()
            && self.by_key::<T>(&key)?.is_some_and(|other| other.id != id)
        {
            return Err(Error::Duplicate { what: T::NAME, key });
        }
        Ok(())
    }

    /// Carries `attempt` out and undoes it again: tells whether it would work, or what
    /// would be of it.
    ///
    /// # Errors
    /// Those of `attempt`, and of the database.
    pub fn rehearse<R>(
        &mut self,
        attempt: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let touched = self.touched.clone();
        self.connection().execute_batch("SAVEPOINT rehearsal")?;
        let result = attempt(self);
        self.connection()
            .execute_batch("ROLLBACK TO rehearsal; RELEASE rehearsal")?;
        self.touched = touched;
        result
    }

    /// Gives a figure of the profile a value from a day on. A value it already
    /// has from that very day is replaced.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn set_profile(
        &mut self,
        source: Source,
        entry: ProfileEntry,
    ) -> Result<Record<ProfileEntry>, Error> {
        let key = entry.key().unwrap_or_default();
        match self.by_key::<ProfileEntry>(&key)? {
            Some(old) => self.replace(old.id, entry, None),
            None => self.create(source, entry),
        }
    }

    /// Stores where something stands on a platform, in place of what was known.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn set_sync_state(&mut self, state: SyncState) -> Result<Record<SyncState>, Error> {
        match self.sync_state(&state.target, state.entity)? {
            Some(old) => self.replace(old.id, state, None),
            None => self.create(Source::App, state),
        }
    }

    /// Notes that the rider leaves `difference` of an account as it is while what is there
    /// has this `mark`.
    ///
    /// # Errors
    /// [`Error`].
    pub fn leave_alone(
        &mut self,
        account: &str,
        difference: &str,
        mark: &str,
    ) -> Result<(), Error> {
        self.connection().execute(
            "INSERT INTO left_alone (account, difference, mark, left_ms) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, difference) DO UPDATE
             SET mark = excluded.mark, left_ms = excluded.left_ms",
            (account, difference, mark, self.now.as_millisecond()),
        )?;
        self.touched.insert(Area::Sync);
        Ok(())
    }

    /// Forgets that he left it: what is there has changed since.
    ///
    /// # Errors
    /// [`Error`].
    pub fn forget_left_alone(&mut self, account: &str, difference: &str) -> Result<(), Error> {
        let gone = self.connection().execute(
            "DELETE FROM left_alone WHERE account = ?1 AND difference = ?2",
            (account, difference),
        )?;
        if gone > 0 {
            self.touched.insert(Area::Sync);
        }
        Ok(())
    }

    /// Puts the workouts that come with the app into the library, once in the life of the
    /// data, each unless a workout of the library has its name already. With none to give
    /// the turn is still to come. How many were put in.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn settle_starters(&mut self, starters: &[Workout]) -> Result<usize, Error> {
        if starters.is_empty() || self.are_starters_settled()? {
            return Ok(0);
        }
        let taken: BTreeSet<String> = self
            .all::<LibraryWorkout>()?
            .into_iter()
            .map(|record| record.data.workout.name)
            .collect();
        let given: Vec<&Workout> = starters
            .iter()
            .filter(|starter| !taken.contains(&starter.name))
            .collect();
        for &workout in &given {
            self.insert(
                Source::App,
                LibraryWorkout {
                    code: None,
                    plan: None,
                    workout: workout.clone(),
                },
            )?;
        }
        self.connection().execute(
            "INSERT INTO setting (key, value, source, updated_ms) VALUES (?1, 'true', ?2, ?3)",
            (
                STARTERS_MARK,
                source_to_text(Source::App)?,
                self.now.as_millisecond(),
            ),
        )?;
        Ok(given.len())
    }

    /// Gives a setting a value.
    ///
    /// # Errors
    /// [`Error::Setting`], or another [`Error`].
    pub fn set_setting(
        &mut self,
        source: Source,
        key: &str,
        value: &SettingValue,
    ) -> Result<(), Error> {
        let spec = settings::check(key, value)?;
        if self.reversal.is_some() {
            let known = self
                .settings()?
                .into_iter()
                .find(|s| s.spec.key == spec.key);
            let change = Reversal::Setting {
                key: key.to_owned(),
                before: known.filter(|state| state.is_set).map(|state| state.value),
                after: value.clone(),
            };
            self.reversal.get_or_insert_default().push(change);
        }
        let json = serde_json::to_string(value).map_err(unwritable)?;
        self.connection()
            .prepare_cached(
                "INSERT INTO setting (key, value, source, updated_ms) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (key) DO UPDATE
                 SET value = excluded.value, source = excluded.source,
                     updated_ms = excluded.updated_ms",
            )?
            .execute((
                key,
                json,
                source_to_text(source)?,
                self.now.as_millisecond(),
            ))?;
        self.touch_setting(spec.key);
        Ok(())
    }

    fn touch_setting(&mut self, key: &str) {
        self.touched.insert(Area::Settings);
        // How long a test session takes hangs on it, and what of it goes elsewhere.
        if key == settings::FTP_TEST.spec.key {
            self.touched.insert(Area::Calendar);
        }
    }

    /// Gives a setting its default value again.
    ///
    /// # Errors
    /// [`Error::Setting`] if there is no such setting, or another [`Error`].
    pub fn reset_setting(&mut self, key: &str) -> Result<(), Error> {
        let spec =
            settings::find(key).ok_or_else(|| settings::SettingError::Unknown(key.to_owned()))?;
        self.connection()
            .execute("DELETE FROM setting WHERE key = ?1", [spec.key])?;
        self.touch_setting(spec.key);
        Ok(())
    }

    /// The messages go with the conversation.
    pub(crate) fn release_conversation(&mut self, id: Id<Conversation>) -> Result<(), Error> {
        for message in self.messages(id)? {
            self.remove::<Message>(message.id)?;
        }
        Ok(())
    }
}

/// Whether whoever uses the store may write `data` in place of `old`.
fn allow<T: Editable>(old: Option<&T>, data: &T) -> Result<(), Error> {
    let mut report = Report::default();
    T::allows(old, data, &mut report);
    report.finish().map_err(|problems| Error::Invalid {
        what: T::NAME,
        problems,
    })
}

/// Whether a change that was made for revision `seen` still applies.
pub(crate) fn check_revision<T: Entity>(seen: Option<u32>, current: u32) -> Result<(), Error> {
    match seen {
        Some(seen) if seen != current => Err(Error::Stale {
            what: T::NAME,
            seen,
            current,
        }),
        _ => Ok(()),
    }
}

fn to_json<T: Entity>(record: &Record<T>) -> Result<String, Error> {
    serde_json::to_string(&record.data).map_err(unwritable)
}

/// The types of the model are all texts, numbers and lists of them, which cannot
/// fail to be written.
fn unwritable(error: serde_json::Error) -> Error {
    rusqlite::Error::ToSqlConversionFailure(error.into()).into()
}
