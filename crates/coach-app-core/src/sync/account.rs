//! The account of intervals.icu: tried, kept in a file of its own, and forgotten. With it
//! go what the rider wants sent there: he said that of this account and of no other.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::Arc;

use coach_core::model::settings::{
    MIRROR_CALENDAR, SettingError, SettingValue, UPLOAD_RIDES, find,
};
use coach_core::model::{EntityLink, Id, ProposalStatus, Ride, Source};
use coach_store::Area;
use coach_sync::intervals_icu::{Account, IntervalsIcu};
use coach_sync::platform::RiderSource as _;
use coach_sync::queue::SyncQueue;
use serde::{Deserialize, Serialize};

use super::{Client, NO_ACCOUNT, ask};
use crate::app::{App, Core};
use crate::error::{AppError, Result};
use crate::reply::Reply;

/// The file with the account, in the data directory.
const ACCOUNT_FILE: &str = "intervals-icu.json";

/// A text that must not be shown: a key.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Secret(String);

impl<'de> Deserialize<'de> for Secret {
    /// Says what is wrong without repeating it, as the usual message would: that
    /// message ends in logs.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given {
            Text(String),
            Other(serde::de::IgnoredAny),
        }
        match Given::deserialize(deserializer)? {
            Given::Text(text) => Ok(Self(text)),
            Given::Other(_) => Err(serde::de::Error::custom("a secret is a text")),
        }
    }
}

impl Secret {
    /// Keeps a text from being shown.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// The account as it is kept.
#[derive(Serialize, Deserialize)]
struct Kept {
    athlete_id: String,
    api_key: Secret,
    /// What the rider wants sent there. Nothing by itself, until he says so.
    #[serde(default)]
    wishes: Wishes,
}

/// What the rider wants sent to an account.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Wishes {
    /// The calendar, as it is and as it changes ([`MIRROR_CALENDAR`]). None: he has not
    /// been asked, or not answered. Then nothing goes there by itself, no ride either.
    mirrors: Option<bool>,
    /// Rides: "ask", "always" or "never" ([`UPLOAD_RIDES`]), if he has chosen.
    rides: Option<String>,
    /// The rides that wait to be sent because of "always", and not because he said so of
    /// them: they wait no longer once he thinks better of it.
    pub(super) by_rule: BTreeSet<Id<Ride>>,
}

impl Wishes {
    /// Whether the calendar goes there.
    pub(super) fn mirrors(&self) -> bool {
        self.mirrors == Some(true)
    }

    /// Whether he has yet to say if it is to.
    pub(super) fn is_mirror_open(&self) -> bool {
        self.mirrors.is_none()
    }

    /// Whether a ride goes there without his saying so of it.
    pub(super) fn sends_rides(&self) -> bool {
        match &self.rides {
            Some(rides) => rides == ALWAYS,
            None => !self.is_mirror_open(),
        }
    }

    /// Whether how a ride felt goes to one that was found there, which the app did not
    /// send: as long as he has not said that rides never go there, and not before anything
    /// of this account has been answered.
    pub(super) fn tells_of_found(&self) -> bool {
        let is_never = self.rides.as_deref() == Some(NEVER);
        !is_never && (self.sends_rides() || !self.is_mirror_open())
    }

    /// Whether he has chosen what becomes of rides.
    pub(super) fn has_rule_for_rides(&self) -> bool {
        self.rides.is_some()
    }

    /// Whether he is asked about a ride of which nothing was said yet.
    pub(super) fn asks_about_rides(&self) -> bool {
        self.rides.as_deref() != Some(NEVER)
    }
}

/// The values of [`UPLOAD_RIDES`] that something hangs on.
const ALWAYS: &str = "always";
const NEVER: &str = "never";

/// Whether a setting belongs to the account and not to the app.
pub(crate) fn is_of_account(key: &str) -> bool {
    key == MIRROR_CALENDAR.spec.key || key == UPLOAD_RIDES.spec.key
}

/// The value of such a setting, and whether the rider has chosen it. Without an account
/// it is what it will be for the next one.
pub(crate) fn wish(core: &Core, key: &str) -> Option<(SettingValue, bool)> {
    let wishes = core.sync.wishes();
    let (spec, chosen) = if key == MIRROR_CALENDAR.spec.key {
        (
            &MIRROR_CALENDAR.spec,
            wishes.mirrors.map(SettingValue::Bool),
        )
    } else if key == UPLOAD_RIDES.spec.key {
        (&UPLOAD_RIDES.spec, wishes.rides.map(SettingValue::Text))
    } else {
        return None;
    };
    let is_set = chosen.is_some();
    Some((chosen.unwrap_or_else(|| spec.default_value()), is_set))
}

/// Why such a setting has no effect yet, in words; none if it has.
pub(crate) fn wish_unavailable(core: &Core, key: &str) -> Option<&'static str> {
    let wishes = core.sync.wishes();
    if !is_of_account(key) {
        None
    } else if !core.sync.is_connected() {
        Some("It counts once an account of intervals.icu is connected.")
    } else if key == UPLOAD_RIDES.spec.key && wishes.rides.is_none() && wishes.is_mirror_open() {
        Some(
            "You are asked after each ride until you have said whether your planned sessions go \
             to this account.",
        )
    } else {
        None
    }
}

/// Gives such a setting a value, for the account that is connected; `None`: its default.
pub(crate) fn set_wish(core: &Core, key: &str, value: Option<SettingValue>) -> Result<()> {
    let client = core.sync.client().ok_or(NO_ACCOUNT)?;
    let spec = find(key).ok_or(coach_store::Error::from(SettingError::Unknown(
        key.to_owned(),
    )))?;
    if let Some(value) = &value {
        spec.check(value).map_err(coach_store::Error::from)?;
    }
    let mut wishes = core.sync.wishes();
    if key == MIRROR_CALENDAR.spec.key {
        // The default is an answer, too: he is not asked once more.
        wishes.mirrors = Some(matches!(value, Some(SettingValue::Bool(true))));
    } else {
        wishes.rides = match value {
            Some(SettingValue::Text(rides)) => Some(rides),
            _ => None,
        };
    }
    if !wishes.sends_rides() {
        // They were only sent because of it: the rider is asked about them instead.
        for ride in std::mem::take(&mut wishes.by_rule) {
            client.queue.withdraw(EntityLink::Ride(ride))?;
        }
    }
    keep_wishes(core, wishes)
}

/// Writes them down before they count.
pub(super) fn keep_wishes(core: &Core, wishes: Wishes) -> Result<()> {
    let mut kept = kept(core)?.ok_or(NO_ACCOUNT)?;
    kept.wishes = wishes.clone();
    keep(core, &kept)?;
    core.sync.use_wishes(wishes);
    core.touch(&[Area::Sync, Area::Settings]);
    Ok(())
}

fn account_path(core: &Core) -> PathBuf {
    core.store.data_dir().root().join(ACCOUNT_FILE)
}

fn failed(source: io::Error) -> AppError {
    AppError::Io {
        name: "the account of intervals.icu".to_owned(),
        source,
    }
}

/// Keeps the account where only this user can read it, from the first byte on.
fn keep(core: &Core, kept: &Kept) -> Result<()> {
    let path = account_path(core);
    let next = path.with_extension("tmp");
    let write = || -> io::Result<()> {
        // One left by a crash may have other permissions.
        match fs::remove_file(&next) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&next)?;
        file.write_all(&serde_json::to_vec(kept)?)?;
        file.sync_all()?;
        fs::rename(&next, &path)
    };
    write().map_err(failed)
}

fn kept(core: &Core) -> Result<Option<Kept>> {
    let path = account_path(core);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    let mode = fs::metadata(&path).map_err(failed)?.permissions().mode();
    if mode & 0o077 != 0 {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(failed)?;
    }
    // What is wrong with it is not repeated: it may be the key.
    let unreadable = |_| failed(io::Error::new(io::ErrorKind::InvalidData, "it is damaged"));
    serde_json::from_slice(&bytes).map(Some).map_err(unreadable)
}

fn client(core: &Core, kept: &Kept) -> Result<Client> {
    let account = Account::new(&kept.athlete_id, &kept.api_key.0)
        .map_err(|error| AppError::Account(error.to_string()))?;
    let platform = match &core.options.intervals_server {
        Some(server) => IntervalsIcu::at(server, &account),
        None => IntervalsIcu::new(&account),
    };
    Ok(Client {
        queue: SyncQueue::new(core.store.clone(), Arc::new(platform.clone()))
            .in_zone(core.now().time_zone().clone()),
        platform,
        epoch: 0,
    })
}

/// Takes the account up again.
pub(crate) fn open(core: &Core) {
    // One that was being written when the app stopped has a key in it.
    let _ = fs::remove_file(account_path(core).with_extension("tmp"));
    let taken_up = kept(core).and_then(|kept| {
        let Some(kept) = kept else { return Ok(()) };
        core.sync
            .use_client(Some(client(core, &kept)?), kept.wishes);
        Ok(())
    });
    if let Err(error) = taken_up {
        core.notice(error.to_string());
    }
}

/// Leaves the account that is connected, if one is: nothing that waits for it goes there
/// any more, and nothing it said is proposed.
fn leave(core: &Core) -> Result<()> {
    if let Some(client) = core.sync.client() {
        client.queue.take_back_all()?;
    }
    close_proposals(core)
}

/// Closes the proposals that rest on what another account says.
fn close_proposals(core: &Core) -> Result<()> {
    core.store.write(|writer| {
        for proposal in writer.proposals(ProposalStatus::Pending)? {
            if proposal.source == Source::Sync {
                writer.close_proposal(proposal.id, "its account is no longer connected")?;
            }
        }
        Ok(())
    })?;
    Ok(())
}

impl App {
    /// Connects an account: the athlete's identifier and the API key, both from the
    /// settings page of intervals.icu. They are tried first, and only kept if they
    /// are accepted. Nothing is sent there by that, whatever was wanted of another account:
    /// first he answers the [`question`](super::SyncOverview::question) whether his
    /// calendar goes to this one. From then on his rides go there by themselves, unless he
    /// has said otherwise in the settings.
    pub fn connect_intervals(&self, athlete_id: impl Into<String>, api_key: Secret) -> Reply<()> {
        let app = self.clone();
        let mut kept = Kept {
            athlete_id: athlete_id.into().trim().to_owned(),
            api_key,
            wishes: Wishes::default(),
        };
        self.spawn(async move {
            let tried = client(app.core(), &kept)?;
            let rider = ask(move || tried.platform.rider()).await?;
            // Everything is kept under the account: it has to be one name, whatever was
            // typed in.
            if let Some(id) = rider.id {
                kept.athlete_id = id;
            }
            let client = client(app.core(), &kept)?;
            app.submit(move |core| {
                if core.sync.key().as_deref() == Some(client.queue.key()) {
                    // The same account with another key: nothing else is new.
                    kept.wishes = core.sync.wishes();
                } else {
                    leave(core)?;
                }
                keep(core, &kept)?;
                core.sync.use_client(Some(client), kept.wishes);
                core.touch(&[Area::Sync, Area::Settings]);
                Ok(())
            })
            .await
        })
    }

    /// Forgets the account, its key and what was to be sent there. What was sent stays
    /// there. What waits is taken back: should the account be connected again, the rider is
    /// asked anew. That something is there stays known, under the account's name and out of
    /// sight, so that it is not sent a second time then.
    pub fn disconnect_intervals(&self) -> Reply<()> {
        self.submit(|core| {
            leave(core)?;
            match fs::remove_file(account_path(core)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(error));
                }
                _ => {}
            }
            core.sync.use_client(None, Wishes::default());
            core.touch(&[Area::Sync, Area::Settings]);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_not_repeated() -> std::result::Result<(), serde_json::Error> {
        let secret: Secret = serde_json::from_str("\"12345\"")?;
        assert_eq!(secret, Secret::new("12345"));
        assert_eq!(format!("{secret:?}"), "Secret");
        for wrong in ["12345", "[\"12345\"]", "{\"key\": \"12345\"}", "null"] {
            let error = serde_json::from_str::<Secret>(wrong).map_err(|error| error.to_string());
            assert!(
                error.is_err_and(|error| !error.contains("12345")),
                "{wrong}"
            );
        }
        Ok(())
    }
}
