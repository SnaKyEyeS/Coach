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

/// Trainers are taken and released by several at once, each write on a thread of its own as in
/// the app: whoever has taken one finds it in the list until he has released it, whatever write
/// of a release is under way, and in the end the list holds nothing.
#[test]
fn whatever_runs_at_once_a_trainer_that_is_taken_is_in_the_list() {
    let (_root, file) = folder_with(&[OLD]);
    let debts = Debts::kept_in(&file);
    // Long enough for the writes of releases to be overtaken while they sync.
    *lock(&debts.disk.takes) = Duration::from_micros(300);
    std::thread::scope(|scope| {
        for address in ["A1", "B2", "C3", "D4"] {
            let (debts, file) = (&debts, &file);
            scope.spawn(move || {
                for round in 0..150_u64 {
                    debts.owe(address, "Trainer");
                    debts.write().unwrap();
                    for _ in 0..round % 4 {
                        assert!(Debts::kept_in(file).has(address), "{address}, {round}");
                        std::thread::sleep(Duration::from_micros(100 * (round % 7)));
                    }
                    lock(&debts.owed).retain(|debt| debt.address != address);
                    scope.spawn(move || debts.strike().unwrap());
                }
            });
        }
    });
    assert_eq!(addresses(&Debts::kept_in(&file)), [OLD]);
    assert!(!temporary_for(&file).exists());
}
