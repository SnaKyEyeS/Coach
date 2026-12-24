//! From the hub's terms to those of a ride's journal and back.
//!
//! The hub counts its devices and its time from the start of the app. A ride that
//! is carried on after a crash goes on with the numbers and the time of its
//! journal, which another run of the app began.

use coach_core::sample::{Sample, SourceId};
use coach_core::units::Instant;
use coach_devices::clock::SessionClock;
use coach_devices::device::DeviceEvent;
use coach_record::journal::{Body, Entry, Header};
use jiff::Timestamp;

use crate::device::DeviceInfo;
use crate::machine::RideCommand;
use crate::roles::Roles;

pub(crate) struct Frame {
    clock: SessionClock,
    /// Journal time minus hub time, in milliseconds.
    offset: i64,
    /// Number at the hub, number in the journal.
    numbers: Vec<(SourceId, SourceId)>,
}

impl Frame {
    /// Of a new ride: the hub's own terms.
    pub(crate) fn new(clock: SessionClock, devices: &[DeviceInfo]) -> Self {
        Self {
            clock,
            offset: 0,
            numbers: devices.iter().map(|d| (d.source, d.source)).collect(),
        }
    }

    /// Of a ride carried on at the wall-clock time `wall`. A device keeps the
    /// number it had by its address; others get new ones. Time goes on with the
    /// time of day, and never back.
    pub(crate) fn resuming(
        clock: SessionClock,
        devices: &[DeviceInfo],
        header: &Header,
        entries: &[Entry],
        wall: Timestamp,
    ) -> Self {
        let mut known: Vec<(&str, u32)> = header
            .devices
            .iter()
            .map(|device| (device.id.as_str(), device.source))
            .collect();
        known.extend(entries.iter().filter_map(|entry| match &entry.body {
            Body::Device(device) => Some((device.id.as_str(), device.source)),
            _ => None,
        }));
        let mut next = known.iter().map(|&(_, number)| number + 1).max();
        let numbers = devices
            .iter()
            .map(|device| {
                let before = known.iter().find(|&&(id, _)| id == device.id);
                let number = before.map_or_else(
                    || {
                        let number = next.unwrap_or(0);
                        next = Some(number + 1);
                        number
                    },
                    |&(_, number)| number,
                );
                (device.source, SourceId(number))
            })
            .collect();

        let since = wall.as_millisecond() - header.started_at.as_millisecond();
        let by_the_clock = i64::try_from(header.origin_ms)
            .unwrap_or(i64::MAX)
            .saturating_add(since);
        let last = entries.iter().map(|entry| entry.at.0).max().unwrap_or(0);
        let now = by_the_clock.max(i64::try_from(last).unwrap_or(i64::MAX));
        let hub_now = i64::try_from(clock.now().0).unwrap_or(i64::MAX);
        Self {
            offset: now.saturating_sub(hub_now),
            clock,
            numbers,
        }
    }

    /// The hub's clock.
    pub(crate) fn clock(&self) -> &SessionClock {
        &self.clock
    }

    fn time(&self, at: Instant) -> Instant {
        Instant(at.0.saturating_add_signed(self.offset))
    }

    /// Now, in the journal's time.
    pub(crate) fn now(&self) -> Instant {
        self.time(self.clock.now())
    }

    fn number(&self, source: SourceId) -> Option<SourceId> {
        self.numbers
            .iter()
            .find(|&&(hub, _)| hub == source)
            .map(|&(_, journal)| journal)
    }

    /// The hub's number of a device of the ride.
    pub(crate) fn at_the_hub(&self, source: SourceId) -> Option<SourceId> {
        self.numbers
            .iter()
            .find(|&&(_, journal)| journal == source)
            .map(|&(hub, _)| hub)
    }

    /// The devices with their numbers in the journal.
    pub(crate) fn devices(&self, devices: Vec<DeviceInfo>) -> Vec<DeviceInfo> {
        devices
            .into_iter()
            .map(|device| DeviceInfo {
                source: self.number(device.source).unwrap_or(device.source),
                ..device
            })
            .collect()
    }

    /// The rider's wishes in the journal's terms. A device that is not part of
    /// the ride keeps its number, which no device of the ride has.
    pub(crate) fn roles(&self, roles: Roles) -> Roles {
        let wish = |source: Option<SourceId>| {
            source.map(|source| self.number(source).unwrap_or(SourceId(u32::MAX)))
        };
        Roles {
            power_reference: wish(roles.power_reference),
            trainer: wish(roles.trainer),
            cadence: wish(roles.cadence),
            heart_rate: wish(roles.heart_rate),
        }
    }

    /// An event in the journal's terms; `None` if the device is not part of the
    /// ride.
    pub(crate) fn event(&self, event: DeviceEvent) -> Option<DeviceEvent> {
        let source = self.number(event.source())?;
        Some(match event {
            // Only captures want these.
            DeviceEvent::Raw { .. } => return None,
            DeviceEvent::Sample(sample) => DeviceEvent::Sample(Sample {
                source,
                at: self.time(sample.at),
                reading: sample.reading,
            }),
            DeviceEvent::Notice { at, notice, .. } => DeviceEvent::Notice {
                source,
                at: self.time(at),
                notice,
            },
            DeviceEvent::Battery { at, percent, .. } => DeviceEvent::Battery {
                source,
                at: self.time(at),
                percent,
            },
            DeviceEvent::Button { at, change, .. } => DeviceEvent::Button {
                source,
                at: self.time(at),
                change,
            },
        })
    }

    /// A command in the journal's terms.
    pub(crate) fn command(&self, command: RideCommand) -> Option<RideCommand> {
        Some(match command {
            RideCommand::SetReference(source) => RideCommand::SetReference(self.number(source)?),
            command => command,
        })
    }
}

#[cfg(test)]
mod tests {
    use coach_core::sample::{Capability, Reading};
    use coach_core::units::Watts;
    use coach_record::journal::{Athlete, DeviceRecord};

    use super::*;

    fn device(source: u32, id: &str) -> DeviceInfo {
        DeviceInfo::new(SourceId(source), id, id, &[Capability::Power])
    }

    #[tokio::test(start_paused = true)]
    async fn a_ride_carried_on_keeps_its_numbers_and_its_time()
    -> Result<(), Box<dyn std::error::Error>> {
        let started_at: Timestamp = "2026-12-26T17:00:00Z".parse()?;
        let athlete = Athlete {
            ftp_w: 190,
            weight_kg: None,
        };
        let record = |source, id: &str| DeviceRecord {
            source,
            id: id.to_owned(),
            name: None,
            capabilities: Vec::new(),
            roles: Vec::new(),
        };
        let header = Header {
            origin_ms: 5000,
            devices: vec![record(0, "trainer"), record(1, "pedals")],
            ..Header::new("test", started_at, athlete)
        };
        let entries = [Entry::new(
            Instant(65_000),
            Body::Device(record(4, "strap")),
        )];
        // Other numbers in this run of the app, and one that is new.
        let devices = [device(0, "strap"), device(1, "spare"), device(2, "trainer")];
        let clock = SessionClock::start();
        tokio::time::advance(std::time::Duration::from_secs(3)).await;
        let wall = "2026-12-26T17:10:00Z".parse()?;
        let frame = Frame::resuming(clock.clone(), &devices, &header, &entries, wall);
        assert_eq!(frame.now(), Instant(605_000));
        let numbers: Vec<u32> = frame
            .devices(devices.to_vec())
            .iter()
            .map(|device| device.source.0)
            .collect();
        assert_eq!(numbers, [4, 5, 0]);
        assert_eq!(frame.at_the_hub(SourceId(4)), Some(SourceId(0)));
        let sample = |source| {
            DeviceEvent::Sample(Sample {
                source: SourceId(source),
                at: Instant(2000),
                reading: Reading::Power(Watts(1)),
            })
        };
        assert!(matches!(
            frame.event(sample(2)),
            Some(DeviceEvent::Sample(Sample {
                source: SourceId(0),
                at: Instant(604_000),
                ..
            }))
        ));
        assert_eq!(frame.event(sample(7)), None);

        // The time of day was put back meanwhile: the journal's is not.
        let wall = "2026-12-26T16:00:00Z".parse()?;
        let frame = Frame::resuming(clock, &devices, &header, &entries, wall);
        assert_eq!(frame.now(), Instant(65_000));
        Ok(())
    }
}
