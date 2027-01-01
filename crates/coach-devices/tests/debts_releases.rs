//! What is done towards a trainer does not depend on how the list of what is owed to it
//! is kept: the same commands, in the same order, at the same moments, whether the file of
//! an earlier run is good, damaged, unreadable, or cannot be written.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::sample::SourceId;
use coach_core::units::Watts;
use coach_devices::control::Load;
use coach_devices::hub::{Debts, DeviceHub, HubOptions, found};
use coach_devices::transport::sim::{SimTransport, TRAINER, TRAINER_ADDRESS};
use tokio::time::{Instant, sleep};

/// What the trainer was written, each with the milliseconds since the start, up to the next
/// ten.
type Written = Vec<(u128, Vec<u8>)>;

/// The file as an earlier run left it.
#[derive(Clone, Copy)]
enum File {
    Absent,
    Owing,
    Damaged,
    /// Something that cannot be read stands in its place.
    Unreadable,
    /// Its place cannot be written to.
    Unwritable,
}

fn prepare(root: &Path, file: File) -> std::path::PathBuf {
    let path = root.join("debts.json");
    match file {
        File::Absent => {}
        File::Owing => fs::write(
            &path,
            format!(
                r#"[{{"address":"{TRAINER_ADDRESS}","name":"{TRAINER}","since":"2026-12-30T10:00:00Z"}}]"#
            ),
        )
        .unwrap(),
        File::Damaged => fs::write(&path, b"[{\"address\":").unwrap(),
        File::Unreadable => fs::create_dir(&path).unwrap(),
        // Where it is written first, before it takes the file's place.
        File::Unwritable => fs::create_dir(path.with_extension("tmp")).unwrap(),
    }
    path
}

/// One run of the app against a trainer: a lease that commands nothing, then one that
/// holds a load and loses the link, then the release made up for when it is back.
async fn run(file: File) -> (Vec<String>, Written) {
    let root = tempfile::tempdir().unwrap();
    run_at(&prepare(root.path(), file)).await
}

/// The app's devices with the list in this file, and the trainer once it is connected.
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
    sleep(Duration::from_millis(100)).await;
    let source = hub.states().borrow()[0].source;
    (sim, hub, source)
}

async fn run_at(path: &Path) -> (Vec<String>, Written) {
    let (sim, hub, source) = hub_at(path).await;
    let owed_at_start: Vec<String> = hub.debts().all().into_iter().map(|d| d.address).collect();

    let written = Arc::new(Mutex::new(Written::new()));
    let start = Instant::now();
    let watching = tokio::spawn({
        let (sim, written) = (sim.clone(), Arc::clone(&written));
        async move {
            // Everything happens at a whole ten milliseconds. Looked at between two of them,
            // what is seen does not depend on who of several is first at one moment.
            sleep(Duration::from_millis(5)).await;
            loop {
                {
                    let mut written = written.lock().unwrap();
                    let writes = sim.control_writes(TRAINER);
                    let at = start.elapsed().as_millis() + 5;
                    let new = writes.iter().skip(written.len()).cloned();
                    let new: Vec<_> = new.map(|bytes| (at, bytes)).collect();
                    written.extend(new);
                }
                sleep(Duration::from_millis(10)).await;
            }
        }
    });

    let lease = hub.lease(source).await.unwrap();
    lease.release().await.unwrap();
    sleep(Duration::from_secs(5)).await;
    let lease = hub.lease(source).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    sim.fail_connects(TRAINER, 1000);
    sim.drop_link(TRAINER);
    assert!(lease.release().await.is_err());
    assert!(hub.debts().has(TRAINER_ADDRESS));
    sim.fail_connects(TRAINER, 0);
    sleep(Duration::from_secs(40)).await;
    assert_eq!(sim.load(), None);
    assert!(!hub.debts().has(TRAINER_ADDRESS));
    watching.abort();
    let written = written.lock().unwrap().clone();
    (owed_at_start, written)
}

#[tokio::test(start_paused = true)]
async fn nothing_owed() {
    for file in [
        File::Absent,
        File::Damaged,
        File::Unreadable,
        File::Unwritable,
    ] {
        let (owed, written) = run(file).await;
        assert_eq!(owed, Vec::<String>::new());
        assert_eq!(written, unowed(), "{written:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn owed_from_an_earlier_run() {
    let (owed, written) = run(File::Owing).await;
    assert_eq!(owed, [TRAINER_ADDRESS]);
    assert_eq!(written, owing(), "{written:?}");
}

/// The app was started once before and nobody rode: what the next run does is the same, and
/// afterwards nothing is owed.
#[tokio::test(start_paused = true)]
async fn a_start_without_a_ride_changes_nothing_for_the_next() {
    for (file, is_owed) in [
        (File::Absent, false),
        (File::Damaged, false),
        (File::Unreadable, false),
        (File::Unwritable, false),
        (File::Owing, true),
    ] {
        let root = tempfile::tempdir().unwrap();
        let path = prepare(root.path(), file);
        drop(Debts::kept_in(&path));
        let (owed, written) = run_at(&path).await;
        assert_eq!(owed.len(), usize::from(is_owed));
        let expected = if is_owed { owing() } else { unowed() };
        assert_eq!(written, expected, "{written:?}");
        until_settled(&path);
    }
}

/// What is written is written on another thread, which nobody waits for.
fn until_settled(path: &Path) {
    for _ in 0..500 {
        if !path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(Debts::kept_in(path).all(), []);
}

/// The first lease commands nothing and so releases nothing. Then: control asked for, the
/// load, and after the lost link control asked for again and the level road.
fn unowed() -> Written {
    vec![
        (5010, vec![0]),
        (5030, vec![5, 200, 0]),
        (36050, vec![0]),
        (36070, vec![17, 0, 0, 0, 0, 0, 0]),
    ]
}

/// The same, after the first lease has made up for what was owed.
fn owing() -> Written {
    vec![
        (10, vec![0]),
        (30, vec![17, 0, 0, 0, 0, 0, 0]),
        (5050, vec![0]),
        (5070, vec![5, 200, 0]),
        (36090, vec![0]),
        (36110, vec![17, 0, 0, 0, 0, 0, 0]),
    ]
}

/// The list is whole and cannot be read at one start of the app, as when the disk answers
/// with an error, or its rights are wrong; nobody rides. At the next start it can be read:
/// the trainer is still owed its release, and gets it.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn what_is_owed_outlives_a_start_at_which_the_list_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let path = prepare(root.path(), File::Owing);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // Whoever runs this may read everything.
        return;
    }
    drop(Debts::kept_in(&path));
    // The fault is over, wherever the file is by now.
    for entry in fs::read_dir(root.path()).unwrap() {
        let rights = fs::Permissions::from_mode(0o600);
        fs::set_permissions(entry.unwrap().path(), rights).unwrap();
    }
    assert!(Debts::kept_in(&path).has(TRAINER_ADDRESS));
}

/// The same, and somebody rides in that run: the list is written, and the one that could not
/// be read is kept aside.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_list_that_could_not_be_read_is_kept_aside_for_a_new_one() {
    let root = tempfile::tempdir().unwrap();
    let path = prepare(root.path(), File::Owing);
    let list = fs::read(&path).unwrap();
    set_rights(&path, 0o000);
    if fs::read(&path).is_ok() {
        // Whoever runs this may read everything.
        return;
    }
    let (owed, written) = run_at(&path).await;
    assert_eq!(owed, Vec::<String>::new());
    assert_eq!(written, unowed(), "{written:?}");
    until_settled(&path);
    let aside = path.with_extension("unreadable");
    set_rights(&aside, 0o600);
    assert_eq!(fs::read(aside).unwrap(), list);
}

/// Only once there is a new one: if the disk is so full that it cannot be written, the old
/// one is still there for the next start.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_list_that_could_not_be_read_stays_while_no_new_one_can_be_written() {
    let root = tempfile::tempdir().unwrap();
    let path = prepare(root.path(), File::Owing);
    prepare(root.path(), File::Unwritable);
    set_rights(&path, 0o000);
    if fs::read(&path).is_ok() {
        // Whoever runs this may read everything.
        return;
    }
    let (_sim, hub, source) = hub_at(&path).await;
    let lease = hub.lease(source).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    // The app dies here, and the fault is over.
    set_rights(&path, 0o600);
    assert!(Debts::kept_in(&path).has(TRAINER_ADDRESS));
}

#[cfg(unix)]
fn set_rights(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// The list cannot be read and somebody rides: what is owed from then on is written, found
/// by the next start and struck out by the release, as with no list at all.
#[tokio::test(start_paused = true)]
async fn a_damaged_list_does_not_keep_a_new_debt_from_the_next_start() {
    for file in [File::Damaged, File::Unreadable, File::Absent] {
        let root = tempfile::tempdir().unwrap();
        let path = prepare(root.path(), file);
        let sim = SimTransport::new(1);
        let options = HubOptions {
            debts: Arc::new(Debts::kept_in(&path)),
            ..HubOptions::default()
        };
        let hub = DeviceHub::new(Arc::new(sim.clone()), options);
        let mut scan = hub.scan().await.unwrap();
        while hub.states().borrow().is_empty() {
            let discovery = scan.recv().await.unwrap();
            if discovery.name.as_deref() == Some(TRAINER) {
                hub.remember(found(&discovery));
                sleep(Duration::from_millis(100)).await;
            }
        }
        let source = hub.states().borrow()[0].source;
        let lease = hub.lease(source).await.unwrap();
        lease.control().hold(Load::Power(Watts(200))).await.unwrap();
        // The app dies here: another run reads what this one has written.
        assert!(Debts::kept_in(&path).has(TRAINER_ADDRESS));
        lease.release().await.unwrap();
        until_settled(&path);
        assert_eq!(sim.load(), None);
    }
}

/// Somebody else's trainer, which is not there.
const OTHER: &str = "11:22:33:44:55:66";

/// What is in the list's place at a start of the app.
#[derive(Debug, Clone, PartialEq)]
enum List {
    None,
    /// It owes these.
    Owes(Vec<String>),
    /// It is read and makes no sense.
    Senseless(&'static str),
}

/// What happens in one run of the app.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Run {
    NobodyRides,
    /// Control of the trainer is taken and given back, and nothing is commanded.
    Lent,
    /// The app dies while the trainer holds a load.
    Dies,
}

/// One start: whether the list can be read at it, whether a new one can be written, and what
/// happens.
type Start = (bool, bool, Run);

/// What such a run knows as owed, and the list it leaves: the rule there was before anything
/// was put aside. What cannot be read or makes no sense counts as nothing, and is lost once
/// a list is written.
fn rule(list: &List, (can_read, can_write, run): Start) -> (Vec<String>, List) {
    let owed = match list {
        List::Owes(owed) if can_read => owed.clone(),
        _ => Vec::new(),
    };
    let mut left = owed.clone();
    match run {
        Run::NobodyRides => return (owed, list.clone()),
        Run::Lent => left.retain(|address| address != TRAINER_ADDRESS),
        Run::Dies if !can_write => return (owed, list.clone()),
        Run::Dies if owed.iter().any(|address| address == TRAINER_ADDRESS) => {}
        Run::Dies => left.push(TRAINER_ADDRESS.to_owned()),
    }
    let left = match left.is_empty() {
        true => List::None,
        false if can_write => List::Owes(left),
        false => list.clone(),
    };
    (owed, left)
}

fn put(path: &Path, list: &List) {
    let text = match list {
        List::None => return,
        List::Senseless(text) => (*text).to_owned(),
        List::Owes(owed) => {
            let one = |address| {
                format!(r#"{{"address":"{address}","name":"T","since":"2026-12-30T10:00:00Z"}}"#)
            };
            format!("[{}]", owed.iter().map(one).collect::<Vec<_>>().join(","))
        }
    };
    fs::write(path, text).unwrap();
}

/// The list as somebody who can read it finds it.
fn look(path: &Path) -> List {
    let Ok(bytes) = fs::read(path) else {
        return List::None;
    };
    match serde_json::from_slice::<Vec<coach_devices::hub::Debt>>(&bytes) {
        Ok(owed) => List::Owes(owed.into_iter().map(|debt| debt.address).collect()),
        // One that makes no sense says as much as none, wherever it is.
        Err(_) => List::None,
    }
}

/// Over three starts, with every list, whether or not it can be read or written at each, and
/// whatever happens in the runs between: what each start knows as owed, whether a trainer that
/// is lent and told nothing is released, and what is left for the next are what they were
/// before lists were put aside.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn over_three_starts_the_same_is_owed_and_released_as_ever() {
    let both = || vec![OTHER.to_owned(), TRAINER_ADDRESS.to_owned()];
    let lists = [
        List::None,
        List::Senseless("[{\"address\":"),
        List::Senseless(""),
        List::Owes(vec![TRAINER_ADDRESS.to_owned()]),
        List::Owes(vec![OTHER.to_owned()]),
        List::Owes(both()),
    ];
    let mut starts: Vec<Start> = Vec::new();
    for can_read in [true, false] {
        starts.push((can_read, true, Run::NobodyRides));
        for run in [Run::Lent, Run::Dies] {
            starts.extend([(can_read, true, run), (can_read, false, run)]);
        }
    }
    for list in &lists {
        for first in &starts {
            for second in &starts {
                let mut root = tempfile::tempdir().unwrap();
                put(&root.path().join("debts.json"), list);
                let mut known = list.clone();
                for start in [*first, *second] {
                    let case = format!("{list:?}, {first:?}, {second:?}, at {start:?}");
                    let path = root.path().join("debts.json");
                    let temporary = path.with_extension("tmp");
                    let (can_read, can_write, run) = start;
                    if !can_read && path.exists() {
                        set_rights(&path, 0o000);
                        if fs::read(&path).is_ok() {
                            // Whoever runs this may read everything.
                            return;
                        }
                    }
                    if !can_write {
                        fs::create_dir(&temporary).unwrap();
                    }
                    let (owed, left) = rule(&known, start);
                    let mut lent = None;
                    if run == Run::NobodyRides {
                        let debts = Debts::kept_in(&path);
                        let found: Vec<_> = debts.all().into_iter().map(|d| d.address).collect();
                        assert_eq!(found, owed, "{case}");
                    } else {
                        let (sim, hub, source) = hub_at(&path).await;
                        let found: Vec<_> =
                            hub.debts().all().into_iter().map(|d| d.address).collect();
                        assert_eq!(found, owed, "{case}");
                        let lease = hub.lease(source).await.unwrap();
                        if run == Run::Lent {
                            lease.release().await.unwrap();
                            let is_owed = owed.iter().any(|address| address == TRAINER_ADDRESS);
                            let is_told = !sim.control_writes(TRAINER).is_empty();
                            assert_eq!(is_told, is_owed, "{case}");
                        } else {
                            lease.control().hold(Load::Power(Watts(200))).await.unwrap();
                            lent = Some((sim, hub, lease));
                        }
                    }
                    let sensible = |list: &List| match list {
                        List::Senseless(_) => List::None,
                        list => list.clone(),
                    };
                    // Written on another thread, which nobody waits for.
                    let mut seen = List::None;
                    for _ in 0..500 {
                        // It may go at this very moment.
                        let rights = std::os::unix::fs::PermissionsExt::from_mode(0o600);
                        let _ = fs::set_permissions(&path, rights);
                        seen = look(&path);
                        if seen == sensible(&left) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    assert_eq!(seen, sensible(&left), "{case}");
                    // The next run finds what is on the disk now: what this one does after
                    // its death is not looked at.
                    let next = tempfile::tempdir().unwrap();
                    // No look first: a list that says nothing may be on its way aside.
                    match fs::copy(&path, next.path().join("debts.json")) {
                        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                            panic!("{case}: {error}")
                        }
                        _ => {}
                    }
                    drop(lent);
                    root = next;
                    known = left;
                }
                let last = Debts::kept_in(root.path().join("debts.json"));
                let found: Vec<_> = last.all().into_iter().map(|d| d.address).collect();
                let (owed, _) = rule(&known, (true, true, Run::NobodyRides));
                assert_eq!(found, owed, "{list:?}, {first:?}, {second:?}, third start");
            }
        }
    }
}
