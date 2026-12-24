//! The boundary between the core (its own threads) and a front end that must
//! never wait. No engine type appears here.
//!
//! Rules: the core thread never calls the engine; state goes out as an
//! immutable `Arc` swapped under a lock held for the swap only; events that
//! must not be lost go out through a queue; commands go in through a channel;
//! a dead core thread is visible, not silent.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::sim::{Ride, Snapshot};

pub enum Command {
    Riding(bool),
    Ask(String),
    Panic,
    Stop,
}

#[derive(Default)]
struct Shared {
    snapshot: Mutex<Option<Arc<Snapshot>>>,
    sequence: AtomicU64,
    words: Mutex<VecDeque<String>>,
    chat_busy: AtomicBool,
}

pub struct Core {
    shared: Arc<Shared>,
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Core {
    pub fn start() -> Self {
        let shared = Arc::new(Shared::default());
        let (commands, inbox) = channel();
        let worker = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("coach-core".into())
            .spawn(move || run(&worker, &inbox))
            .ok();
        Self {
            shared,
            commands,
            thread,
        }
    }

    pub fn latest(&self) -> (u64, Option<Arc<Snapshot>>) {
        let sequence = self.shared.sequence.load(Ordering::Acquire);
        (sequence, lock(&self.shared.snapshot).clone())
    }

    pub fn send(&self, command: Command) {
        // A closed channel means the thread died; `alive` says so.
        let _ = self.commands.send(command);
    }

    pub fn take_words(&self) -> Vec<String> {
        lock(&self.shared.words).drain(..).collect()
    }

    pub fn chat_busy(&self) -> bool {
        self.shared.chat_busy.load(Ordering::Acquire)
    }

    pub fn alive(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

const RIDE_TICK: Duration = Duration::from_millis(125);
const WORD_TICK: Duration = Duration::from_millis(45);

const ANSWER: &str = "Monday's **3 × 10** went as planned and your heart rate stayed steady across the efforts, so the next step is a little longer rather than harder.\n\nHere is what I would change:\n\n- **Friday:** sweet spot 3 × 12 min at 167–175 W\n- **Saturday:** rest, or 45 min very easy\n- **Sunday:** long ride, 2 h 30 in Zone 2\n\nIf the last effort feels much harder than the first, stop the set there and tell me. **Nothing changes** in your calendar until you apply it.\n\n";

fn run(shared: &Shared, inbox: &Receiver<Command>) {
    let mut ride = match Ride::new() {
        Ok(ride) => ride,
        Err(error) => {
            eprintln!("coach-core: {error}");
            return;
        }
    };
    let publish = |ride: &Ride| {
        let snapshot = Arc::new(ride.snapshot());
        *lock(&shared.snapshot) = Some(snapshot);
        shared.sequence.fetch_add(1, Ordering::Release);
    };
    publish(&ride);
    let mut riding = false;
    let mut answer: VecDeque<String> = VecDeque::new();
    let mut ridden = Instant::now();
    let mut spoken = Instant::now();
    loop {
        // Sleep until there is something to do: an idle core costs nothing.
        let wait = if !answer.is_empty() {
            WORD_TICK.saturating_sub(spoken.elapsed())
        } else if riding {
            RIDE_TICK.saturating_sub(ridden.elapsed())
        } else {
            Duration::from_secs(3600)
        };
        match inbox.recv_timeout(wait) {
            Ok(Command::Riding(on)) => {
                riding = on;
                ridden = Instant::now();
            }
            Ok(Command::Ask(_question)) => {
                answer = ANSWER.split_inclusive(' ').map(str::to_owned).collect();
                shared.chat_busy.store(true, Ordering::Release);
                // A thinking pause, as a real model has.
                spoken = Instant::now();
            }
            Ok(Command::Panic) => panic!("deliberate panic on the core thread"),
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if riding && ridden.elapsed() >= RIDE_TICK {
            ride.advance(ridden.elapsed());
            ridden = Instant::now();
            publish(&ride);
        }
        if !answer.is_empty() && spoken.elapsed() >= WORD_TICK {
            if let Some(word) = answer.pop_front() {
                lock(&shared.words).push_back(word);
            }
            spoken = Instant::now();
            if answer.is_empty() {
                shared.chat_busy.store(false, Ordering::Release);
            }
        }
    }
}
