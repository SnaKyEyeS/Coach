//! Reading.

use std::cell::RefCell;
use std::collections::BTreeMap;

use coach_core::model::settings::{self, Setting, SettingSpec, SettingType, SettingValue};
use coach_core::model::{
    Conversation, EntityLink, Id, LibraryWorkout, LogEntry, Message, Plan, PlanSession,
    PlannedSession, Profile, ProfileEntry, Proposal, ProposalStatus, Record, Ride, Source,
    SyncState,
};
use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, Params, Row};

use crate::entity::{Entity, target};
use crate::stored::{self, SetAside};
use crate::{Error, change};

/// A consistent view of the data: whatever is read through one reader belongs
/// together. Obtained from [`Store::read`](crate::Store::read), and part of every
/// [`Writer`](crate::Writer).
#[derive(Debug)]
pub struct Reader<'a> {
    connection: &'a Connection,
    /// What could not be read on the way.
    set_aside: RefCell<Vec<SetAside>>,
    /// It is part of a writer.
    is_writing: bool,
}

/// The row of the table `setting` that says the starter workouts have been dealt with.
pub(crate) const STARTERS_MARK: &str = "app.starter_workouts";

/// A setting with the value it has.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingState {
    /// Its description.
    pub spec: &'static SettingSpec,
    /// Its value.
    pub value: SettingValue,
    /// Whether that was chosen, or is only the default.
    pub is_set: bool,
}

/// A row as SQL gives it.
struct Raw {
    id: String,
    key: Option<String>,
    source: String,
    revision: u32,
    created_ms: i64,
    updated_ms: i64,
    data: String,
}

impl Raw {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            key: row.get(1)?,
            source: row.get(2)?,
            revision: row.get(3)?,
            created_ms: row.get(4)?,
            updated_ms: row.get(5)?,
            data: row.get(6)?,
        })
    }

    fn record<T: Entity>(&self) -> Result<Record<T>, SetAside> {
        let parse = || -> Result<Record<T>, Box<dyn std::error::Error>> {
            let data: T = stored::read(&self.data)?;
            if T::IS_CHECKED_AS_READ {
                data.validate()?;
            }
            Ok(Record {
                id: self.id.parse()?,
                source: source_from_text(&self.source)?,
                created_at: Timestamp::from_millisecond(self.created_ms)?,
                updated_at: Timestamp::from_millisecond(self.updated_ms)?,
                revision: self.revision,
                data,
            })
        };
        parse().map_err(|error| SetAside {
            table: T::TABLE,
            what: T::NAME,
            id: self.id.clone(),
            sentence: T::unreadable(self.key.as_deref(), &self.data),
            reason: error.to_string(),
        })
    }
}

/// The name a source is stored under: the one it has in JSON.
pub(crate) fn source_to_text(source: Source) -> Result<String, Error> {
    match serde_json::to_value(source) {
        Ok(serde_json::Value::String(text)) => Ok(text),
        _ => Err(rusqlite::Error::InvalidQuery.into()),
    }
}

fn source_from_text(text: &str) -> Result<Source, serde_json::Error> {
    serde_json::from_value(text.into())
}

impl<'a> Reader<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self {
            connection,
            set_aside: RefCell::default(),
            is_writing: false,
        }
    }

    /// The reader of a writer: what cannot be read is an error, so that nothing is done
    /// as if it were not there.
    pub(crate) fn for_writing(connection: &'a Connection) -> Self {
        Self {
            is_writing: true,
            ..Self::new(connection)
        }
    }

    pub(crate) fn connection(&self) -> &'a Connection {
        self.connection
    }

    /// What could not be read since the last call.
    pub(crate) fn take_set_aside(&self) -> Vec<SetAside> {
        self.set_aside.take()
    }

    /// The records of a table that `clause` picks, in its order. One that cannot be
    /// read is left out, and noted.
    pub(crate) fn select<T: Entity>(
        &self,
        clause: &str,
        parameters: impl Params,
    ) -> Result<Vec<Record<T>>, Error> {
        let mut records = Vec::new();
        for raw in self.rows::<T>(clause, parameters)? {
            match raw.record() {
                Ok(record) => records.push(record),
                Err(unreadable) => self.set_aside.borrow_mut().push(unreadable),
            }
        }
        Ok(records)
    }

    /// The one record that `clause` picks. That it cannot be read is an error: whoever
    /// asks for it by name must not take it for missing.
    fn one<T: Entity>(
        &self,
        clause: &str,
        parameters: impl Params,
    ) -> Result<Option<Record<T>>, Error> {
        let Some(raw) = self.rows::<T>(clause, parameters)?.pop() else {
            return Ok(None);
        };
        raw.record()
            .map(Some)
            .map_err(|unreadable| Error::Unreadable {
                what: T::NAME,
                id: unreadable.id,
                reason: unreadable.reason,
            })
    }

    /// The record that something else is only looked at with. To a reader one that cannot
    /// be read is as one that is not there, and noted: it does not take the rest along.
    fn linked<T: Entity>(
        &self,
        clause: &str,
        parameters: impl Params,
    ) -> Result<Option<Record<T>>, Error> {
        if self.is_writing {
            self.one(clause, parameters)
        } else {
            Ok(self.select(clause, parameters)?.pop())
        }
    }

    fn rows<T: Entity>(&self, clause: &str, parameters: impl Params) -> Result<Vec<Raw>, Error> {
        let sql = format!(
            "SELECT id, key, source, revision, created_ms, updated_ms, data FROM {} {clause}",
            T::TABLE
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(parameters, Raw::read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The record with this identifier, if there is one. Within a write one that cannot
    /// be read is an error; to a reader it is not there.
    ///
    /// # Errors
    /// [`Error`].
    pub fn find<T: Entity>(&self, id: Id<T>) -> Result<Option<Record<T>>, Error> {
        self.linked("WHERE id = ?1", [id.to_string()])
    }

    /// The record with this identifier.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn get<T: Entity>(&self, id: Id<T>) -> Result<Record<T>, Error> {
        let found = self.one("WHERE id = ?1", [id.to_string()])?;
        found.ok_or_else(|| Error::NotFound {
            what: T::NAME,
            id: id.to_string(),
        })
    }

    /// The record that goes by this natural key.
    pub(crate) fn by_key<T: Entity>(&self, key: &str) -> Result<Option<Record<T>>, Error> {
        self.one("WHERE key = ?1", [key])
    }

    /// Every record of a kind, in the order they were made.
    ///
    /// # Errors
    /// [`Error`].
    pub fn all<T: Entity>(&self) -> Result<Vec<Record<T>>, Error> {
        self.select("ORDER BY seq", [])
    }

    /// Whether what a link points to exists.
    ///
    /// # Errors
    /// [`Error`].
    pub fn exists(&self, link: &EntityLink) -> Result<bool, Error> {
        let (table, id) = target(link);
        Ok(self
            .connection
            .prepare_cached(&format!("SELECT 1 FROM {table} WHERE id = ?1"))?
            .exists([id])?)
    }

    /// The rider's figures with their history.
    ///
    /// # Errors
    /// [`Error`].
    pub fn profile(&self) -> Result<Profile, Error> {
        let entries = self.all::<ProfileEntry>()?;
        Ok(entries.into_iter().map(|record| record.data).collect())
    }

    /// The workout with this code, in upper or lower case, among those of a plan
    /// or of no plan.
    ///
    /// # Errors
    /// [`Error`].
    pub fn workout_by_code(
        &self,
        plan: Option<Id<Plan>>,
        code: &str,
    ) -> Result<Option<Record<LibraryWorkout>>, Error> {
        self.one(
            "WHERE plan IS ?1 AND data ->> '$.code' = ?2 COLLATE NOCASE",
            (plan.map(|plan| plan.to_string()), code),
        )
    }

    /// The workouts of a plan.
    ///
    /// # Errors
    /// [`Error`].
    pub fn workouts_of(&self, plan: Id<Plan>) -> Result<Vec<Record<LibraryWorkout>>, Error> {
        self.select("WHERE plan = ?1 ORDER BY seq", [plan.to_string()])
    }

    /// The sessions of a plan as it is written, by week and day; those of one day in the
    /// order they were made.
    ///
    /// # Errors
    /// [`Error`].
    pub fn plan_sessions_of(&self, plan: Id<Plan>) -> Result<Vec<Record<PlanSession>>, Error> {
        let mut sessions: Vec<Record<PlanSession>> =
            self.select("WHERE plan = ?1 ORDER BY seq", [plan.to_string()])?;
        sessions.sort_by_key(|session| (session.data.week, session.data.day));
        Ok(sessions)
    }

    /// The entries of the calendar that a session of a plan was put there as.
    pub(crate) fn rows_of_slot(
        &self,
        slot: Id<PlanSession>,
    ) -> Result<Vec<Record<PlannedSession>>, Error> {
        self.select("WHERE slot = ?1 ORDER BY date, seq", [slot.to_string()])
    }

    /// The entries of the calendar that are of a plan, by day.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sessions_of(&self, plan: Id<Plan>) -> Result<Vec<Record<PlannedSession>>, Error> {
        self.select("WHERE plan = ?1 ORDER BY date, seq", [plan.to_string()])
    }

    /// The sessions planned from one day to another, both included, by day.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sessions_between(
        &self,
        first: Date,
        last: Date,
    ) -> Result<Vec<Record<PlannedSession>>, Error> {
        self.select(
            "WHERE date BETWEEN ?1 AND ?2 ORDER BY date, seq",
            [first.to_string(), last.to_string()],
        )
    }

    /// The session that a ride fulfilled.
    ///
    /// # Errors
    /// [`Error`].
    pub fn session_of_ride(&self, ride: Id<Ride>) -> Result<Option<Record<PlannedSession>>, Error> {
        self.linked("WHERE ride = ?1", [ride.to_string()])
    }

    /// The rides that started from one day to another, both included, oldest
    /// first.
    ///
    /// # Errors
    /// [`Error`].
    pub fn rides_between(&self, first: Date, last: Date) -> Result<Vec<Record<Ride>>, Error> {
        let mut rides: Vec<Record<Ride>> = self.select(
            "WHERE date BETWEEN ?1 AND ?2",
            [first.to_string(), last.to_string()],
        )?;
        rides.sort_by_key(|ride| ride.data.facts.started_at);
        Ok(rides)
    }

    /// The proposals that stand so, oldest first.
    ///
    /// # Errors
    /// [`Error`].
    pub fn proposals(&self, status: ProposalStatus) -> Result<Vec<Record<Proposal>>, Error> {
        let status = serde_json::to_value(status).unwrap_or_default();
        self.select("WHERE status = ?1 ORDER BY seq", [status.as_str()])
    }

    /// The notes of the coaching log about the days from one to another, both
    /// included, by day.
    ///
    /// # Errors
    /// [`Error`].
    pub fn log_between(&self, first: Date, last: Date) -> Result<Vec<Record<LogEntry>>, Error> {
        self.select(
            "WHERE date BETWEEN ?1 AND ?2 ORDER BY date, seq",
            [first.to_string(), last.to_string()],
        )
    }

    /// The messages of a conversation, in order.
    ///
    /// # Errors
    /// [`Error`].
    pub fn messages(&self, conversation: Id<Conversation>) -> Result<Vec<Record<Message>>, Error> {
        self.select(
            "WHERE conversation = ?1 ORDER BY seq",
            [conversation.to_string()],
        )
    }

    /// Where something stands on a platform, if it was ever sent there. That it cannot
    /// be read is an error for everybody: taken for "never", it would be sent again.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sync_state(
        &self,
        platform: &str,
        entity: EntityLink,
    ) -> Result<Option<Record<SyncState>>, Error> {
        let (_, id) = target(&entity);
        self.one(
            "WHERE target = ?1 AND ?2 IN (SELECT value FROM json_each(data, '$.entity'))",
            [platform, &id],
        )
    }

    /// Where a thing stands on every platform, and with every account of one.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sync_states_of(&self, entity: EntityLink) -> Result<Vec<Record<SyncState>>, Error> {
        let (_, id) = target(&entity);
        self.select(
            "WHERE ?1 IN (SELECT value FROM json_each(data, '$.entity'))",
            [&id],
        )
    }

    /// Where everything stands that was ever to be sent to a platform.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sync_states_for(&self, platform: &str) -> Result<Vec<Record<SyncState>>, Error> {
        self.select("WHERE target = ?1 ORDER BY seq", [platform])
    }

    /// What waits to be done on a platform, longest waiting first.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sync_waiting(&self, platform: &str) -> Result<Vec<Record<SyncState>>, Error> {
        let mut waiting: Vec<Record<SyncState>> = self.select(
            "WHERE target = ?1 AND waiting_since IS NOT NULL",
            [platform],
        )?;
        waiting.sort_by_key(|state| state.data.pending.as_ref().map(|pending| pending.since));
        Ok(waiting)
    }

    /// What the rider has left as it is of an account's, each with the mark of what was
    /// there then: see [`Writer::leave_alone`](crate::Writer::leave_alone).
    ///
    /// # Errors
    /// [`Error`].
    pub fn left_alone(&self, account: &str) -> Result<BTreeMap<String, String>, Error> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT difference, mark FROM left_alone WHERE account = ?1")?;
        let rows = statement.query_map([account], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether the library has had its turn for the workouts that come with the app; see
    /// [`Writer::settle_starters`](crate::Writer::settle_starters).
    ///
    /// # Errors
    /// [`Error`].
    pub fn are_starters_settled(&self) -> Result<bool, Error> {
        let mark = self
            .connection
            .prepare_cached("SELECT 1 FROM setting WHERE key = ?1")?
            .query_row([STARTERS_MARK], |_| Ok(()))
            .optional()?;
        Ok(mark.is_some())
    }

    /// The value of a setting.
    ///
    /// # Errors
    /// [`Error`].
    pub fn setting<T: SettingType>(&self, setting: &Setting<T>) -> Result<T, Error> {
        let state = self.setting_state(&setting.spec)?;
        T::from_value(state.value)
            .or_else(|| T::from_value(setting.spec.default_value()))
            .ok_or_else(|| Error::Unreadable {
                what: "setting",
                id: setting.spec.key.to_owned(),
                reason: "its description is of another type".to_owned(),
            })
    }

    /// Every setting with its value, in the order of the settings screen.
    ///
    /// # Errors
    /// [`Error`].
    pub fn settings(&self) -> Result<Vec<SettingState>, Error> {
        settings::ALL
            .iter()
            .map(|spec| {
                let state = self.setting_state(spec)?;
                Ok(SettingState { spec, ..state })
            })
            .collect()
    }

    /// A stored value that the setting does not take any more, after a change of
    /// its description, counts as not set. That is noted.
    fn setting_state(&self, spec: &SettingSpec) -> Result<SettingState, Error> {
        let known = settings::find(spec.key)
            .ok_or_else(|| settings::SettingError::Unknown(spec.key.to_owned()))?;
        let stored: Option<String> = self
            .connection
            .prepare_cached("SELECT value FROM setting WHERE key = ?1")?
            .query_row([spec.key], |row| row.get(0))
            .optional()?;
        let value = stored.and_then(|json| {
            let value = serde_json::from_str::<SettingValue>(&json)
                .map_err(|error| error.to_string())
                .and_then(|value| match known.check(&value) {
                    Ok(()) => Ok(value),
                    Err(error) => Err(error.to_string()),
                });
            let refused = |reason| SetAside {
                table: "setting",
                what: "setting",
                id: known.key.to_owned(),
                sentence: format!(
                    "The setting \"{}\" is at its default: what it was set to is not taken.",
                    known.label
                ),
                reason,
            };
            value
                .map_err(|reason| self.set_aside.borrow_mut().push(refused(reason)))
                .ok()
        });
        Ok(SettingState {
            spec: known,
            is_set: value.is_some(),
            value: value.unwrap_or_else(|| known.default_value()),
        })
    }

    pub(crate) fn counters(&self) -> Result<change::Counters, Error> {
        change::counters(self.connection)
    }
}
