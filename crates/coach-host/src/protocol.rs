//! What the host and its clients say to each other: one JSON object on each line,
//! in both directions. `docs/protocol.md` describes it for whoever writes a client.
//!
//! States, commands, answers and failures are those of
//! [`coach_app_core::wire`] and [`coach_app_core::command`].

use std::path::PathBuf;
use std::time::Duration;

use coach_app_core::command::{Answer, Failure};
use coach_app_core::wire::{Area, Snapshot};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the protocol, states and commands included. It goes up when a
/// client made for the version before would misunderstand something; what is only
/// added does not count.
pub const PROTOCOL: u32 = 1;

/// Each side says something at least this often, [`ToHost::Alive`] or
/// [`FromHost::Alive`] if there is nothing else.
pub const HEARTBEAT: Duration = Duration::from_secs(3);
/// A host that has said nothing for so long is taken for gone.
pub const HOST_SILENCE: Duration = Duration::from_secs(15);
/// The same for a client. It is long because an interface that loads a world may
/// not get round to its socket for half a minute.
pub const CLIENT_SILENCE: Duration = Duration::from_secs(60);
/// The longest line a client may send, in bytes.
pub const LONGEST_REQUEST: usize = 4 << 20;
/// How many commands of one client are carried out at once. The next is read when
/// the client has taken an answer.
pub const COMMANDS_AT_ONCE: usize = 64;

/// What a client says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToHost {
    /// The first message, once.
    Hello(Hello),
    /// What the client wants to see from now on, instead of what it did before. The
    /// present states are sent, then each change.
    Subscribe {
        /// The areas; every one if it is not there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        areas: Option<Vec<Area>>,
        /// The services whose events it wants.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        services: Vec<String>,
    },
    /// Something to do. Exactly one [`FromHost::Answer`] or [`FromHost::Failure`]
    /// with the same number comes back.
    Command {
        /// The client's number for it.
        id: u64,
        /// A [`Command`](coach_app_core::command::Command). Read on its own, so that a
        /// mistake in it fails this command and nothing else.
        command: Value,
    },
    /// Something said to a [service](crate::service). It has no answer of its own.
    Tell {
        /// Which.
        service: String,
        /// What, as that service defines it.
        message: Value,
    },
    /// Have a [service](crate::service) that failed started now. What comes of it
    /// shows in the area `system`. One that runs is left alone.
    Restart {
        /// Which.
        service: String,
    },
    /// The client is still there.
    Alive,
}

/// How a client introduces itself. `protocol` keeps its place and meaning in every
/// version to come: it is read before anything else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// The version it speaks.
    pub protocol: u32,
    /// The secret from the [address file](crate::place::HostAddress).
    pub secret: String,
    /// What it is, for the log.
    pub client: String,
}

/// What the host says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromHost {
    /// The client is let in.
    Welcome(Welcome),
    /// It is not, and the connection ends.
    Refused(Refused),
    /// The areas that have changed, each as it is now. They belong together: take
    /// all of them in before acting on one.
    States(Vec<Snapshot>),
    /// The command was carried out. The states sent before this show its effect.
    Answer {
        /// The client's number for the command.
        id: u64,
        /// What it gave.
        answer: Answer,
    },
    /// The command was not carried out.
    Failure {
        /// The client's number for the command.
        id: u64,
        /// Why not.
        failure: Failure,
    },
    /// Something a service tells. Each is sent, in order.
    Event {
        /// Which service.
        service: String,
        /// What, as that service defines it.
        event: Value,
    },
    /// The client was too slow, and events of the services it asked for are lost to it.
    Missed {
        /// How many of all services.
        events: u64,
    },
    /// A line that is no message; it is passed over. A defect of the client.
    NotUnderstood {
        /// What is wrong with it.
        message: String,
    },
    /// The host is still there.
    Alive,
    /// The host ends, in good order. The connection ends too.
    Bye {
        /// Why.
        reason: Farewell,
    },
}

/// The answer to a good [`Hello`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// The version the host speaks.
    pub protocol: u32,
    /// Names this run of the host. Revisions count anew in another one.
    pub run: String,
    /// The version of the program.
    pub host_version: String,
    /// Which build of it, see [`BUILD`](crate::BUILD). `coach-host launch` gives the
    /// interface the name of its own in `COACH_BUILD`: if this is another, the host was
    /// there before, and stays for the ride that is on.
    #[serde(default)]
    pub build: String,
    /// Where the data is kept.
    pub data_directory: PathBuf,
    /// Whether the devices are simulated.
    pub is_simulated: bool,
    /// Every area there is.
    pub areas: Vec<Area>,
    /// The services that run.
    pub services: Vec<String>,
}

/// Why a client is not let in. `message` keeps its place in every version to come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// What kind of refusal it is.
    pub reason: Refusal,
    /// It in a sentence.
    pub message: String,
    /// The version the host speaks.
    pub protocol: u32,
}

/// The kinds of refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// Client and host speak different versions.
    Version,
    /// The secret is not that of this run.
    Secret,
    /// It did not begin with a hello, or not in time.
    NoHello,
}

/// Why a host ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Farewell {
    /// Nobody was there, and no ride was on.
    Idle,
    /// It was asked to, by a signal.
    Stopped,
    /// A defect. The ride was ended and saved all the same.
    Defect,
}
