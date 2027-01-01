//! A death at any moment of the writing leaves the next start the old list or the new one.
//! A writer that is stopped between two things that it does leaves the disk as a death there
//! would: nothing is tidied on the way out.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::time::{Duration, Instant};

use coach_core::sample::SourceId;
use tempfile::TempDir;

use super::*;
use crate::hub::{ControlLease, DeviceHub, HubOptions, found};
use crate::transport::sim::{SimTransport, TRAINER, TRAINER_ADDRESS};

/// The disk as the tests have it: how long a sync takes on it, and what was done to it.
#[derive(Debug, Default)]
pub(super) struct Disk {
    takes: Mutex<Duration>,
    done: Mutex<Vec<&'static str>>,
}

impl Disk {
    pub(super) fn is_slow(&self) {
        let takes = *lock(&self.takes);
        std::thread::sleep(takes);
    }

    pub(super) fn note(&self, what: &'static str) {
        lock(&self.done).push(what);
    }
}

const OLD: &str = "AA";
const NEW: &str = "BB";

fn addresses(debts: &Debts) -> Vec<String> {
    debts.all().into_iter().map(|debt| debt.address).collect()
}

/// A folder with this list in it, written by an earlier run.
fn folder_with(owed: &[&str]) -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("debts.json");
    if !owed.is_empty() {
        let earlier = Debts::kept_in(&file);
        for address in owed {
            earlier.owe(address, "Trainer");
        }
        earlier.write().unwrap();
    }
    (root, file)
}

/// One of the two writes, in steps.
type Writer = fn(&Debts, &mut Step<'_>) -> io::Result<()>;

const ADDING: Writer = Debts::write_in_steps;
const STRIKING: Writer = Debts::strike_in_steps;

/// Writes, and dies at the step of this number. Whether the writer got to its end first.
fn write_until(debts: &Debts, death: usize) -> bool {
    until(ADDING, debts, death)
}

fn until(writer: Writer, debts: &Debts, death: usize) -> bool {
    let mut step = 0;
    let written = writer(debts, &mut || {
        let now = step;
        step += 1;
        if now == death {
            Err(io::Error::other("died"))
        } else {
            Ok(())
        }
    });
    written.is_ok()
}

/// What the next start of the app reads, once a hub is made with it.
async fn next_start(file: &Path) -> Vec<String> {
    let debts = Arc::new(Debts::kept_in(file));
    let options = HubOptions {
        debts: Arc::clone(&debts),
        ..HubOptions::default()
    };
    drop(DeviceHub::new(Arc::new(SimTransport::new(1)), options));
    assert!(!temporary_for(file).exists(), "a leftover stays");
    addresses(&debts)
}

/// Dies at every step in turn of one write. `old` is what the disk holds before it, and
/// `change` makes of it what is to be written. How many places there were to die at.
async fn dies_anywhere(writer: Writer, old: &[&str], change: impl Fn(&Debts)) -> usize {
    // Half a temporary file too, as a death within the writing of it leaves.
    for is_cut in [false, true] {
        for death in 0.. {
            let (_root, file) = folder_with(old);
            let debts = Debts::kept_in(&file);
            change(&debts);
            let new = addresses(&debts);
            let is_done = until(writer, &debts, death);
            if is_cut && let Ok(bytes) = fs::read(temporary_for(&file)) {
                fs::write(temporary_for(&file), &bytes[..bytes.len() / 2]).unwrap();
            }
            let found = next_start(&file).await;
            if is_done {
                assert_eq!(found, new);
                if is_cut {
                    return death;
                }
                break;
            }
            assert!(
                found == old || found == new,
                "death at {death}: {found:?} is neither {old:?} nor {new:?}"
            );
        }
    }
    unreachable!()
}

#[tokio::test]
async fn a_death_within_the_first_write() {
    let places = dies_anywhere(ADDING, &[], |debts| debts.owe(NEW, "Trainer")).await;
    // Before anything; created, written, synced; renamed; the folder synced.
    assert_eq!(places, 6);
}

#[tokio::test]
async fn a_death_within_a_replacement() {
    let places = dies_anywhere(ADDING, &[OLD], |debts| debts.owe(NEW, "Trainer")).await;
    assert_eq!(places, 6);
}

#[tokio::test]
async fn a_death_while_the_list_is_emptied() {
    let places = dies_anywhere(STRIKING, &[OLD], |debts| {
        lock(&debts.owed).clear();
    })
    .await;
    // Before anything; removed.
    assert_eq!(places, 2);
}

#[tokio::test]
async fn a_death_while_one_of_two_is_struck_out() {
    let places = dies_anywhere(STRIKING, &[OLD, NEW], |debts| {
        lock(&debts.owed).retain(|debt| debt.address == NEW);
    })
    .await;
    // Before anything; created, written, synced; renamed.
    assert_eq!(places, 5);
}

/// What is synced, and when: a loss of power is not tried, so the order is held to.
#[test]
fn an_added_debt_is_synced_before_and_after_its_rename_and_a_struck_one_only_before() {
    let done = |debts: &Debts| std::mem::take(&mut *lock(&debts.disk.done));
    let (_root, file) = folder_with(&[OLD]);
    let debts = Debts::kept_in(&file);
    debts.owe(NEW, "Trainer");
    debts.write().unwrap();
    assert_eq!(done(&debts), ["file synced", "renamed", "folder synced"]);

    debts.is_unread.store(true, Ordering::Relaxed);
    debts.write().unwrap();
    assert_eq!(
        done(&debts),
        ["file synced", "kept", "renamed", "folder synced"]
    );

    lock(&debts.owed).retain(|debt| debt.address == NEW);
    debts.strike().unwrap();
    assert_eq!(done(&debts), ["file synced", "renamed"]);
    lock(&debts.owed).clear();
    debts.strike().unwrap();
    assert_eq!(done(&debts), ["removed"]);
}

/// A trainer is taken while a release is being written, before its list is made or while it
/// is synced: the release's list never takes the place of the taking's.
#[test]
fn a_release_does_not_write_over_a_taking_that_came_after_it() {
    // Before anything; and created, written and synced.
    for at in [1, 4] {
        let (_root, file) = folder_with(&[OLD, "CC"]);
        let debts = Debts::kept_in(&file);
        lock(&debts.owed).retain(|debt| debt.address == "CC");
        let mut step = 0;
        debts
            .strike_in_steps(&mut || {
                step += 1;
                if step == at {
                    debts.owe(NEW, "Trainer");
                    debts.write().unwrap();
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(addresses(&Debts::kept_in(&file)), ["CC", NEW], "at {at}");
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_synced_is_told_once() {
    use std::os::unix::fs::PermissionsExt as _;
    let (root, file) = folder_with(&[]);
    let said = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&said);
    let debts = Debts::told_in(&file, move |line| lock(&lines).push(line.to_owned()));
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o300)).unwrap();
    let is_openable = File::open(root.path()).is_ok();
    debts.owe(OLD, "Trainer");
    debts.write().unwrap();
    debts.owe(NEW, "Trainer");
    debts.write().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(addresses(&Debts::kept_in(&file)), [OLD, NEW]);
    // Whoever may open everything sees no fault.
    assert_eq!(lock(&said).len(), usize::from(!is_openable));
}

/// A list that could not be read at the start holds what memory does not: it stays in its
/// place until the new one takes it, and is kept beside.
#[tokio::test]
async fn a_death_while_a_list_that_was_not_read_gives_way() {
    for (new, places) in [(&[NEW][..], 7), (&[], 4)] {
        let change = |debts: &Debts| {
            // As after a start at which the disk did not give it.
            debts.is_unread.store(true, Ordering::Relaxed);
            lock(&debts.owed).clear();
            for address in new {
                debts.owe(address, "Trainer");
            }
        };
        assert_eq!(dies_anywhere(ADDING, &[OLD], change).await, places);

        for death in 0..=places {
            let (_root, file) = folder_with(&[OLD]);
            let list = fs::read(&file).unwrap();
            let debts = Debts::kept_in(&file);
            change(&debts);
            write_until(&debts, death);
            // Whatever has taken its place, the one that was not read is still somewhere.
            let aside = file.with_extension("unreadable");
            assert!(
                fs::read(&file).is_ok_and(|found| found == list)
                    || fs::read(aside).is_ok_and(|found| found == list),
                "death at {death}"
            );
        }
    }
}

/// A list that makes no sense is put aside by one rename: a death finds it in its place, to
/// be put aside at the next start, or aside and no list.
#[tokio::test]
async fn a_death_around_putting_aside_a_list_that_makes_no_sense() {
    let (_root, file) = folder_with(&[]);
    let aside = file.with_extension("unreadable");
    // Before the rename.
    fs::write(&file, "[{").unwrap();
    assert!(next_start(&file).await.is_empty());
    assert!(!file.exists());
    assert_eq!(fs::read(&aside).unwrap(), b"[{");
    // After it.
    assert!(next_start(&file).await.is_empty());
    assert_eq!(fs::read(&aside).unwrap(), b"[{");
    // And a death within the write that follows.
    let places = dies_anywhere(ADDING, &[], |debts| debts.owe(NEW, "Trainer")).await;
    for death in 0..places {
        let debts = Debts::kept_in(&file);
        debts.owe(NEW, "Trainer");
        write_until(&debts, death);
        let found = next_start(&file).await;
        assert!(found.is_empty() || found == [NEW], "{found:?}");
        assert_eq!(fs::read(&aside).unwrap(), b"[{");
        drop(fs::remove_file(&file));
    }
}

/// It holds no list, and could not be given a second name: it is moved away.
#[tokio::test]
async fn a_folder_in_the_place_of_the_list_makes_way() {
    let (_root, file) = folder_with(&[]);
    fs::create_dir(&file).unwrap();
    let debts = Debts::kept_in(&file);
    debts.owe(NEW, "Trainer");
    debts.write().unwrap();
    assert_eq!(next_start(&file).await, [NEW]);
    assert!(file.with_extension("unreadable").is_dir());
}

mod read;
mod slow;
