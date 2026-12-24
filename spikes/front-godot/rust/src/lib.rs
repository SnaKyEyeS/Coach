//! Spike: the Rust side of a Godot front end. `boundary` is engine-free,
//! `CoachApp` is the only thing Godot sees.

mod boundary;
mod calendar;
mod sim;

use godot::prelude::*;

use boundary::{Command, Core};

struct Extension;

#[gdextension]
unsafe impl ExtensionLibrary for Extension {}

/// The application object. Every method returns at once: it reads the latest
/// published value or queues a command.
#[derive(GodotClass)]
#[class(base=RefCounted)]
struct CoachApp {
    core: Core,
    seen: u64,
}

#[godot_api]
impl IRefCounted for CoachApp {
    fn init(_base: Base<RefCounted>) -> Self {
        Self {
            core: Core::start(),
            seen: 0,
        }
    }
}

#[godot_api]
impl CoachApp {
    /// The newest ride snapshot, or an empty dictionary if nothing is new.
    #[func]
    fn poll(&mut self) -> VarDictionary {
        let (sequence, snapshot) = self.core.latest();
        if sequence == self.seen {
            return VarDictionary::new();
        }
        self.seen = sequence;
        snapshot.map_or_else(VarDictionary::new, |s| s.to_dictionary())
    }

    /// Workout bars and zone bounds: fixed for the ride.
    #[func]
    fn workout(&self) -> VarDictionary {
        sim::workout_dictionary()
    }

    #[func]
    fn calendar(&self) -> VarArray {
        calendar::entries()
    }

    #[func]
    fn set_riding(&self, riding: bool) {
        self.core.send(Command::Riding(riding));
    }

    #[func]
    fn ask(&self, question: GString) {
        self.core.send(Command::Ask(question.to_string()));
    }

    /// Words of the coach's answer that arrived since the last call.
    #[func]
    fn chat_words(&self) -> PackedStringArray {
        self.core.take_words().iter().map(GString::from).collect()
    }

    #[func]
    fn chat_busy(&self) -> bool {
        self.core.chat_busy()
    }

    /// Spike probe: a panic on the engine's thread, inside an engine call.
    #[func]
    fn panic_in_call(&self) -> i64 {
        panic!("deliberate panic inside a #[func]")
    }

    /// Spike probe: a panic on the core's thread.
    #[func]
    fn panic_in_core(&self) {
        self.core.send(Command::Panic);
    }

    /// Whether the core thread is still running.
    #[func]
    fn core_alive(&self) -> bool {
        self.core.alive()
    }
}
