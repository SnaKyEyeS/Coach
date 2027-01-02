//! What Coach keeps: the rider, the plans, the library, the rides, the devices,
//! the settings and the talk with the coach.
//!
//! ```text
//! coach.db     everything but the rides themselves, in SQLite
//! backups/     copies of coach.db
//! rides/       the rides, as coach-record writes them; the database has an index
//! ```
//!
//! # Use
//!
//! ```
//! # let root = tempfile::tempdir()?;
//! use coach_core::model::{PlannedSession, ProfileEntry, ProfileValue, Source};
//! use coach_store::{DataDir, Store};
//! use jiff::civil::date;
//!
//! let store = Store::open(DataDir::at(root.path()))?;
//! let session = store.write(|writer| {
//!     writer.set_profile(Source::User, ProfileEntry {
//!         from: date(2026, 12, 7),
//!         value: ProfileValue::Ftp(190),
//!         note: String::new(),
//!     })?;
//!     writer.insert(Source::User, PlannedSession::new(date(2026, 12, 26), "Long ride"))
//! })?;
//! let ftp = store.read(|reader| Ok(reader.profile()?.on(session.data.date).ftp))?;
//! assert_eq!(ftp.map(|watts| watts.0), Some(190));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Rules
//!
//! - Every write goes through a [`Writer`], in a transaction, and is checked:
//!   the value by itself ([`Validate`](coach_core::problem::Validate)), that what
//!   it names exists, and that it does not take another's code, address or day.
//! - The types are those of [`coach_core::model`]. The database holds each as
//!   JSON beside its identity and history; what queries need is derived from
//!   that by the database itself.
//! - A row that cannot be read does not keep the others from being read; it is told by
//!   [`Store::on_set_aside`].
//! - What may change in the stored types, and how, is told in `schema.rs`.
//! - [`change`] says how others learn what was written, also by another process.
//! - [`rides`] says how rides get into the index.
//!
//! To add a kind of thing: its type in `coach_core::model`, a migration with its
//! table, and an [`Entity`] implementation. Reading, writing, checks, history and
//! notification then work.

mod backup;
mod calendar;
pub mod change;
mod data_dir;
mod entity;
mod error;
mod following;
pub mod imports;
mod proposals;
mod races;
mod reader;
pub mod rides;
mod schema;
mod store;
mod stored;
mod waiting;
mod writer;

pub use calendar::ImportedPlan;
pub use change::Area;
pub use data_dir::{DataDir, DataDirError};
pub use entity::{Editable, Entity};
pub use error::{Error, RIDDEN};
pub use proposals::HandChange;
pub use reader::{Reader, SettingState};
pub use rides::{IndexReport, Reindex};
pub use store::{Clock, IdSource, Store, counted_ids, random_ids};
pub use stored::SetAside;
pub use writer::Writer;
