//! A disk on which each sync takes long: a trainer that is taken right after a release, or
//! with a list that was not read, is in the list when it is taken. In real time.
//!
//! Before the list was replaced in one step, such a taking waited for one sync of the
//! release's write and one of its own.

use super::*;

async fn hub_with(debts: &Arc<Debts>) -> (DeviceHub, SourceId) {
    let options = HubOptions {
        debts: Arc::clone(debts),
        ..HubOptions::default()
    };
    let hub = DeviceHub::new(Arc::new(SimTransport::new(1)), options);
    let mut scan = hub.scan().await.unwrap();
    let discovery = loop {
        let discovery = scan.recv().await.unwrap();
        if discovery.name.as_deref() == Some(TRAINER) {
            break discovery;
        }
    };
    drop(scan);
    hub.remember(found(&discovery));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let source = hub.states().borrow()[0].source;
    (hub, source)
}

/// How long taking the trainer waits, in milliseconds. It is in the list by then.
async fn listed_when_taken(hub: &DeviceHub, source: SourceId, file: &Path) -> (ControlLease, u128) {
    let start = Instant::now();
    let lease = hub.lease(source).await.unwrap();
    let waited = start.elapsed().as_millis();
    assert!(
        Debts::kept_in(file).has(TRAINER_ADDRESS),
        "taken after {waited} ms and not in the list"
    );
    (lease, waited)
}

/// Taken, released and at once taken again, with this list from an earlier run.
async fn taken_again(old: &[&str], sync_takes: u64) -> u128 {
    let (_root, file) = folder_with(old);
    let debts = Arc::new(Debts::kept_in(&file));
    let (hub, source) = hub_with(&debts).await;
    let lease = hub.lease(source).await.unwrap();
    *lock(&debts.disk.takes) = Duration::from_millis(sync_takes);
    lease.release().await.unwrap();
    listed_when_taken(&hub, source, &file).await.1
}

/// Two syncs of its own, the new list and its folder, and none of the release's: that one
/// would make it three, and with another trainer owed hold the list up past the two seconds.
#[tokio::test]
async fn taken_right_after_a_release_on_a_disk_with_slow_syncs() {
    for (old, sync_takes, most) in [
        (&[OLD][..], 700, 1900),
        (&[], 700, 1900),
        (&[OLD], 1200, 2300),
    ] {
        let waited = taken_again(old, sync_takes).await;
        assert!(waited < most, "{old:?}, {sync_takes} ms: {waited} ms");
    }
}

/// The list keeps its second name without a sync of its own before the new one has its place.
#[tokio::test]
async fn the_first_taking_with_a_list_not_read_on_a_disk_with_slow_syncs() {
    let (_root, file) = folder_with(&[OLD]);
    let debts = Arc::new(Debts::kept_in(&file));
    // As after a start at which the disk did not give it.
    debts.is_unread.store(true, Ordering::Relaxed);
    *lock(&debts.disk.takes) = Duration::from_millis(1200);
    let (hub, source) = hub_with(&debts).await;
    let (_lease, waited) = listed_when_taken(&hub, source, &file).await;
    assert!(waited < 2300, "{waited} ms");
}
