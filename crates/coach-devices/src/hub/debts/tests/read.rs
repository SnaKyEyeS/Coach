//! An independent reading (issue 190): two that write the same list.

use super::*;

/// Writes, and has this happen once the new list is synced and has not taken its place.
fn write_with(debts: &Debts, meanwhile: impl Fn()) -> io::Result<()> {
    let mut step = 0;
    debts.write_in_steps(&mut || {
        step += 1;
        // Before anything; created; written; synced.
        if step == 4 {
            meanwhile();
        }
        Ok(())
    })
}

/// A hub that is made by another process while this one writes takes the new list away before
/// it is in its place. The host's lock on the data keeps that from happening in the app. The
/// old list stays whole, and it is told.
#[tokio::test]
async fn a_second_hub_takes_a_list_that_is_being_written_and_the_old_one_stays() {
    let (_root, file) = folder_with(&[OLD]);
    let debts = Debts::kept_in(&file);
    debts.owe(NEW, "Trainer");
    let second = Arc::new(Debts::kept_in(&file));
    let written = write_with(&debts, || {
        let debts = Arc::clone(&second);
        let options = HubOptions {
            debts,
            ..HubOptions::default()
        };
        drop(DeviceHub::new(Arc::new(SimTransport::new(1)), options));
    });
    assert!(written.is_err());
    assert_eq!(next_start(&file).await, [OLD]);
    // And the next write of the same run makes up for it.
    debts.write().unwrap();
    assert_eq!(next_start(&file).await, [OLD, NEW]);
}

/// Two processes that write at once have one temporary file between them: half of what the
/// second writes can be taken for the list.
#[tokio::test]
#[ignore = "as on develop, and the host's lock on the data keeps it from happening"]
async fn a_second_writer_does_not_put_half_a_list_in_its_place() {
    let (_root, file) = folder_with(&[OLD]);
    let debts = Debts::kept_in(&file);
    debts.owe(NEW, "Trainer");
    let second = Debts::kept_in(&file);
    write_with(&debts, || {
        write_until(&second, 1);
    })
    .unwrap();
    assert_eq!(next_start(&file).await, [OLD, NEW]);
}
