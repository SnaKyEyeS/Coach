use super::*;
use crate::journal::{Athlete, PauseCause};

/// Remembers what was durable at each sync.
#[derive(Default)]
struct Disk {
    written: Vec<u8>,
    synced: usize,
    syncs: u32,
    failing: bool,
}

impl Write for Disk {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.failing {
            // Half a line gets through, then the disk is full.
            self.written.extend_from_slice(&data[..data.len() / 2]);
            self.failing = false;
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.written.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sink for Disk {
    fn sync(&mut self) -> io::Result<()> {
        self.synced = self.written.len();
        self.syncs += 1;
        Ok(())
    }
}

fn header() -> Header {
    let athlete = Athlete {
        ftp_w: 190,
        weight_kg: Some(60.0),
    };
    Header::new("test", jiff::Timestamp::UNIX_EPOCH, athlete)
}

fn power(at: u64) -> Entry {
    Entry::new(Instant(at), Body::Power { src: 1, w: 200 })
}

#[test]
fn every_entry_is_handed_over_at_once_and_synced_by_interval() -> Result<(), WriteError> {
    let mut writer = JournalWriter::create(Disk::default(), &header())?;
    assert_eq!(writer.sink().syncs, 1);
    for second in 1..=12 {
        let before = writer.sink().written.len();
        writer.append(&power(second * 1000))?;
        assert!(writer.sink().written.len() > before);
        // Never more than the interval at risk.
        assert_eq!(
            writer.sink().syncs,
            1 + u32::try_from(second / 5).unwrap_or(0)
        );
    }
    Ok(())
}

#[test]
fn pause_and_finish_sync_at_once_and_silence_by_tick() -> Result<(), WriteError> {
    let mut writer = JournalWriter::create(Disk::default(), &header())?;
    let pause = Body::Pause {
        reason: PauseCause::User,
    };
    writer.append(&Entry::new(Instant(100), pause))?;
    assert_eq!(writer.sink().synced, writer.sink().written.len());
    writer.append(&power(200))?;
    writer.tick(Instant(4000))?;
    assert!(writer.sink().synced < writer.sink().written.len());
    writer.tick(Instant(5100))?;
    assert_eq!(writer.sink().synced, writer.sink().written.len());
    let syncs = writer.sink().syncs;
    // Nothing new: nothing to sync.
    writer.tick(Instant(60_000))?;
    assert_eq!(writer.sink().syncs, syncs);
    Ok(())
}

#[test]
fn a_failed_write_does_not_spoil_the_next_line() -> Result<(), Box<dyn std::error::Error>> {
    let mut writer = JournalWriter::create(Disk::default(), &header())?;
    writer.sink.failing = true;
    assert!(writer.append(&power(1)).is_err());
    writer.append(&power(2))?;
    let disk = writer.into_sink();
    let mut reader = crate::journal::JournalReader::new(disk.written.as_slice())?;
    let entries = reader.by_ref().collect::<io::Result<Vec<_>>>()?;
    assert_eq!(entries, [power(2)]);
    assert_eq!(reader.stats().corrupt_lines, 1);
    Ok(())
}

#[test]
fn what_could_not_be_read_back_is_refused() -> Result<(), WriteError> {
    let mut writer = JournalWriter::create(Vec::new(), &header())?;
    let length = writer.sink().len();
    for body in [
        Body::Cadence {
            src: 1,
            rpm: f32::NAN,
        },
        Body::Rr {
            src: 1,
            ms: vec![f32::INFINITY],
        },
        Body::Unknown,
    ] {
        let result = writer.append(&Entry::new(Instant(1), body));
        assert!(matches!(result, Err(WriteError::Unreadable)));
    }
    assert_eq!(writer.sink().len(), length);
    Ok(())
}
