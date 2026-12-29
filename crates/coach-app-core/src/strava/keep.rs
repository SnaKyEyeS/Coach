//! The link as it is kept: the two codes and the tokens, in a file of its own that only
//! this user can read, as intervals.icu's key is.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use coach_core::model::{Id, Ride};
use coach_sync::secret::Secret;
use coach_sync::strava::{TokenKeeper, Tokens};
use serde::{Deserialize, Serialize};

use crate::app::lock;
use crate::private_file;

/// The file, in the data directory.
const FILE: &str = "strava.json";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Kept {
    pub(super) client_id: String,
    pub(super) client_secret: Secret,
    pub(super) access_token: Secret,
    pub(super) expires_at: i64,
    pub(super) refresh_token: Secret,
    /// Whose account it is, if Strava said.
    pub(super) athlete_id: Option<String>,
    /// Strava no longer accepts it.
    #[serde(default)]
    pub(super) is_refused: bool,
    /// The rides that wait to be sent because of "always", and not because the rider
    /// pressed "Send": they wait no longer once he thinks better of it.
    #[serde(default)]
    pub(super) by_rule: BTreeSet<Id<Ride>>,
}

impl Kept {
    pub(super) fn tokens(&self) -> Tokens {
        Tokens {
            access: self.access_token.clone(),
            expires_at: self.expires_at,
            refresh: self.refresh_token.clone(),
        }
    }
}

#[derive(Default)]
struct Inner {
    /// Counts the links there have been: what an earlier one still writes is nobody's.
    generation: u64,
    kept: Option<Kept>,
}

/// The one writer of the file.
pub(super) struct Keeper {
    path: PathBuf,
    inner: Mutex<Inner>,
}

impl Keeper {
    pub(super) fn new(data: &std::path::Path) -> Self {
        Self {
            path: data.join(FILE),
            inner: Mutex::default(),
        }
    }

    /// Reads what a run before has left.
    ///
    /// A next content that is whole was written just before the program stopped, and may
    /// hold the only refresh token that Strava still takes: it takes its place.
    pub(super) fn load(&self) -> io::Result<Option<(u64, Kept)>> {
        let next = private_file::next_path(&self.path);
        if let Ok(Some(_)) = private_file::read::<Kept>(&next) {
            // Moved, never written anew: at no moment is it the only copy and gone.
            private_file::promote(&self.path)?;
        }
        private_file::remove(&next)?;
        let mut inner = lock(&self.inner);
        inner.kept = private_file::read(&self.path)?;
        Ok(inner.kept.clone().map(|kept| (inner.generation, kept)))
    }

    /// The link as it is now, with its number.
    pub(super) fn latest(&self) -> Option<(u64, Kept)> {
        let inner = lock(&self.inner);
        inner.kept.clone().map(|kept| (inner.generation, kept))
    }

    /// Keeps a new link in place of any there was.
    pub(super) fn put(&self, kept: Kept) -> io::Result<u64> {
        let mut inner = lock(&self.inner);
        private_file::write(&self.path, &kept)?;
        inner.kept = Some(kept);
        inner.generation += 1;
        Ok(inner.generation)
    }

    /// Changes the link with this number; nothing if it is another by now.
    pub(super) fn change(&self, generation: u64, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        let mut inner = lock(&self.inner);
        if inner.generation != generation {
            return Ok(());
        }
        let Some(mut kept) = inner.kept.clone() else {
            return Ok(());
        };
        change(&mut kept);
        private_file::write(&self.path, &kept)?;
        inner.kept = Some(kept);
        Ok(())
    }

    /// Forgets the link, its codes and its tokens.
    pub(super) fn forget(&self) -> io::Result<()> {
        let mut inner = lock(&self.inner);
        inner.kept = None;
        inner.generation += 1;
        // The next content first: left alone, it would come back.
        let next = private_file::remove(&private_file::next_path(&self.path));
        private_file::remove(&self.path).and(next)
    }
}

/// The keeper of one link, as its client has it.
pub(super) struct KeeperOf {
    pub(super) keeper: Arc<Keeper>,
    pub(super) generation: u64,
}

impl TokenKeeper for KeeperOf {
    fn keep(&self, tokens: &Tokens) -> io::Result<()> {
        self.keeper.change(self.generation, |kept| {
            kept.access_token = tokens.access.clone();
            kept.expires_at = tokens.expires_at;
            kept.refresh_token = tokens.refresh.clone();
        })
    }

    fn refused(&self) {
        // If it cannot be written, it is found again by the next start.
        let _ = self
            .keeper
            .change(self.generation, |kept| kept.is_refused = true);
    }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a test")]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn kept(refresh: &str) -> Kept {
        Kept {
            client_id: "1".to_owned(),
            client_secret: Secret::new("s"),
            access_token: Secret::new("a"),
            expires_at: 0,
            refresh_token: Secret::new(refresh),
            athlete_id: None,
            is_refused: false,
            by_rule: BTreeSet::new(),
        }
    }

    fn tokens(refresh: &str) -> Tokens {
        Tokens {
            refresh: Secret::new(refresh),
            ..kept("").tokens()
        }
    }

    fn refresh_of(folder: &std::path::Path) -> Option<String> {
        let loaded = Keeper::new(folder).load().unwrap();
        loaded.map(|(_, kept)| kept.refresh_token.reveal().to_owned())
    }

    /// Every state that a stop can leave the files in.
    #[test]
    fn a_stop_between_any_two_steps_leaves_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let keeper = Keeper::new(folder.path());
        keeper.put(kept("old")).unwrap();
        let file = folder.path().join(FILE);
        let next = folder.path().join("strava.tmp");
        let old = fs::read(&file).unwrap();
        keeper.put(kept("new")).unwrap();
        let new = fs::read(&file).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // Nothing of the next content yet, a part of it, all of it, and in place.
        for (first, second, expected) in [
            (&old, None, "old"),
            (&old, Some(&new[..0]), "old"),
            (&old, Some(&new[..new.len() / 2]), "old"),
            (&old, Some(&new[..]), "new"),
            (&new, None, "new"),
        ] {
            fs::write(&file, first).unwrap();
            match second {
                Some(part) => fs::write(&next, part).unwrap(),
                None => {
                    let _ = fs::remove_file(&next);
                }
            }
            assert_eq!(refresh_of(folder.path()).as_deref(), Some(expected));
            assert!(!next.exists());
        }
    }

    #[test]
    fn what_an_earlier_link_writes_is_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let keeper = Arc::new(Keeper::new(folder.path()));
        let generation = keeper.put(kept("first")).unwrap();
        let of = KeeperOf {
            keeper: Arc::clone(&keeper),
            generation,
        };
        of.keep(&tokens("renewed")).unwrap();
        assert_eq!(refresh_of(folder.path()).as_deref(), Some("renewed"));
        // Unlinked: a refresh that was under way brings nothing back.
        keeper.put(kept("first")).unwrap();
        keeper.forget().unwrap();
        of.keep(&tokens("late")).unwrap();
        of.refused();
        assert_eq!(refresh_of(folder.path()), None);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
