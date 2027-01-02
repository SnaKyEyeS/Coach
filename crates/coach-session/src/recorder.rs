//! Writes the journal on a thread of its own.
//!
//! A disk may stall for seconds, and an entry is not worth that: the ride hands
//! its entries over and goes on, the trainer first of all. What this costs is
//! that a crash may lose the entries of the last instants, which are still in
//! memory.

use std::io::{self, Write as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant as RealInstant};

use coach_core::units::Instant;
use coach_record::journal::{Body, Entry, JournalWriter, Sink, WriteError};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::spawn_blocking;

/// Most entries kept waiting for the disk: hours of riding.
const CAPACITY: usize = 100_000;
/// A disk that takes longer than this for one entry is worth telling, in real
/// time.
const STALL: Duration = Duration::from_secs(3);
/// Value of [`Shared::busy_since`] while the thread waits for work.
const IDLE: u64 = u64::MAX;

enum Message {
    Entry(Entry),
    Tick(Instant),
}

/// What the thread tells about itself.
struct Shared {
    /// Messages handed over and not yet dealt with.
    waiting: AtomicUsize,
    /// Real milliseconds since the start when the present message was begun.
    busy_since: AtomicU64,
    started: RealInstant,
}

impl Shared {
    fn millis(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(IDLE - 1)
    }
}

/// The ride's end of the journal. Dropping it lets the thread finish what it has
/// and close the file.
pub(crate) struct Recorder {
    queue: mpsc::Sender<Message>,
    outcomes: mpsc::Receiver<Result<(), String>>,
    /// The outcome of the last write that said something.
    outcome: Result<(), String>,
    shared: Arc<Shared>,
    capacity: usize,
    /// Entries that found no room, since the last one that did.
    dropped: u64,
}

/// How far the journal is behind its ride.
#[derive(Clone)]
pub struct Backlog(Arc<Shared>);

impl Backlog {
    /// Whether the journal's thread has dealt with everything that the ride has handed over:
    /// then a crash of the app at this moment loses nothing of it (a power cut may: see
    /// [`JournalWriter`]). Something may be on its way again by the time this returns, unless
    /// the ride stands still.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        // With the thread's `Release`: whoever reads the file then finds it there.
        self.0.waiting.load(Ordering::Acquire) == 0
    }
}

/// Tells when the journal is closed.
#[derive(Clone)]
pub(crate) struct Closed(watch::Receiver<bool>);

impl Closed {
    /// Waits for it, on a thread that may wait. The journal's own thread is none of the
    /// runtime's: awaited in a task it would look as if nothing was at work, and a paused
    /// clock would run on, minutes for a slow disk, while the ride is being closed.
    pub(crate) async fn wait(mut self) {
        let runtime = Handle::current();
        let closed = spawn_blocking(move || {
            // The sender goes with the thread: gone is closed as well.
            let _ = runtime.block_on(self.0.wait_for(|&is_closed| is_closed));
        });
        let _ = closed.await;
    }
}

impl Recorder {
    /// Starts the thread.
    pub(crate) fn start<S: Sink + Send + 'static>(
        writer: JournalWriter<S>,
    ) -> io::Result<(Self, Closed)> {
        Self::with_capacity(writer, CAPACITY)
    }

    fn with_capacity<S: Sink + Send + 'static>(
        writer: JournalWriter<S>,
        capacity: usize,
    ) -> io::Result<(Self, Closed)> {
        let (queue, messages) = mpsc::channel();
        let (report, outcomes) = mpsc::channel();
        let (done, closed) = watch::channel(false);
        let shared = Arc::new(Shared {
            waiting: AtomicUsize::new(0),
            busy_since: AtomicU64::new(IDLE),
            started: RealInstant::now(),
        });
        let theirs = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("journal".to_owned())
            .spawn(move || {
                write(writer, &messages, &report, &theirs);
                done.send_replace(true);
            })?;
        let recorder = Self {
            queue,
            outcomes,
            outcome: Ok(()),
            shared,
            capacity,
            dropped: 0,
        };
        Ok((recorder, Closed(closed)))
    }

    /// What is still to be written, to look at from anywhere.
    pub(crate) fn backlog(&self) -> Backlog {
        Backlog(Arc::clone(&self.shared))
    }

    /// Hands an entry over. Never waits; without room the entry is lost, and
    /// the journal will say so.
    pub(crate) fn record(&mut self, entry: Entry) {
        if self.shared.waiting.load(Ordering::Relaxed) >= self.capacity {
            self.dropped += 1;
            return;
        }
        if self.dropped > 0 {
            let message = format!("{} entries lost: the disk was too slow", self.dropped);
            self.dropped = 0;
            self.send(Message::Entry(Entry::new(
                entry.at,
                Body::Diagnostic { message },
            )));
        }
        self.send(Message::Entry(entry));
    }

    /// Lets the journal be synced also when nothing is recorded.
    pub(crate) fn tick(&mut self, now: Instant) {
        // One that finds no room is not missed.
        if self.shared.waiting.load(Ordering::Relaxed) < self.capacity {
            self.send(Message::Tick(now));
        }
    }

    fn send(&self, message: Message) {
        self.shared.waiting.fetch_add(1, Ordering::Relaxed);
        // The thread lives as long as this end of the queue.
        let _ = self.queue.send(message);
    }

    /// Whether what is handed over reaches the disk; if not, why.
    pub(crate) fn health(&mut self) -> Result<(), String> {
        if let Some(outcome) = self.outcomes.try_iter().last() {
            self.outcome = outcome;
        }
        if self.dropped > 0 {
            return Err("the disk is too slow".to_owned());
        }
        let busy_since = self.shared.busy_since.load(Ordering::Relaxed);
        let busy = self.shared.millis().saturating_sub(busy_since);
        if busy_since != IDLE && u128::from(busy) > STALL.as_millis() {
            return Err("the disk does not respond".to_owned());
        }
        self.outcome.clone()
    }
}

/// The thread: writes until the ride lets go of the queue.
fn write<S: Sink>(
    mut writer: JournalWriter<S>,
    messages: &mpsc::Receiver<Message>,
    report: &mpsc::Sender<Result<(), String>>,
    shared: &Shared,
) {
    // Why the last write failed, and how many entries were lost since one went well.
    let mut failure: Option<(String, u64)> = None;
    while let Ok(message) = messages.recv() {
        shared.busy_since.store(shared.millis(), Ordering::Relaxed);
        let (result, written) = match message {
            Message::Entry(entry) => (writer.append(&entry), Some(entry.at)),
            Message::Tick(now) => (writer.tick(now), None),
        };
        shared.busy_since.store(IDLE, Ordering::Relaxed);
        match result {
            // Only an entry that was written shows that it works again: a tick
            // often has nothing to do.
            Ok(()) => {
                if let Some(at) = written
                    && let Some((error, lost)) = failure.take()
                {
                    // They are not written now: the replay does without any line,
                    // and one out of its time would only mislead it.
                    let message = format!("{lost} entries lost: {error}");
                    // If this is lost as well, nothing more is.
                    let _ = writer.append(&Entry::new(at, Body::Diagnostic { message }));
                    let _ = report.send(Ok(()));
                }
            }
            // One bad value; the journal itself is fine.
            Err(WriteError::Unreadable) => {}
            Err(WriteError::Io(error)) => {
                let said = coach_record::disk_in_plain_words(&error).to_owned();
                // The rider first: the log may be on the same disk.
                let _ = report.send(Err(said));
                let error = error.to_string();
                if failure.is_none() {
                    // For the log: the journal may never take it. Not `eprintln!`, which
                    // panics if the log is full as well, and would end this thread.
                    let _ = writeln!(
                        io::stderr(),
                        "the ride's journal cannot be written: {error}"
                    );
                }
                let lost = failure.take().map_or(0, |(_, lost)| lost);
                failure = Some((error, lost + u64::from(written.is_some())));
            }
        }
        // Last: what is not waited for any more is written, and what came of it is told.
        shared.waiting.fetch_sub(1, Ordering::Release);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use coach_record::journal::{Athlete, Header};

    use super::*;

    /// A disk that can be made to fail or to hang.
    #[derive(Clone, Default)]
    pub(crate) struct Disk {
        pub(crate) content: Arc<Mutex<Vec<u8>>>,
        pub(crate) fails: Arc<AtomicBool>,
        hangs: Arc<AtomicBool>,
    }

    /// The disk answers again once this is dropped, also by a test that fails: whoever
    /// waits for the journal then would otherwise wait for ever.
    pub(crate) struct Hanging(Arc<AtomicBool>);

    impl Drop for Hanging {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Relaxed);
        }
    }

    impl Disk {
        /// Answers nobody from here on.
        pub(crate) fn hang(&self) -> Hanging {
            self.hangs.store(true, Ordering::Relaxed);
            Hanging(Arc::clone(&self.hangs))
        }

        fn obey(&self) -> io::Result<()> {
            while self.hangs.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            if self.fails.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        }

        pub(crate) fn writer(&self) -> Result<JournalWriter<Self>, Box<dyn std::error::Error>> {
            let athlete = Athlete {
                ftp_w: 190,
                weight_kg: Some(60.0),
            };
            let started_at = "2026-12-26T17:00:00Z".parse()?;
            Ok(JournalWriter::create(
                self.clone(),
                &Header::new("test", started_at, athlete),
            )?)
        }
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.obey()?;
            if let Ok(mut content) = self.content.lock() {
                content.extend_from_slice(bytes);
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Sink for Disk {
        fn sync(&mut self) -> io::Result<()> {
            self.obey()
        }
    }

    fn entry(second: u64) -> Entry {
        Entry::new(Instant(second * 1000), Body::Power { src: 1, w: 100 })
    }

    /// Waits until the thread has dealt with everything.
    fn settle(recorder: &Recorder) {
        while !recorder.backlog().is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_failure_lasts_until_an_entry_is_written() -> TestResult {
        let disk = Disk::default();
        let (mut recorder, _closed) = Recorder::start(disk.writer()?)?;
        recorder.record(entry(1));
        settle(&recorder);
        assert_eq!(recorder.health(), Ok(()));
        disk.fails.store(true, Ordering::Relaxed);
        for second in 2..30 {
            recorder.record(entry(second));
            settle(&recorder);
            // Ticks have nothing to sync, and nothing to say.
            for _ in 0..4 {
                recorder.tick(Instant(second * 1000));
                settle(&recorder);
                assert_eq!(recorder.health(), Err("the disk is full".to_owned()));
            }
        }
        disk.fails.store(false, Ordering::Relaxed);
        recorder.tick(Instant(30_000));
        settle(&recorder);
        assert!(recorder.health().is_err());
        recorder.record(entry(31));
        settle(&recorder);
        assert_eq!(recorder.health(), Ok(()));
        // The hole is told in the journal.
        let content = String::from_utf8(disk.content.lock().map_err(|_| "poisoned")?.clone())?;
        // In the system's words.
        let raw = io::Error::from(io::ErrorKind::StorageFull).to_string();
        assert!(
            content.contains(&format!("28 entries lost: {raw}")),
            "{content}"
        );
        Ok(())
    }

    /// The log of the host is a file beside the rides, on the disk that is full: then a line
    /// for the log fails as well. The journal goes on once there is room again, and the
    /// rider is told until then. In a process of its own, whose standard error is full.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_too_full_for_the_log_as_well_does_not_end_the_journal() -> TestResult {
        const CHILD: &str = "COACH_TEST_STANDARD_ERROR_IS_FULL";
        const NAME: &str =
            "recorder::tests::a_disk_too_full_for_the_log_as_well_does_not_end_the_journal";
        if std::env::var_os(CHILD).is_none() {
            let full = std::fs::File::options().write(true).open("/dev/full")?;
            // And one where whoever took the lines is gone.
            let (reader, gone) = io::pipe()?;
            drop(reader);
            for (what, takes_nothing) in [
                ("full", std::process::Stdio::from(full)),
                ("gone", std::process::Stdio::from(gone)),
            ] {
                let child = std::process::Command::new(std::env::current_exe()?)
                    .args(["--exact", NAME, "--nocapture"])
                    .env(CHILD, "1")
                    .stderr(takes_nothing)
                    .output()?;
                let said = String::from_utf8_lossy(&child.stdout);
                assert!(child.status.success(), "{what}: {said}");
            }
            return Ok(());
        }
        let within_a_while = |is_so: &mut dyn FnMut() -> bool| {
            (0..1000).any(|_| {
                std::thread::sleep(Duration::from_millis(2));
                is_so()
            })
        };
        let disk = Disk::default();
        let (mut recorder, _closed) = Recorder::start(disk.writer()?)?;
        disk.fails.store(true, Ordering::Relaxed);
        recorder.record(entry(1));
        let is_told = within_a_while(&mut || recorder.health().is_err());
        disk.fails.store(false, Ordering::Relaxed);
        recorder.record(entry(2));
        let is_written = within_a_while(&mut || {
            let content = disk.content.lock().map(|content| content.clone());
            String::from_utf8_lossy(&content.unwrap_or_default()).contains("entries lost")
        });
        println!("the rider is told: {is_told}; the journal goes on: {is_written}");
        assert!(is_told && is_written);
        Ok(())
    }

    #[test]
    fn a_disk_that_hangs_holds_nobody_up_and_is_told() -> TestResult {
        let disk = Disk::default();
        let (mut recorder, closed) = Recorder::with_capacity(disk.writer()?, 10)?;
        let hanging = disk.hang();
        let started = RealInstant::now();
        for second in 0..25 {
            recorder.record(entry(second));
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(recorder.health(), Err("the disk is too slow".to_owned()));

        drop(hanging);
        settle(&recorder);
        recorder.record(entry(26));
        assert_eq!(recorder.health(), Ok(()));
        drop(recorder);
        while !*closed.0.borrow() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let content = String::from_utf8(disk.content.lock().map_err(|_| "poisoned")?.clone())?;
        assert!(content.contains("15 entries lost"), "{content}");
        assert_eq!(content.matches("\"power\"").count(), 11);
        Ok(())
    }

    /// What is not written yet is told for as long as the disk takes, and no longer: then it
    /// is in the file.
    #[test]
    fn a_backlog_lasts_until_everything_is_written() -> TestResult {
        let disk = Disk::default();
        let (mut recorder, _closed) = Recorder::start(disk.writer()?)?;
        let backlog = recorder.backlog();
        assert!(backlog.is_empty());
        let hanging = disk.hang();
        for second in 1..=20 {
            recorder.record(entry(second));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(!backlog.is_empty());
        drop(hanging);
        settle(&recorder);
        let content = String::from_utf8(disk.content.lock().map_err(|_| "poisoned")?.clone())?;
        assert_eq!(content.matches("\"power\"").count(), 20);
        Ok(())
    }

    /// The time of a test is its own: it does not run on while a slow disk closes the
    /// journal, whatever else has timers then.
    #[tokio::test(start_paused = true)]
    async fn a_paused_clock_stands_while_the_journal_is_closed() -> TestResult {
        let disk = Disk::default();
        let (mut recorder, closed) = Recorder::start(disk.writer()?)?;
        let ticking = tokio::spawn(async {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
        let hanging = disk.hang();
        recorder.record(entry(1));
        drop(recorder);
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(hanging);
        });
        let before = tokio::time::Instant::now();
        closed.wait().await;
        assert_eq!(before.elapsed(), Duration::ZERO);
        ticking.abort();
        assert!(slow.join().is_ok());
        Ok(())
    }

    #[test]
    fn a_stall_is_told_before_the_queue_is_full() -> TestResult {
        let disk = Disk::default();
        let (mut recorder, _closed) = Recorder::start(disk.writer()?)?;
        let hanging = disk.hang();
        recorder.record(entry(1));
        std::thread::sleep(STALL + Duration::from_millis(300));
        assert!(recorder.health().is_err());
        drop(hanging);
        settle(&recorder);
        assert_eq!(recorder.health(), Ok(()));
        Ok(())
    }
}
