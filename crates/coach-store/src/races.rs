//! The race that the rider prepared last. There is one or none.

use coach_core::model::{LastRace, Record, Source};

use crate::entity::Entity;
use crate::{Area, Error, Reader, Writer};

/// The key of the only one.
const ONLY: &str = "last";

impl Entity for LastRace {
    const TABLE: &'static str = "last_race";
    const NAME: &'static str = "last race";
    const AREA: Area = Area::Races;

    fn key(&self) -> Option<String> {
        Some(ONLY.to_owned())
    }

    /// There is only one, so it does not stay for ever.
    fn unreadable(_key: Option<&str>, _data: &str) -> String {
        "The race you prepared last cannot be read. The next one you prepare takes its place."
            .to_owned()
    }
}

impl Reader<'_> {
    /// The last race; none before the first one, and none if it cannot be read, which is
    /// [told](crate::Store::on_set_aside).
    ///
    /// # Errors
    /// [`Error`].
    pub fn last_race(&self) -> Result<Option<LastRace>, Error> {
        Ok(self.all::<LastRace>()?.pop().map(|record| record.data))
    }
}

impl Writer<'_> {
    /// Keeps a race in the place of the one before.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn set_last_race(&mut self, race: LastRace) -> Result<Record<LastRace>, Error> {
        match self.by_key::<LastRace>(ONLY) {
            Ok(Some(old)) => self.replace(old.id, race, None),
            Ok(None) => self.create(Source::User, race),
            // The rider was told, and has prepared another one.
            Err(Error::Unreadable { .. }) => {
                self.connection()
                    .execute("DELETE FROM last_race WHERE key = ?1", [ONLY])?;
                self.create(Source::User, race)
            }
            Err(error) => Err(error),
        }
    }
}
