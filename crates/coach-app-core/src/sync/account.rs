//! The account of intervals.icu: tried, kept in a file of its own, and forgotten.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::Arc;

use coach_core::model::{ProposalStatus, Source};
use coach_store::Area;
use coach_sync::intervals_icu::{Account, IntervalsIcu};
use coach_sync::platform::RiderSource as _;
use coach_sync::queue::SyncQueue;
use serde::{Deserialize, Serialize};

use super::{Client, ask};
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
        queue: SyncQueue::new(core.store.clone(), Arc::new(platform.clone())),
        platform,
        epoch: 0,
    })
}

/// Takes the account up again.
pub(crate) fn open(core: &Core) {
    match kept(core).and_then(|kept| kept.map(|kept| client(core, &kept)).transpose()) {
        Ok(client) => core.sync.use_client(client),
        Err(error) => core.notice(error.to_string()),
    }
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
    /// are accepted. Nothing is sent there by that: rides go when the rider says so, the
    /// calendar once he has turned that on.
    pub fn connect_intervals(&self, athlete_id: impl Into<String>, api_key: Secret) -> Reply<()> {
        let app = self.clone();
        let mut kept = Kept {
            athlete_id: athlete_id.into().trim().to_owned(),
            api_key,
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
                keep(core, &kept)?;
                if core.sync.key().as_deref() != Some(client.queue.key()) {
                    close_proposals(core)?;
                }
                core.sync.use_client(Some(client));
                core.touch(&[Area::Sync]);
                Ok(())
            })
            .await
        })
    }

    /// Forgets the account and its key. What was sent stays there. What waits for this
    /// account, and what is known of it, is put by: nothing of it shows or goes anywhere
    /// until the same account is connected again. If it were deleted, everything would
    /// be sent there a second time then.
    pub fn disconnect_intervals(&self) -> Reply<()> {
        self.submit(|core| {
            match fs::remove_file(account_path(core)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(error));
                }
                _ => {}
            }
            close_proposals(core)?;
            core.sync.use_client(None);
            core.touch(&[Area::Sync]);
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
