//! An independent reading of how the list of owed releases is written (issue 190): what waits
//! for a slow disk, and what becomes of a list that cannot be kept or a folder that cannot be
//! synced. What is ignored shows a fault, or only measures.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use coach_core::sample::SourceId;
use coach_core::units::Watts;
use coach_devices::control::Load;
use coach_devices::hub::{ControlLease, Debts, DeviceHub, HubOptions, found};
use coach_devices::transport::sim::{SimTransport, TRAINER, TRAINER_ADDRESS};
use tokio::time::sleep;

/// Somebody else's trainer, which is not there.
const OTHER: &str = "11:22:33:44:55:66";

fn owing(path: &Path, address: &str) {
    let list = format!(r#"[{{"address":"{address}","name":"T","since":"2026-12-30T10:00:00Z"}}]"#);
    fs::write(path, list).unwrap();
}

fn rights(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// A list that is there and cannot be read. False if whoever runs this may read everything.
fn unreadable(path: &Path) -> bool {
    owing(path, OTHER);
    rights(path, 0o000);
    fs::read(path).is_err()
}

async fn hub_at(path: &Path) -> (SimTransport, DeviceHub, SourceId) {
    let sim = SimTransport::new(1);
    let options = HubOptions {
        debts: Arc::new(Debts::kept_in(path)),
        ..HubOptions::default()
    };
    let hub = DeviceHub::new(Arc::new(sim.clone()), options);
    let mut scan = hub.scan().await.unwrap();
    let discovery = loop {
        let discovery = scan.recv().await.unwrap();
        if discovery.name.as_deref() == Some(TRAINER) {
            break discovery;
        }
    };
    drop(scan);
    hub.remember(found(&discovery));
    sleep(Duration::from_millis(200)).await;
    let source = hub.states().borrow()[0].source;
    (sim, hub, source)
}

async fn taken(hub: &DeviceHub, source: SourceId) -> (ControlLease, Duration) {
    let start = Instant::now();
    let lease = hub.lease(source).await.unwrap();
    (lease, start.elapsed())
}

/// Orders for a while, as a ride gives them: the longest that one took to be confirmed.
async fn orders(lease: &ControlLease, count: u16) -> Duration {
    let mut latest = Duration::ZERO;
    for number in 0..count {
        let start = Instant::now();
        let load = Load::Power(Watts(150 + number.cast_signed()));
        lease.control().hold(load).await.unwrap();
        latest = latest.max(start.elapsed());
        sleep(Duration::from_millis(50)).await;
    }
    latest
}

/// A disk that hangs for the whole of a ride: a write opens this and waits until somebody reads.
struct HungDisk(PathBuf);

impl HungDisk {
    fn beside(list: &Path) -> Self {
        let pipe = list.with_extension("tmp");
        assert!(
            Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );
        Self(pipe)
    }
}

impl Drop for HungDisk {
    fn drop(&mut self) {
        // Those that wait go on, and none comes to wait after them.
        let both = fs::OpenOptions::new().read(true).write(true).open(&self.0);
        let _ = fs::remove_file(&self.0);
        std::thread::sleep(Duration::from_millis(200));
        drop(both);
    }
}

/// On the one thread that a ride and its devices have, in real time, with a writer that never
/// comes back: taking the trainer waits for its two seconds, and nothing after it waits at all.
#[tokio::test]
async fn a_disk_that_hangs_holds_up_no_order_no_pause_and_no_release() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("debts.json");
    owing(&path, OTHER);
    let (sim, hub, source) = hub_at(&path).await;
    let (lease, _) = taken(&hub, source).await;
    lease.control().hold(Load::Power(Watts(150))).await.unwrap();
    let hung = HungDisk::beside(&path);

    // The write that follows a release hangs, and has the lock of all writes.
    let start = Instant::now();
    lease.release().await.unwrap();
    let released = start.elapsed();
    assert_eq!(sim.load(), None);

    let (lease, wait) = taken(&hub, source).await;
    let latest = orders(&lease, 20).await;
    let start = Instant::now();
    lease.control().release().await.unwrap();
    let paused = start.elapsed();
    assert_eq!(sim.load(), None);
    let again = orders(&lease, 5).await;
    let start = Instant::now();
    lease.release().await.unwrap();
    let ended = start.elapsed();
    assert_eq!(sim.load(), None);
    drop(hung);

    println!(
        "taken after {wait:?}; latest order {latest:?}, {again:?} after the pause; released in \
         {released:?}, paused in {paused:?}, ended in {ended:?}"
    );
    assert!(wait >= Duration::from_millis(1900) && wait < Duration::from_secs(3));
    for heard in [released, latest, paused, again, ended] {
        assert!(heard < Duration::from_secs(1), "{heard:?}");
    }
}

/// The second name of a list that was not read keeps the old list when the new one has taken
/// its place, and every start at which a list is not read leaves one more, never two.
#[tokio::test(start_paused = true)]
async fn one_more_list_is_kept_for_each_start_at_which_it_was_not_read() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("debts.json");
    for starts in 1..=3 {
        if !unreadable(&path) {
            return;
        }
        let old = fs::metadata(&path).unwrap().ino();
        let (_sim, hub, source) = hub_at(&path).await;
        let lease = hub.lease(source).await.unwrap();
        assert!(Debts::kept_in(&path).has(TRAINER_ADDRESS));
        assert_ne!(fs::metadata(&path).unwrap().ino(), old);
        lease.release().await.unwrap();
        // What follows a release is written on another thread.
        for _ in 0..500 {
            if !path.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let kept: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("unreadable"))
            .collect();
        assert_eq!(kept.len(), starts);
        let inodes = kept.iter().map(|path| fs::metadata(path).unwrap().ino());
        assert!(inodes.into_iter().any(|inode| inode == old));
        for path in kept {
            rights(&path, 0o600);
            assert!(Debts::kept_in(&path).has(OTHER));
        }
    }
}

/// Lent, told a load, and the app dies: does the next start know of it? After two such runs.
async fn is_known_after_two_runs(path: &Path) -> [bool; 2] {
    let mut known = [false; 2];
    for known in &mut known {
        let (_sim, hub, source) = hub_at(path).await;
        let lease = hub.lease(source).await.unwrap();
        lease.control().hold(Load::Power(Watts(200))).await.unwrap();
        *known = Debts::kept_in(path).has(TRAINER_ADDRESS);
    }
    known
}

/// A list that can neither be read nor be given a second name (here its name would be too long;
/// on a disk, one that belongs to another user, or a file system without second names).
#[tokio::test(start_paused = true)]
#[ignore = "a fault of this change: develop writes the new list, this never does"]
async fn a_list_that_cannot_be_kept_does_not_keep_a_new_debt_from_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(format!("{}.json", "d".repeat(245)));
    if !unreadable(&path) {
        return;
    }
    assert_eq!(is_known_after_two_runs(&path).await, [true, true]);
}

/// The folder can be written to and not be opened, so it cannot be synced.
#[tokio::test(start_paused = true)]
#[ignore = "a fault of this change: develop writes the new list, this never does"]
async fn a_folder_that_cannot_be_synced_does_not_keep_a_new_debt_from_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("debts.json");
    if !unreadable(&path) {
        return;
    }
    rights(root.path(), 0o300);
    let known = is_known_after_two_runs(&path).await;
    rights(root.path(), 0o700);
    let names: Vec<_> = fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(known, [true, true], "{names:?}");
}

/// With a list that is read and a folder that cannot be synced, the new list is there all the
/// same.
#[tokio::test(start_paused = true)]
async fn a_folder_that_cannot_be_synced_holds_the_new_list_if_the_old_one_was_read() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("debts.json");
    owing(&path, OTHER);
    rights(root.path(), 0o300);
    let known = is_known_after_two_runs(&path).await;
    rights(root.path(), 0o700);
    assert_eq!(known, [true, true]);
    assert!(Debts::kept_in(&path).has(OTHER));
}

/// How long taking the trainer waits, and whether it is in the list by then. For a disk made
/// slow from outside.
#[tokio::test]
#[ignore = "a measurement"]
async fn how_long_taking_the_trainer_waits() {
    for case in ["no list", "a list", "a list not read"] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("debts.json");
        match case {
            "a list" => owing(&path, OTHER),
            "a list not read" => assert!(unreadable(&path)),
            _ => {}
        }
        let (_sim, hub, source) = hub_at(&path).await;
        let (lease, first) = taken(&hub, source).await;
        let is_listed = Debts::kept_in(&path).has(TRAINER_ADDRESS);
        let latest = orders(&lease, 20).await;
        // All that was under way is written.
        sleep(Duration::from_secs(4)).await;
        let start = Instant::now();
        lease.release().await.unwrap();
        let released = start.elapsed();
        let (lease, second) = taken(&hub, source).await;
        let is_listed_again = Debts::kept_in(&path).has(TRAINER_ADDRESS);
        println!(
            "{case:16} taken {first:>7.1?} listed {is_listed:5} | latest order {latest:.1?} | \
             released {released:.1?} | at once again {second:>7.1?} listed {is_listed_again}"
        );
        drop(lease);
        sleep(Duration::from_secs(5)).await;
    }
}
