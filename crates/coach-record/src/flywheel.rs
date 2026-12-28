//! What the last rides have shown of a trainer's flywheel, from their journals.
//!
//! The journals are the only place that has it. So it is there as soon as a ride has shown it, also if the ride was
//! never finished; a ride that is deleted takes what it has shown with it; and nothing can disagree with the ride.

use coach_core::flywheel::can_be_shown;

use crate::journal::{Body, Entry, Header};
use crate::store::{RideDir, RideStore};

/// So many rides back it is looked. Each is some megabytes to read, before a ride begins.
const LOOKED_AT: usize = 30;

/// The most that the flywheel of the trainer with this identifier can weigh, in kg, by what each of the last rides on it
/// has shown with this power meter, the latest first. Rides on another trainer or with another meter, and those that have
/// shown nothing, are left out; so is a journal that cannot be read, for what it has shown is not needed, and a line with
/// what no wheel can weigh.
pub fn shown(store: &RideStore, trainer: &str, meter: &str) -> impl Iterator<Item = f64> {
    let rides = store.rides().unwrap_or_default().into_iter().rev();
    rides
        .take(LOOKED_AT)
        .filter_map(move |ride| shown_in(&ride, trainer, meter))
}

/// What one ride has shown: the least of it.
fn shown_in(ride: &RideDir, trainer: &str, meter: &str) -> Option<f64> {
    let journal = std::fs::read(ride.journal_path()).ok()?;
    let journal = String::from_utf8_lossy(&journal);
    let mut lines = journal.lines();
    let header: Header = serde_json::from_str(lines.next()?).ok()?;
    let mut devices = header.devices;
    let mut least: Option<f64> = None;
    // Two kinds in tens of thousands of lines: the others are not taken apart.
    let of_these =
        |line: &&str| line.contains(r#""k":"flywheel""#) || line.contains(r#""k":"device""#);
    for line in lines.filter(of_these) {
        match serde_json::from_str::<Entry>(line).map(|entry| entry.body) {
            Ok(Body::Device(device)) => devices.push(device),
            Ok(Body::Flywheel(shown)) if can_be_shown(shown.at_most_kg) => {
                let is = |source: u32, id: &str| {
                    let known = devices.iter().rev().find(|device| device.source == source);
                    known.is_some_and(|device| device.id == id)
                };
                if is(shown.src, trainer) && is(shown.meter, meter) {
                    let most = shown.at_most_kg;
                    least = Some(least.map_or(most, |least| least.min(most)));
                }
            }
            _ => {}
        }
    }
    least
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "tests")]
mod tests {
    use coach_core::units::Instant;

    use super::*;
    use crate::journal::{Athlete, DeviceRecord, FlywheelRecord};

    const ATHLETE: Athlete = Athlete {
        ftp_w: 200,
        weight_kg: None,
    };

    fn device(source: u32, id: &str) -> DeviceRecord {
        DeviceRecord {
            source,
            id: id.to_owned(),
            // Two trainers of one kind have the same name.
            name: Some("Trainer".to_owned()),
            capabilities: Vec::new(),
            roles: Vec::new(),
        }
    }

    fn says(src: u32, meter: u32, at_most_kg: f64) -> Body {
        Body::Flywheel(FlywheelRecord {
            src,
            meter,
            at_most_kg,
        })
    }

    /// A ride of that day with the trainer `a` and the meter `m`, and what is written in it. It is not finished.
    fn ride(store: &RideStore, day: u8, bodies: &[Body]) -> RideDir {
        let at = format!("2026-12-{day:02}T17:00:00Z").parse().unwrap();
        let mut header = Header::new("test", at, ATHLETE);
        header.devices = vec![device(1, "a"), device(2, "m")];
        let (dir, mut writer) = store.create(&header).unwrap();
        for body in bodies {
            let entry = Entry::new(Instant(1000), body.clone());
            writer.append(&entry).unwrap();
        }
        writer.sync().unwrap();
        dir
    }

    fn seen(store: &RideStore, trainer: &str, meter: &str) -> Vec<f64> {
        shown(store, trainer, meter).collect()
    }

    #[test]
    fn each_ride_tells_the_least_that_it_has_shown_of_this_trainer_with_this_meter() {
        let root = tempfile::tempdir().unwrap();
        let store = RideStore::new(root.path());
        assert!(seen(&store, "a", "m").is_empty());
        ride(&store, 1, &[says(1, 2, 14.0), says(1, 2, 9.5)]);
        // Nothing shown; and a ride carried on, which began to learn anew.
        ride(&store, 2, &[Body::Start, says(3, 2, 1.0)]);
        ride(
            &store,
            3,
            &[says(1, 2, 11.0), Body::Start, says(1, 2, 30.0)],
        );
        // Another trainer of the same name came later, and the first one again under a new number.
        let others = [
            Body::Device(device(3, "b")),
            says(3, 2, 40.0),
            says(1, 1, 7.0),
            Body::Device(device(4, "a")),
            says(4, 2, 12.0),
        ];
        ride(&store, 4, &others);
        assert_eq!(seen(&store, "a", "m"), [12.0, 11.0, 9.5]);
        assert_eq!(seen(&store, "b", "m"), [40.0]);
        // The trainer told the power itself for a while.
        assert_eq!(seen(&store, "a", "a"), [7.0]);
        assert!(seen(&store, "m", "a").is_empty());
    }

    /// As a crash leaves it: a line cut off, one that is damaged, a file that is no journal.
    #[test]
    fn what_cannot_be_read_is_left_out() {
        let root = tempfile::tempdir().unwrap();
        let store = RideStore::new(root.path());
        let dir = ride(&store, 1, &[says(1, 2, 9.0), says(1, 2, 8.0)]);
        let path = dir.journal_path();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.truncate(bytes.len() - 5);
        std::fs::write(&path, &bytes).unwrap();
        let other = ride(&store, 2, &[says(1, 2, 5.0)]);
        std::fs::write(other.journal_path(), [0xff, 0xfe, b'\n']).unwrap();
        assert_eq!(seen(&store, "a", "m"), [9.0]);
    }

    /// A line with what no wheel can weigh does not stand for the good ones of its ride.
    #[test]
    fn a_line_that_cannot_be_true_is_left_out() {
        let root = tempfile::tempdir().unwrap();
        let store = RideStore::new(root.path());
        ride(
            &store,
            1,
            &[says(1, 2, 14.0), says(1, 2, 0.0), says(1, 2, 9.5)],
        );
        ride(&store, 2, &[says(1, 2, -3.0)]);
        assert_eq!(seen(&store, "a", "m"), [9.5]);
    }

    #[test]
    fn it_looks_no_further_back_than_some_rides() {
        let root = tempfile::tempdir().unwrap();
        let store = RideStore::new(root.path());
        ride(&store, 1, &[says(1, 2, 9.0)]);
        for _ in 1..LOOKED_AT {
            ride(&store, 2, &[]);
        }
        assert_eq!(seen(&store, "a", "m"), [9.0]);
        ride(&store, 3, &[]);
        assert!(seen(&store, "a", "m").is_empty());
    }
}
