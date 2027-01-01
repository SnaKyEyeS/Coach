//! Recording a ride: the journal that is the master record of it, the summary
//! derived from the journal, and the FIT file made from it.
//!
//! ```text
//! session ──entries──▶ JournalWriter ──▶ rides/<start>/journal.jsonl
//!                                              │
//!                                  JournalReader → Ride ──▶ RideSummary
//!                                                      └──▶ fit::encode ──▶ ride.fit
//! ```
//!
//! Everything is derived from the journal alone, so a summary or a FIT file made
//! after a crash is the one that would have been made at the end of the ride.
//! Only [`store`], [`recover`] and [`flywheel`] touch the file system; the rest works on
//! [`std::io::Read`] and [`std::io::Write`].
//!
//! # The journal format
//!
//! Text, one JSON object per line. The first line is the [`journal::Header`],
//! marked by `"format":"coach-journal"` and a `version`. Every further line is
//! an [`journal::Entry`]: `t`, the session time in milliseconds, `k`, the kind,
//! and the fields of that kind:
//!
//! ```text
//! {"format":"coach-journal","version":1,"app_version":"0.1.0","started_at":"2026-12-22T17:00:00Z","origin_ms":0,"athlete":{"ftp_w":190,"weight_kg":60.0},"devices":[…]}
//! {"t":0,"k":"start"}
//! {"t":0,"k":"step_started","step":0}
//! {"t":0,"k":"target","mode":"erg","watts":86}
//! {"t":1000,"k":"power","src":1,"w":84}
//! {"t":1000,"k":"rr","src":3,"ms":[612.3,608.4]}
//! ```
//!
//! | `k` | Fields | Meaning |
//! |---|---|---|
//! | `power`, `cadence`, `heart_rate`, `speed`, `temperature` | `src`, `w` / `rpm` / `bpm` / `mps` / `c` | A sample of one device. The `speed` of a trainer is that of its flywheel, not of the ride |
//! | `balance` | `src`, `percent`, `leg` (`left`, `right`, `unknown`) | Left/right split |
//! | `rr` | `src`, `ms` (array, oldest first) | Beat-to-beat intervals |
//! | `start`, `resume` | | Timer runs |
//! | `pause` | `reason` (`user`, `auto`) | Timer stops |
//! | `step_started` | `step` | A workout step begins |
//! | `lap` | `index`, `step`, `timer_ms`, `elapsed_ms`, `end` | A lap ends |
//! | `intensity` | `percent` | Intensity adjustment changed |
//! | `step_extended` | `ms` | The step was made longer |
//! | `finished` | `reason` (`completed`, `stopped`, `recovered`) | The ride is over |
//! | `target` | `mode` (`erg`, `slope`, `level`, `free_ride`, `none`), `watts` / `percent` | The target from this moment |
//! | `command` | `cmd` (`target_power`, `gradient`, `level`, `erg_off`), `watts` / `percent`, and `rolling`, `wind` with a gradient | Sent to the trainer |
//! | `answer` | as `command`, `result` (`done`, `kept`, `failed`), `how`, `error`, `count` | What became of a command; none if a later one overtook it |
//! | `control` | `src`, `state` (`lost`, `restored`, `released`, `not_restored`), `detail` | Control lost or put back without a command |
//! | `controller` | `state` (`coach_core::control::MatchState::name`), `target`, `commanded`, averages of the last comparison, `gain`, `offset_w`, `uncertainty_w`, `response_ms`, `correction`, `easing` | Power matching, once a second while it is on |
//! | `diagnostic` | `message` | Anything worth knowing later |
//! | `device` | `source`, `id`, `name`, `capabilities`, `roles` | A device joined or changed (does not change the reference once there is one) |
//! | `reference` | `src`, `reason` (`user`, `fallback`, `restored`) | Another device is the power reference |
//! | `link` | `src`, `state`, `capability` | Device connected, lost, stale, resumed |
//! | `position` | `distance_m`, `altitude_m`, `gradient_pct`, `lat`, `lon`, `speed_mps` | Where on the course |
//! | `travel` | `distance_m`, `speed_mps` | Simulated speed and distance without a course |
//! | `suspended` | `ms` | The computer slept for so long; session time goes on |
//! | `marker` | `text` | A note |
//! | `gear` | `front`, `rear`, `mode` (`manual`, `synchro`), `reason` (`start`, `rider`, `mode`) | The virtual gear from this moment |
//! | `gear_trim` | `expected_w`, `measured_w`, `trim`, `applied`, `development_m` | The trainer against the road of the gear, every 5 s of steady riding |
//! | `flywheel` | `src`, `meter`, `at_most_kg` | The most that the trainer's flywheel can weigh, by how its wheel answered the power of `meter`, with virtual gears. Written when it is less than before. The next rides begin with it ([`flywheel`]) |
//! | `race_power` | `from_ms`, `w` | The race is ridden at this power from this riding time on, until the next one |
//! | `race_event` | `time_s`, `place_m`, `rider`, `event` (`attack`, `away`, `caught`, `dropped`, `back`, `finished`), `rank` | Something happened in the race |
//! | `race_place` | `is_neutral` (only while the field rolls out before the race), `rank`, `shelter`, `stance` (`free`, `holding`, `passing`, `falling_back`), `wheel`, `gap_m`, `pushed_j`, `braked_j` | The rider among the others, once a second, and the help he has had to hold a wheel since the start |
//! | `race_result` | `riders`: `rider`, `rank`, `time_s`, `place_m` of each | How the race stood when the ride was ended |
//! | `matching` | `on` | The rider turned power matching on or off |
//!
//! ## Rules
//!
//! - A ride that was interrupted may be carried on in the same journal
//!   ([`store::RideDir::reopen`]). The interruption is then a `pause` at the time
//!   of the last entry before it; session time goes on with the time of day.
//!   Devices keep their number; new ones come as `device` entries.
//! - Entries are written in the order the session processed them; that order is
//!   the truth, `t` may go back by a little (an engine boundary found by a late
//!   tick). Time never runs backwards in a replay.
//! - A reader skips and counts what it cannot use: a kind it does not know (a
//!   newer writer), a broken line, a last line torn by a crash. New fields in
//!   an existing kind are ignored. A change that old readers must not ignore
//!   raises the version.
//! - `controller` entries changed meaning on 2026-12-23 without a new version,
//!   as no ride had been matched before: with `command_average`, `gain` and
//!   `offset_w` are the reference against the command; without it, against what
//!   the trainer reported. `offset`, `flat_readings` and `trainer_measures` are
//!   no longer written, and ignored when read.
//! - Any line may be missing: a write that fails is not made up for, only counted
//!   in a `diagnostic`. A ride whose `start` is not there is still a ride: the
//!   replay concludes when it began. Nobody deletes a journal with samples of
//!   somebody riding in it but the rider ([`recover`]).
//! - `athlete.ftp_w` is absent if the rider had none when the ride began. Such a ride
//!   has no zones, no intensity and no load, also after he has set one.
//! - A ride with a `race` in the header is a race against simulated riders. It is made again
//!   from the header, the course and the `race_power` entries; everything else that is said
//!   of it only tells what came of it. `position` has the distance that the rider has ridden;
//!   his place on the course is that and the header's `start_m`. A rider is a number: 0 the
//!   person, 1 the first of `bots`.
//! - Values are never `null` or non-finite where a number is expected.

pub mod fit;
pub mod flywheel;
pub mod journal;
pub mod recover;
mod replay;
pub mod store;
mod summary;

pub use replay::{
    HOLD_SECONDS, LONGEST_GAP, LapSpan, PERSON, Position, Replay, ReplayError, RiddenRace, Ride,
    SHORTEST_RIDE, SIGNS_OF_RIDING, Second, TimerChange,
};
pub use summary::{LapSummary, RideSummary, summarise};

/// Why the disk did not do as asked, in words for the rider, as the end of a sentence.
#[must_use]
pub fn disk_in_plain_words(error: &std::io::Error) -> &'static str {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::NotFound => "it is not there",
        ErrorKind::PermissionDenied => "it may not be opened",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::ReadOnlyFilesystem => "the disk cannot be written to",
        _ => "the disk did not do as asked",
    }
}
