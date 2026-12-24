//! Reading.

use coach_core::model::settings::{self, Setting, SettingSpec, SettingType, SettingValue};
use coach_core::model::{
    Conversation, EntityLink, Id, LibraryWorkout, LogEntry, Message, Plan, PlannedSession, Profile,
    ProfileEntry, Proposal, ProposalStatus, Record, Ride, Source, SyncState,
};
use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, Params, Row};

use crate::entity::{Entity, target};
use crate::{Error, change};

/// A consistent view of the data: whatever is read through one reader belongs
/// together. Obtained from [`Store::read`](crate::Store::read), and part of every
/// [`Writer`](crate::Writer).
#[derive(Debug)]
pub struct Reader<'a> {
    connection: &'a Connection,
}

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
            source: row.get(1)?,
            revision: row.get(2)?,
            created_ms: row.get(3)?,
            updated_ms: row.get(4)?,
            data: row.get(5)?,
        })
    }

    fn into_record<T: Entity>(self) -> Result<Record<T>, Error> {
        let parse = || -> Result<Record<T>, Box<dyn std::error::Error>> {
            Ok(Record {
                id: self.id.parse()?,
                source: source_from_text(&self.source)?,
                created_at: Timestamp::from_millisecond(self.created_ms)?,
                updated_at: Timestamp::from_millisecond(self.updated_ms)?,
                revision: self.revision,
                data: serde_json::from_str(&self.data)?,
            })
        };
        parse().map_err(|error| Error::Unreadable {
            what: T::NAME,
            id: self.id.clone(),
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
        Self { connection }
    }

    pub(crate) fn connection(&self) -> &'a Connection {
        self.connection
    }

    /// The records of a table that `clause` picks, in its order.
    pub(crate) fn select<T: Entity>(
        &self,
        clause: &str,
        parameters: impl Params,
    ) -> Result<Vec<Record<T>>, Error> {
        let sql = format!(
            "SELECT id, source, revision, created_ms, updated_ms, data FROM {} {clause}",
            T::TABLE
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(parameters, Raw::read)?;
        rows.map(|raw| raw?.into_record()).collect()
    }

    /// The record with this identifier, if there is one.
    ///
    /// # Errors
    /// [`Error`].
    pub fn find<T: Entity>(&self, id: Id<T>) -> Result<Option<Record<T>>, Error> {
        Ok(self.select("WHERE id = ?1", [id.to_string()])?.pop())
    }

    /// The record with this identifier.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn get<T: Entity>(&self, id: Id<T>) -> Result<Record<T>, Error> {
        self.find(id)?.ok_or_else(|| Error::NotFound {
            what: T::NAME,
            id: id.to_string(),
        })
    }

    /// The record that goes by this natural key.
    pub(crate) fn by_key<T: Entity>(&self, key: &str) -> Result<Option<Record<T>>, Error> {
        Ok(self.select("WHERE key = ?1", [key])?.pop())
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
        let mut found: Vec<Record<LibraryWorkout>> = self.select(
            "WHERE plan IS ?1 AND data ->> '$.code' = ?2 COLLATE NOCASE",
            (plan.map(|plan| plan.to_string()), code),
        )?;
        Ok(found.pop())
    }

    /// The workouts of a plan.
    ///
    /// # Errors
    /// [`Error`].
    pub fn workouts_of(&self, plan: Id<Plan>) -> Result<Vec<Record<LibraryWorkout>>, Error> {
        self.select("WHERE plan = ?1 ORDER BY seq", [plan.to_string()])
    }

    /// The sessions of a plan, by day.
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
        Ok(self.select("WHERE ride = ?1", [ride.to_string()])?.pop())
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

    /// Where something stands on a platform, if it was ever sent there.
    ///
    /// # Errors
    /// [`Error`].
    pub fn sync_state(
        &self,
        platform: &str,
        entity: EntityLink,
    ) -> Result<Option<Record<SyncState>>, Error> {
        let (_, id) = target(&entity);
        Ok(self
            .select(
                "WHERE target = ?1 AND ?2 IN (SELECT value FROM json_each(data, '$.entity'))",
                [platform, &id],
            )?
            .pop())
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
    /// its description, counts as not set.
    fn setting_state(&self, spec: &SettingSpec) -> Result<SettingState, Error> {
        let known = settings::find(spec.key)
            .ok_or_else(|| settings::SettingError::Unknown(spec.key.to_owned()))?;
        let stored: Option<String> = self
            .connection
            .prepare_cached("SELECT value FROM setting WHERE key = ?1")?
            .query_row([spec.key], |row| row.get(0))
            .optional()?;
        let value = stored
            .and_then(|json| serde_json::from_str::<SettingValue>(&json).ok())
            .filter(|value| known.check(value).is_ok());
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
