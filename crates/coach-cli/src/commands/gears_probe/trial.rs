//! The steps of the trial (section C of the protocol's note), one for each key press, and the
//! way out.
//!
//! Three things hold wherever it goes. Nothing is written to the vendor's service before the
//! person has confirmed the first step. A gear harder than the neutral one is written only
//! after an easier one was seen to change the measured power, and then in tenths of neutral.
//! And whatever ends it, a gear no harder than the present one and than neutral (or, if that
//! was the load, the one before it) and a level road are told and the trainer is released.

use std::collections::VecDeque;
use std::time::Duration;

use coach_core::codec::cadence::CadenceTracker;
use coach_core::codec::cycling_power::CyclingPowerMeasurement;
use coach_core::codec::ftms::{ControlPointCommand, IndoorBikeData, SimulationParameters};
use coach_core::units::Instant as CoreInstant;
use coach_devices::control::TrainerControl;
use coach_devices::zwift::trainer::{
    Command, Incline, Info, Masses, Message, Ratio, Road, estimated_power,
};
use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior, sleep_until};

use super::Variation;
use super::bench::{Bench, Stream};
use super::judge::{CADENCE, Guard, Setting, Verdict, Window, judge};
use super::log::{Log, POWER_METER, TRAINER, kept};
use crate::commands::guarded;

/// What the person does, whatever the program still manages. Said first at every failure.
const LET_GO: &str = "STOP PEDALLING, then pull the trainer's plug (unplug it).";
/// How long a gear waits for the power and the cadence to be heard again, in seconds.
const WAIT_TO_SEE: u64 = 15;
/// And a step for the legs to get up to speed.
const WAIT_TO_START: u64 = 40;
/// A steeper road comes in pieces of so many percent.
const SLOPE_STEP: f64 = 0.25;
/// The whole way out takes no longer: a second Ctrl-C is ignored for 180 s.
const WAY_OUT: Duration = Duration::from_secs(150);

const ENTER: &str = "Press Enter to go on, or type q and Enter to leave.";

/// Why the trial ends before its end.
#[derive(Debug)]
pub(super) enum Stop {
    /// A stop rule.
    Rule(String),
    /// The person asked for it at a prompt.
    Left,
    /// Ctrl-C, or the terminal closed.
    Interrupted,
    /// Something went wrong.
    Failed(String),
}

/// What a trial is run with.
pub(super) struct Options {
    pub(super) variation: Option<Variation>,
    pub(super) incline_check: bool,
    /// Chainring and sprocket, for a trainer that does not say its gear.
    pub(super) teeth: Option<(u16, u16)>,
    pub(super) masses: Masses,
    /// Keys pressed while a step ran are forgotten: at a terminal they are no answer.
    pub(super) forget_typeahead: bool,
}

/// What the person sees and says.
pub(super) struct Person {
    pub(super) say: Box<dyn FnMut(&str)>,
    pub(super) keys: mpsc::UnboundedReceiver<String>,
    pub(super) stop: watch::Receiver<bool>,
}

#[derive(Default)]
struct Heard {
    /// The measured power and cadence by which all is judged, with their times.
    power: Vec<(Instant, f64)>,
    cadence: Vec<(Instant, f64)>,
    meter_has_cadence: bool,
    hello: bool,
    /// Field 6 of the riding data.
    field_6: Option<u64>,
    /// The last answer about the stored ratio.
    ratio: Option<Option<u64>>,
    /// Opcodes that are not known and were told once.
    unknown: Vec<u8>,
}

enum Waited {
    Time,
    Key(String),
}

/// Whether he wants to leave: typed in haste it is also "qq".
fn is_leave(line: &str) -> bool {
    line.trim_start().starts_with(['q', 'Q'])
}

pub(super) struct Trial {
    bench: Bench,
    log: Log,
    person: Person,
    options: Options,
    incoming: mpsc::UnboundedReceiver<(Stream, Vec<u8>)>,
    started: Instant,
    heard: Heard,
    meter_cadence: CadenceTracker,
    guard: Guard,
    neutral: Option<Ratio>,
    /// The bicycle's own gear, which may be harder than any that is written.
    own_gear: f64,
    /// The gear that was last read back: what the trainer is known to have.
    gear_read: Option<Ratio>,
    /// The gear before the present one, if the power was right in it.
    kept: Option<Ratio>,
    /// An easier gear was seen to change the power: only then may a harder one be written.
    easier_followed: bool,
    /// What was last written to the vendor's service.
    ratio_told: Option<Ratio>,
    road_told: Road,
    has_written: bool,
    has_written_ratio: bool,
    has_written_road: bool,
    /// The variation with the road told again every second is under way.
    repeats_road: bool,
    hello_tail: bool,
    /// On the way out the rules are off: nothing may stop it.
    is_leaving: bool,
    /// The trainer is being switched off and on: that it is gone is no fault.
    is_apart: bool,
    /// The brake was too much in no harder a gear than neutral: then this gear is no way out.
    is_too_much: bool,
    /// It could not be connected again, which is not tried once more for each order.
    is_gone: bool,
    /// Lines typed while a step ran.
    typed: VecDeque<String>,
}

impl Trial {
    pub(super) fn new(
        bench: Bench,
        incoming: mpsc::UnboundedReceiver<(Stream, Vec<u8>)>,
        log: Log,
        person: Person,
        options: Options,
    ) -> Self {
        let guard = Guard::new(options.masses.total());
        Self {
            bench,
            log,
            person,
            options,
            incoming,
            started: Instant::now(),
            heard: Heard::default(),
            meter_cadence: CadenceTracker::default(),
            guard,
            neutral: None,
            own_gear: 0.0,
            gear_read: None,
            kept: None,
            easier_followed: false,
            ratio_told: None,
            road_told: Road::LEVEL,
            has_written: false,
            has_written_ratio: false,
            has_written_road: false,
            repeats_road: false,
            hello_tail: false,
            is_leaving: false,
            is_apart: false,
            is_too_much: false,
            is_gone: false,
            typed: VecDeque::new(),
        }
    }

    fn say(&mut self, line: impl AsRef<str>) {
        (self.person.say)(line.as_ref());
    }

    fn since(&self) -> Duration {
        self.started.elapsed()
    }

    /// Runs the trial, and leaves as it must whatever happens.
    pub(super) async fn run(mut self) -> Result<(), String> {
        let outcome = match guarded(self.steps()).await {
            Ok(outcome) => outcome,
            Err(error) => Err(Stop::Failed(error.to_string())),
        };
        let result = match outcome {
            Ok(()) => Ok(()),
            Err(stop) => match guarded(self.abort(stop)).await {
                Ok(result) => result,
                Err(error) => {
                    // Once more, and whatever comes of it the person knows what to do.
                    let is_told = guarded(self.leave()).await.unwrap_or(false);
                    let after = if is_told {
                        "The second try told all of the way out."
                    } else {
                        "THE TRAINER COULD NOT BE TOLD ALL OF THE WAY OUT."
                    };
                    let what = format!("{LET_GO} Stopped: {error}. {after}");
                    self.say(&what);
                    Err(what)
                }
            },
        };
        self.log.entry("end", json!({"ok": result.is_ok()}));
        self.bench.disconnect().await;
        self.log.drain();
        if self.log.has_failed && result.is_ok() {
            return Err("the log could not be written".to_owned());
        }
        result
    }

    async fn abort(&mut self, stop: Stop) -> Result<(), String> {
        let what = match &stop {
            Stop::Rule(rule) => format!("Stopped: {rule}."),
            Stop::Left => "Left at your word.".to_owned(),
            Stop::Interrupted => "Stopped: you asked for it.".to_owned(),
            Stop::Failed(error) => format!("Stopped: {error}."),
        };
        self.log.entry("stop", json!({"why": what}));
        if self.has_written_ratio || (self.has_written && !matches!(stop, Stop::Left)) {
            self.say(LET_GO);
        }
        self.say(&what);
        let is_told = tokio::time::timeout(WAY_OUT, self.leave()).await;
        let is_told = is_told.unwrap_or(false);
        let after = match (self.has_written, is_told) {
            (false, _) => "Nothing had been written to the trainer.".to_owned(),
            (true, true) => {
                let gear = self.way_out_gear().map_or(0.0, Ratio::value);
                format!(
                    "The trainer was left with the gear ratio {gear:.2}, a level road and its \
                     release. If the load \
                     stays, unplug the trainer: that is the last resort. Switch it off and on \
                     before the next ride."
                )
            }
            (true, false) => {
                "THE TRAINER COULD NOT BE TOLD ALL OF THE WAY OUT. Stop pedalling and unplug \
                 the trainer."
                    .to_owned()
            }
        };
        self.say(&after);
        match stop {
            Stop::Left => Ok(()),
            _ if self.has_written => Err(format!("{LET_GO} {what} {after}")),
            _ => Err(format!("{what} {after}")),
        }
    }

    // What is heard.

    fn take(&mut self, stream: Stream, data: &[u8]) -> Result<(), Stop> {
        let result = self.decode(stream, data);
        if self.is_leaving { Ok(()) } else { result }
    }

    fn decode(&mut self, stream: Stream, data: &[u8]) -> Result<(), Stop> {
        let broken = |what: &str, error: coach_core::codec::CodecError| {
            Stop::Rule(format!("a message did not decode ({what}: {error})"))
        };
        match stream {
            Stream::Vendor => {
                let message = Message::parse(data).map_err(|e| broken("the trainer's own", e))?;
                self.vendor(data, message)
            }
            Stream::Bike => {
                let bike = IndoorBikeData::parse(data).map_err(|e| broken("bike data", e))?;
                let power = bike.instantaneous_power.map(f64::from);
                let cadence = bike.instantaneous_cadence.map(|c| f64::from(c) / 2.0);
                let speed = bike.instantaneous_speed.map(|s| f64::from(s) / 100.0);
                self.log.entry(
                    "sample",
                    json!({"device": TRAINER, "source": "bike-data", "power": power,
                           "cadence": cadence, "speed_kmh": speed}),
                );
                self.trainers_own(power, cadence)
            }
            Stream::TrainerPower => {
                let measured = CyclingPowerMeasurement::parse(data)
                    .map_err(|e| broken("the trainer's power", e))?;
                let power = f64::from(measured.instantaneous_power);
                self.log.entry(
                    "sample",
                    json!({"device": TRAINER, "source": "cycling-power", "power": power}),
                );
                self.trainers_own(Some(power), None)
            }
            Stream::Meter => {
                let measured = CyclingPowerMeasurement::parse(data)
                    .map_err(|e| broken("the power meter", e))?;
                let power = f64::from(measured.instantaneous_power);
                let now = CoreInstant(u64::try_from(self.since().as_millis()).unwrap_or(u64::MAX));
                let cadence = measured
                    .crank
                    .and_then(|crank| self.meter_cadence.update(crank, now))
                    .map(|rpm| f64::from(rpm.0));
                let wheel = measured.wheel.map(|w| w.cumulative_revolutions);
                self.log.entry(
                    "sample",
                    json!({"device": POWER_METER, "power": power, "cadence": cadence,
                           "wheel_revolutions": wheel}),
                );
                if let Some(rpm) = cadence {
                    self.heard.meter_has_cadence = true;
                    self.cadence(rpm)?;
                }
                self.power(power)
            }
        }
    }

    fn trainers_own(&mut self, power: Option<f64>, cadence: Option<f64>) -> Result<(), Stop> {
        if let Some(rpm) = cadence
            && !self.heard.meter_has_cadence
        {
            self.cadence(rpm)?;
        }
        match power {
            Some(watts) if !self.bench.has_meter() => self.power(watts),
            _ => Ok(()),
        }
    }

    fn power(&mut self, watts: f64) -> Result<(), Stop> {
        self.heard.power.push((Instant::now(), watts));
        let now = self.since();
        self.guard.power(watts, now).map_err(|rule| {
            self.is_too_much |= self.road_told == Road::LEVEL
                && self.ratio_told <= self.neutral
                && self.guard.is_more_than_neutral(watts);
            Stop::Rule(rule)
        })
    }

    fn cadence(&mut self, rpm: f64) -> Result<(), Stop> {
        self.heard.cadence.push((Instant::now(), rpm));
        self.guard.cadence(rpm).map_err(Stop::Rule)
    }

    fn vendor(&mut self, data: &[u8], message: Message) -> Result<(), Stop> {
        let entry = match &message {
            Message::Hello(tail) => {
                self.heard.hello = true;
                json!({"name": "hello", "tail": tail})
            }
            Message::Riding(riding) => {
                if let Some(field) = riding.field(6) {
                    self.heard.field_6 = Some(field);
                }
                json!({"name": "riding", "power": riding.power, "cadence": riding.cadence,
                       "speed": riding.speed, "heart_rate": riding.heart_rate,
                       "other": riding.other})
            }
            Message::Answer(answer) => {
                if answer.id == Info::Ratio.id() {
                    self.heard.ratio = Some(answer.ratio);
                }
                json!({"name": "answer", "id": answer.id, "ratio": answer.ratio})
            }
            Message::Log(_) => {
                let (data, _) = kept(data);
                let text = match Message::parse(&data) {
                    Ok(Message::Log(text)) => text,
                    _ => String::new(),
                };
                self.say(format!("  the trainer's log: {text}"));
                json!({"name": "log", "text": text})
            }
            Message::WriteAnswer(bytes) => json!({"name": "write-answer", "bytes": bytes}),
            Message::Unknown(bytes) => json!({"name": "unknown", "bytes": kept(bytes).0}),
        };
        self.log.entry("message", entry);
        match message {
            Message::Riding(riding) => {
                let number = |value: Option<u64>| value.map(|v| v as f64);
                self.trainers_own(number(riding.power), number(riding.cadence))
            }
            Message::Unknown(bytes) => {
                let opcode = bytes.first().copied().unwrap_or_default();
                // One that it sends all along says nothing of the gear.
                if self.guard.is_off_neutral() && !self.heard.unknown.contains(&opcode) {
                    return Err(Stop::Rule(format!(
                        "a message did not decode (the trainer sent one of an unknown kind, \
                         {opcode:#04x})"
                    )));
                }
                if !self.heard.unknown.contains(&opcode) {
                    self.heard.unknown.push(opcode);
                    self.say(format!(
                        "  a message of an unknown kind, {opcode:#04x} (kept)"
                    ));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn watch_over(&mut self) -> Result<(), Stop> {
        self.log.drain();
        if self.is_leaving || self.is_apart {
            return Ok(());
        }
        if self.log.has_failed {
            return Err(Stop::Failed("the log cannot be written".to_owned()));
        }
        if !self.bench.trainer_is_up() {
            return Err(Stop::Rule("the link to the trainer was lost".to_owned()));
        }
        if self.bench.meter_is_lost() {
            return Err(Stop::Rule(
                "the link to the power meter was lost".to_owned(),
            ));
        }
        self.guard.silence(self.since()).map_err(Stop::Rule)
    }

    /// Listens until the deadline or, without one, until a key.
    async fn wait(&mut self, deadline: Option<Instant>) -> Result<Waited, Stop> {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut road_again = Instant::now() + Duration::from_secs(1);
        let mut stop = self.person.stop.clone();
        loop {
            let at = deadline.unwrap_or_else(Instant::now);
            tokio::select! {
                biased;
                Ok(_) = stop.wait_for(|&s| s), if !self.is_leaving => {
                    return Err(Stop::Interrupted);
                }
                Some((stream, data)) = self.incoming.recv() => self.take(stream, &data)?,
                _ = tick.tick() => {
                    self.watch_over()?;
                    if self.repeats_road && !self.is_leaving && Instant::now() >= road_again {
                        road_again += Duration::from_secs(1);
                        self.send(Command::Road(self.road_told)).await?;
                    }
                }
                line = self.person.keys.recv(),
                    if !self.is_leaving && (deadline.is_none() || !self.person.keys.is_closed()) =>
                {
                    match (line, deadline) {
                        (line, None) => return line.map(Waited::Key).ok_or(Stop::Left),
                        (Some(line), _) if is_leave(&line) => {
                            return Err(Stop::Left);
                        }
                        (Some(line), _) => self.typed.push_back(line),
                        (None, _) => {}
                    }
                }
                () = sleep_until(at), if deadline.is_some() => return Ok(Waited::Time),
            }
        }
    }

    async fn pause(&mut self, seconds: u64) -> Result<(), Stop> {
        let end = Instant::now() + Duration::from_secs(seconds);
        self.wait(Some(end)).await.map(|_| ())
    }

    /// Lets time pass, and shows what is measured every two seconds.
    async fn ride(&mut self, seconds: u64) -> Result<(Instant, Instant), Stop> {
        let from = Instant::now();
        let end = from + Duration::from_secs(seconds);
        while Instant::now() < end {
            let next = end.min(Instant::now() + Duration::from_secs(2));
            self.wait(Some(next)).await?;
            let last = |values: &[(Instant, f64)]| {
                values.last().map_or("-".into(), |v| format!("{:.0}", v.1))
            };
            let line = format!(
                "    {} W, {} rpm",
                last(&self.heard.power),
                last(&self.heard.cadence)
            );
            self.say(line);
        }
        Ok((from, Instant::now()))
    }

    /// What was measured between two times, leaving out the first seconds, in which the
    /// trainer and the legs still settle.
    fn window(&self, (from, to): (Instant, Instant), settle: u64) -> Window {
        let from = from + Duration::from_secs(settle);
        let within = |values: &[(Instant, f64)]| {
            let inside = values.iter().filter(|(at, _)| *at >= from && *at <= to);
            inside.map(|v| v.1).collect()
        };
        Window {
            power: within(&self.heard.power),
            cadence: within(&self.heard.cadence),
        }
    }

    /// Waits for the person to answer.
    async fn answer(&mut self, prompt: &str) -> Result<String, Stop> {
        self.say(prompt);
        if self.options.forget_typeahead {
            while self.person.keys.try_recv().is_ok() {}
            self.typed.clear();
        }
        let answer = match self.typed.pop_front() {
            Some(line) => Waited::Key(line),
            None => self.wait(None).await?,
        };
        match answer {
            Waited::Key(line) => {
                let line = line.trim().to_lowercase();
                self.log.entry("key", json!({"answer": line}));
                if is_leave(&line) {
                    return Err(Stop::Left);
                }
                Ok(line)
            }
            Waited::Time => Ok(String::new()),
        }
    }

    /// Waits for Enter, the one key that goes on.
    async fn go_on(&mut self, prompt: &str) -> Result<(), Stop> {
        while !self.answer(prompt).await?.is_empty() {}
        Ok(())
    }

    fn begin(&mut self, step: &str, what: &str) {
        self.log.entry("begin", json!({"step": step}));
        self.say(format!("\nStep {step}: {what}"));
    }

    fn end(&mut self, step: &str) {
        self.log.entry("done", json!({"step": step}));
    }

    // What is written.

    /// Writes to the vendor's service, after saying what and which bytes. The one way there.
    async fn send(&mut self, command: Command) -> Result<(), Stop> {
        if let Command::Gear {
            ratio: Some(ratio), ..
        } = command
        {
            let is_harder = self.neutral.is_some_and(|neutral| ratio > neutral);
            if is_harder && !self.easier_followed {
                return Err(Stop::Failed(
                    "a harder gear was about to be written before an easier one was seen to work"
                        .to_owned(),
                ));
            }
        }
        // After Ctrl-C only the way out is written.
        if !self.is_leaving && *self.person.stop.borrow() {
            return Err(Stop::Interrupted);
        }
        let bytes = command.encode();
        let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.say(format!(
            "  Writing to the trainer: {} [{}]",
            command.describe(),
            hex.join(" ")
        ));
        // Before the write: one that fails may still have arrived.
        self.has_written = true;
        let mut ratio_told = self.ratio_told;
        match command {
            Command::Gear {
                ratio: Some(ratio), ..
            } => {
                self.has_written_ratio = true;
                if !self.is_leaving && self.guard.has_baseline() && !self.guard.is_over() {
                    self.kept = self.ratio_told;
                }
                ratio_told = Some(ratio);
            }
            Command::Road(road) => {
                self.has_written_road = true;
                self.road_told = road;
            }
            _ => {}
        }
        self.ratio_told = ratio_told;
        if let Some(ratio) = ratio_told {
            let setting = Setting {
                ratio: ratio.value(),
                incline: self.road_told.incline.percent(),
            };
            let now = self.since();
            self.guard.set(setting, now);
        }
        let written = self.bench.write(&bytes).await;
        written.map_err(|error| {
            self.log.entry(
                "write-failed",
                json!({"what": command.describe(), "error": error}),
            );
            if self.bench.trainer_is_up() {
                Stop::Failed(error)
            } else {
                Stop::Rule("the link to the trainer was lost".to_owned())
            }
        })
    }

    /// A gear. To a harder one, neutral too, by no more than a tenth of neutral every three
    /// seconds, so that the rules can stop it on the way. Each of these writes is read back
    /// before the next, and the climb goes on from what the trainer is known to have: the
    /// writes need no response, and after lost ones the next would else be a jump. Each write
    /// waits for the power and the cadence to be heard. The way out does not climb.
    async fn gear(&mut self, ratio: Ratio, with_masses: bool) -> Result<(), Stop> {
        let (Some(told), Some(neutral), false) = (self.ratio_told, self.neutral, self.is_leaving)
        else {
            return self.gear_at_once(ratio, with_masses).await;
        };
        // The easier of what was told and what was read back: the trainer has no less.
        let mut at = self.gear_read.map_or(told, |read| read.min(told));
        if ratio <= at {
            return self.gear_at_once(ratio, with_masses).await;
        }
        let step = 0.1 * neutral.value();
        let mut misses = 0;
        while at < ratio {
            let next = if ratio.value() - at.value() <= step + 1e-4 {
                ratio
            } else {
                Ratio::clamped(at.value() + step).unwrap_or(ratio)
            };
            self.until_seen().await?;
            self.gear_at_once(next, with_masses).await?;
            if next < ratio {
                self.pause(3).await?;
            }
            let read = self.read_back().await?;
            if read == Some(next.wire().into()) {
                at = next;
                misses = 0;
                continue;
            }
            misses += 1;
            if misses == 3 {
                return Err(Stop::Rule(
                    "a gear was not read back, told three times".to_owned(),
                ));
            }
            self.say("  the gear was NOT read back: it is told again, from the one last read");
            // What it says it has, if it says.
            let read = read.and_then(|value| u32::try_from(value).ok());
            at = read.and_then(Ratio::from_wire).unwrap_or(at);
        }
        Ok(())
    }

    /// The way back to neutral at the end of a step: read back, and told again if it is not
    /// there. The writes need no response, so nothing else would tell that one was lost.
    async fn back_to_neutral(&mut self, with_masses: bool) -> Result<(), Stop> {
        let Some(neutral) = self.neutral else {
            return Err(Stop::Failed("there is no neutral gear yet".to_owned()));
        };
        self.gear(neutral, with_masses).await?;
        for attempt in 1..=3 {
            if self.read_back().await? == Some(neutral.wire().into()) {
                return Ok(());
            }
            if attempt < 3 {
                self.say("  the neutral gear was NOT read back: it is told again");
                self.gear(neutral, with_masses).await?;
            }
        }
        Err(Stop::Rule(
            "the neutral gear was not read back, told three times".to_owned(),
        ))
    }

    async fn gear_at_once(&mut self, ratio: Ratio, with_masses: bool) -> Result<(), Stop> {
        let masses = with_masses.then_some(self.options.masses);
        self.send(Command::Gear {
            ratio: Some(ratio),
            masses,
        })
        .await
    }

    /// Asks for the stored ratio and says what came back, if anything.
    async fn read_back(&mut self) -> Result<Option<u64>, Stop> {
        self.heard.ratio = None;
        self.send(Command::Request(Info::Ratio)).await?;
        for _ in 0..25 {
            if self.heard.ratio.is_some() {
                break;
            }
            let end = Instant::now() + Duration::from_millis(200);
            self.wait(Some(end)).await?;
        }
        let answer = self.heard.ratio.flatten();
        let read = answer.and_then(|value| u32::try_from(value).ok());
        self.gear_read = read.and_then(Ratio::from_wire).or(self.gear_read);
        match answer {
            Some(value) => self.say(format!(
                "  the trainer reads back {:.4} (that it has the number proves nothing)",
                value as f64 / 10_000.0
            )),
            None => self.say("  no ratio was read back"),
        }
        Ok(answer)
    }

    async fn hello(&mut self, with_tail: bool) -> Result<bool, Stop> {
        self.bench.open_session().await.map_err(Stop::Failed)?;
        self.heard.hello = false;
        self.send(Command::Hello { with_tail }).await?;
        for _ in 0..50 {
            if self.heard.hello {
                return Ok(true);
            }
            let end = Instant::now() + Duration::from_millis(200);
            self.wait(Some(end)).await?;
        }
        Ok(false)
    }

    /// A share of the neutral gear, within the limits.
    fn scaled(&mut self, factor: f64) -> Result<Ratio, Stop> {
        let neutral = self.neutral.map_or(f64::NAN, Ratio::value);
        let wanted = neutral * factor;
        let ratio = Ratio::clamped(wanted)
            .ok_or_else(|| Stop::Failed("there is no neutral gear yet".to_owned()))?;
        if (ratio.value() - wanted).abs() > 1e-4 {
            self.say(format!(
                "  {wanted:.3} is outside what this tool writes: {:.3} instead",
                ratio.value()
            ));
        }
        Ok(ratio)
    }

    /// How much more or less than neutral the model says this takes, at 60 rpm.
    fn expected(&mut self, ratio: Ratio, incline: f64) -> f64 {
        let neutral = self.guard.neutral_power(CADENCE);
        let step = estimated_power(ratio.value(), CADENCE, self.options.masses.total(), incline);
        self.say(format!(
            "  by this app's model, an approximation: about {neutral:.0} W at neutral and \
             {step:.0} W in this step, at 60 rpm"
        ));
        step / neutral - 1.0
    }

    fn verdict(
        &mut self,
        step: &str,
        windows: [&Window; 3],
        expected: f64,
        of_road: bool,
    ) -> Verdict {
        let [before, during, after] = windows;
        let judged = judge(before, during, after, expected, &|rpm| {
            self.guard.neutral_power(rpm)
        });
        let verdict = judged.verdict;
        let measured = format!(
            "measured: {:.0} W before, {:.0} W with it, {:.0} W after",
            before.power(),
            during.power(),
            after.power()
        );
        let times = judged.change.map(|(change, _)| change / expected);
        let words = match (verdict, of_road) {
            (Verdict::Followed, false) => "the power followed the gear".to_owned(),
            (Verdict::Followed, true) => match times {
                Some(times) if !(0.75..=1.33).contains(&times) => format!(
                    "the power followed the road, but {times:.1} times as much as the model says"
                ),
                _ => "the power followed the road".to_owned(),
            },
            (Verdict::Unchanged, false) => "the trainer took the ratio and nothing changed".into(),
            (Verdict::Unchanged, true) => "the trainer took the road and nothing changed".into(),
            (Verdict::CannotTell(why), _) => format!(
                "cannot tell (power too uneven: pedal evenly at about 60 rpm) - here: {why}"
            ),
        };
        self.say(format!("  {measured}"));
        if let Some((change, margin)) = judged.change {
            self.say(format!(
                "  at equal cadence: a change of {:+.0} % (+/- {:.0} %, about 2 standard \
                 errors), where the model says {:+.0} %: {:.1} times as much",
                100.0 * change,
                100.0 * margin,
                100.0 * expected,
                change / expected
            ));
        }
        self.say(format!("  Verdict of step {step}: {words}"));
        self.log.entry(
            "verdict",
            json!({"step": step, "verdict": words, "before_w": before.power(),
                   "during_w": during.power(), "after_w": after.power(),
                   "expected_change": expected,
                   "change": judged.change.map(|c| c.0),
                   "margin": judged.change.map(|c| c.1)}),
        );
        verdict
    }

    /// Why no gear may be written now: nobody would see what it does.
    fn is_blind(&self) -> Option<&'static str> {
        let recent = |values: &[(Instant, f64)]| {
            let last = values.last()?;
            (last.0.elapsed() < Duration::from_millis(2_500)).then_some(last.1)
        };
        if recent(&self.heard.power).is_none() {
            return Some("no power is heard");
        }
        match recent(&self.heard.cadence) {
            None => Some("no cadence is heard"),
            Some(rpm) if !(50.0..=70.0).contains(&rpm) => Some("the cadence is far from 60 rpm"),
            Some(_) => None,
        }
    }

    /// Before a harder gear inside a step: waits for the power and the cadence to be heard
    /// as they must be, and ends the trial if they are not. Holding the easier gear
    /// meanwhile does no harm.
    async fn until_seen(&mut self) -> Result<(), Stop> {
        match self.seen_within(WAIT_TO_SEE).await? {
            None => Ok(()),
            Some(why) => Err(Stop::Rule(format!(
                "no gear could be written for {WAIT_TO_SEE} s: {why}"
            ))),
        }
    }

    /// Waits so many seconds for the same, and says what is still missing.
    async fn seen_within(&mut self, seconds: u64) -> Result<Option<&'static str>, Stop> {
        for turn in 0..=seconds.div_ceil(2) {
            let Some(why) = self.is_blind() else {
                return Ok(None);
            };
            if turn == 0 {
                self.say(format!(
                    "  waiting before the next gear: {why}. Pedal evenly at 60 rpm."
                ));
            }
            self.ride(2).await?;
        }
        Ok(self.is_blind())
    }

    /// The step does not write its gear.
    fn not_tried(&mut self, step: &str, why: &str) -> Verdict {
        self.repeats_road = false;
        self.say(format!(
            "  Step {step}: not tried: {why}. Its gear was not written."
        ));
        self.log
            .entry("not-tried", json!({"step": step, "why": why}));
        Verdict::CannotTell("not tried")
    }

    /// One gear against neutral: a stretch at neutral, the gear, neutral again.
    async fn try_gear(
        &mut self,
        step: &str,
        factor: f64,
        variation: Option<Variation>,
    ) -> Result<Verdict, Stop> {
        if self.neutral.is_none() {
            return Err(Stop::Failed("there is no neutral gear yet".to_owned()));
        }
        let with_masses = variation != Some(Variation::D);
        let road_first = variation == Some(Variation::B);
        let ratio = self.scaled(factor)?;
        let expected = self.expected(ratio, 0.0);
        self.repeats_road = variation == Some(Variation::C);
        if let Some(why) = self.seen_within(WAIT_TO_START).await? {
            return Ok(self.not_tried(step, why));
        }
        self.say("  pedal evenly at 60 rpm: first 15 s as it is");
        let before = self.ride(15).await?;
        if let Some(why) = self.is_blind() {
            return Ok(self.not_tried(step, why));
        }
        if road_first {
            self.send(Command::Road(Road::LEVEL)).await?;
        }
        self.gear(ratio, with_masses).await?;
        if self.read_back().await? != Some(ratio.wire().into()) {
            return Err(Stop::Rule(
                "the trainer did not read back the gear that was written".to_owned(),
            ));
        }
        let during = self.ride(30).await?;
        if road_first {
            self.send(Command::Road(Road::LEVEL)).await?;
        }
        self.back_to_neutral(with_masses).await?;
        let after = self.ride(30).await?;
        self.repeats_road = false;
        let windows = [
            self.window(before, 5),
            self.window(during, 5),
            self.window(after, 5),
        ];
        let [before, during, after] = &windows;
        Ok(self.verdict(step, [before, during, after], expected, false))
    }

    // The steps.

    async fn steps(&mut self) -> Result<(), Stop> {
        self.say("\nConnecting; nothing is written to the trainer yet.");
        self.bench
            .connect_trainer(&mut self.log)
            .await
            .map_err(Stop::Failed)?;
        self.bench
            .connect_meter(&mut self.log)
            .await
            .map_err(Stop::Failed)?;
        if let Some(revision) = &self.bench.firmware {
            let line = format!("The trainer's firmware: {revision}");
            self.say(line);
        }
        if self.bench.service.is_none() {
            self.say(
                "The trainer does not offer the service of its own gears (events, commands and \
                 answers). There is nothing to try; nothing was written.",
            );
            self.log.entry("note", json!({"no_service": true}));
            return Ok(());
        }
        self.told_before();
        if !self.step_hello().await? {
            return Err(Stop::Failed(
                "the trainer did not answer the hello".to_owned(),
            ));
        }
        self.step_requests().await?;
        self.step_neutral().await?;
        self.step_baseline().await?;
        let followed = self.step_easier().await?;
        if followed {
            self.step_harder().await?;
        }
        let mut works = followed;
        if let Some(variation) = self.options.variation {
            if followed {
                self.say("\nThe gears work as they are: no variation is needed.");
            } else {
                works = self.step_variation(variation).await?;
            }
        }
        if self.options.incline_check {
            if works {
                self.step_incline().await?;
            } else {
                self.say("\nNo gear was seen to work: the slope is not tried.");
            }
        }
        self.step_leave().await?;
        self.step_after().await
    }

    async fn step_hello(&mut self) -> Result<bool, Stop> {
        self.begin(
            "1",
            "at rest, do not touch the pedals. The trainer's own service is listened to and \
             the hello is written.",
        );
        self.go_on(ENTER).await?;
        let mut answered = self.hello(false).await?;
        if !answered {
            self.say("  no answer in 10 s. Once more, with two more bytes?");
            self.go_on(ENTER).await?;
            self.hello_tail = true;
            answered = self.hello(true).await?;
        }
        if answered {
            self.say("  the trainer answered the hello");
        }
        self.end("1");
        Ok(answered)
    }

    async fn step_requests(&mut self) -> Result<(), Stop> {
        self.begin(
            "2",
            "at rest. Three requests: nothing about the gear is changed.",
        );
        self.go_on(ENTER).await?;
        for info in [Info::General, Info::Settings] {
            self.send(Command::Request(info)).await?;
            self.pause(3).await?;
        }
        let before = self.read_back().await?;
        self.pause(2).await?;
        if before == Some(0) {
            self.say("  no ratio is stored before anything was written");
        }
        match self.heard.field_6 {
            Some(value) => self.say(format!("  field 6 of the riding data: {value}")),
            None => self.say("  no field 6 was heard in the riding data"),
        }
        self.end("2");
        Ok(())
    }

    /// The gear of the bicycle itself, as the trainer says it or as the person does.
    fn find_neutral(&mut self) -> Result<Ratio, Stop> {
        let said = self.heard.field_6.map(|value| value as f64 / 10_000.0);
        let (gear, from) = match (said, self.options.teeth) {
            (Some(gear), _) if (1.5..=4.0).contains(&gear) => (gear, "the trainer's field 6"),
            (_, Some((ring, sprocket))) if sprocket > 0 => (
                f64::from(ring) / f64::from(sprocket),
                "your chainring and sprocket",
            ),
            _ => {
                return Err(Stop::Failed(
                    "the trainer says no plausible gear: give --chainring and --sprocket"
                        .to_owned(),
                ));
            }
        };
        self.own_gear = gear;
        // Lower than this, a gear 0.7 times as hard could not be written.
        let ratio = (gear >= 1.1)
            .then(|| Ratio::clamped(gear))
            .flatten()
            .ok_or_else(|| {
                Stop::Failed(format!("a gear of {gear:.2} is too easy for this tool"))
            })?;
        self.log.entry(
            "neutral",
            json!({"ratio": ratio.value(), "from": from, "gear": gear,
                   "field_6": self.heard.field_6, "teeth": self.options.teeth}),
        );
        self.say(format!(
            "  the neutral gear is {:.4}, from {from} ({gear:.4})",
            ratio.value()
        ));
        Ok(ratio)
    }

    /// What the model says of this gear as the neutral one, as far as it is written.
    fn what_neutral_takes(&self, gear: f64) -> String {
        let told = Ratio::clamped(gear).map_or(gear, Ratio::value);
        let mass = self.options.masses.total();
        let power = |rpm: u32| estimated_power(told, f64::from(rpm), mass, 0.0);
        let most = (60..200).find(|&rpm| power(rpm) > 200.0).unwrap_or(200);
        let above = if gear > Ratio::MOST.value() {
            format!(
                " It is above the hardest gear this tool writes ({:.2}): {told:.2} is told \
                 instead, no harder gear is tried, and --incline-check is best left out.",
                Ratio::MOST.value()
            )
        } else {
            String::new()
        };
        format!(
            "A neutral gear of {gear:.2} takes about {:.0} W at 60 rpm and passes 200 W at about \
             {most} rpm (this app's model, an approximation).{above}",
            power(60)
        )
    }

    /// What the person must be told before the first step.
    fn told_before(&mut self) {
        self.say(format!("\nBefore step 1. AT ANY SURPRISE: {LET_GO}"));
        if self.bench.has_meter() {
            self.say("  - the power meter judges every step: keep it connected");
        } else {
            self.say(
                "  - WITHOUT A POWER METER: the trainer's own figures judge, and they are part of \
                 what is tried. A load that they do not show is seen by no rule: only your legs.",
            );
        }
        self.say(
            "  - take at least 15 s to get up to 60 rpm: faster from rest is over 200 W for the \
             wheel's weight alone, and ends the trial",
        );
        let gears = match self.options.teeth {
            Some((ring, sprocket)) if sprocket > 0 => {
                vec![f64::from(ring) / f64::from(sprocket)]
            }
            _ => vec![42.0 / 14.0, 50.0 / 14.0],
        };
        for gear in gears {
            let line = format!("  - {}", self.what_neutral_takes(gear));
            self.say(line);
        }
        for line in [
            "  - step 3 prints the neutral gear: read it, and leave (q) if it is not your own",
            "  - keep the laptop's lid open and its sleep off, and do not press Ctrl-S",
            "  - to stop: type q and the return key, or press Ctrl-C ONCE, and wait until it \
             says the trainer is released",
            "  - afterwards switch the trainer off and on before the next ride",
        ] {
            self.say(line);
        }
    }

    async fn tell_neutral(&mut self) -> Result<(), Stop> {
        let neutral = self.find_neutral()?;
        self.neutral = Some(neutral);
        self.guard.neutral = neutral.value();
        self.say(format!("  {}", self.what_neutral_takes(self.own_gear)));
        self.send(Command::Road(Road::LEVEL)).await?;
        self.send(Command::Gear {
            ratio: None,
            masses: Some(self.options.masses),
        })
        .await?;
        self.gear(neutral, false).await?;
        if self.read_back().await? != Some(neutral.wire().into()) {
            return Err(Stop::Failed(
                "the trainer does not read back the gear that was written".to_owned(),
            ));
        }
        Ok(())
    }

    async fn step_neutral(&mut self) -> Result<(), Stop> {
        self.begin(
            "3",
            "at rest. A level road, then your masses, then the neutral gear.",
        );
        self.go_on(ENTER).await?;
        self.tell_neutral().await?;
        self.end("3");
        Ok(())
    }

    async fn step_baseline(&mut self) -> Result<(), Stop> {
        self.begin(
            "4",
            "pedal gently at 60 rpm for 60 s in the neutral gear. Nothing is written.",
        );
        let power = self.guard.neutral_power(CADENCE);
        self.say(format!(
            "  by this app's model, an approximation: about {power:.0} W"
        ));
        let mut tries = 1;
        let (measured, model) = loop {
            self.go_on(ENTER).await?;
            let span = self.ride(60).await?;
            let measured = self.window(span, 30);
            if measured.power.is_empty() || measured.cadence.is_empty() {
                return Err(Stop::Failed("no power or cadence was heard".to_owned()));
            }
            let model = self.guard.neutral_power(measured.cadence());
            let is_heavy = measured.cadence() > 20.0 && measured.power() > 1.5 * model;
            if is_heavy || (50.0..=70.0).contains(&measured.cadence()) {
                break (measured, model);
            }
            self.say(format!(
                "  that was {:.0} rpm and says nothing of the gear. If it was too heavy, leave \
                 now (q); else once more at 60 rpm.",
                measured.cadence()
            ));
            if tries == 3 {
                return Err(Stop::Failed("nobody turned at 60 rpm in step 4".to_owned()));
            }
            tries += 1;
        };
        if measured.power() > 1.5 * model {
            self.is_too_much = true;
            return Err(Stop::Rule(format!(
                "the neutral gear takes {:.0} W where about {model:.0} W were expected: the \
                 trainer reckons with another gear than this tool",
                measured.power()
            )));
        }
        self.guard
            .measured_at_neutral(measured.power(), measured.cadence());
        self.say(format!(
            "  measured in the last 30 s: {:.0} W at {:.0} rpm",
            measured.power(),
            measured.cadence()
        ));
        self.say("  If that did not feel like a light level road, leave now (q).");
        self.end("4");
        Ok(())
    }

    /// Whether the power followed an easier gear.
    async fn step_easier(&mut self) -> Result<bool, Stop> {
        loop {
            self.begin(
                "5",
                "an easier gear first: 0.7 of neutral for 30 s, then neutral for 30 s. Keep \
                 pedalling evenly at 60 rpm.",
            );
            self.go_on(ENTER).await?;
            let verdict = self.try_gear("5", 0.7, None).await?;
            self.end("5");
            if verdict == Verdict::Followed {
                self.easier_followed = true;
                return Ok(true);
            }
            loop {
                let answer = self
                    .answer(
                        "  No harder gear is written now. Press Enter to try step 5 again; type n \
                         if the gears had no effect (steps 6 and 9 are skipped); q to leave.",
                    )
                    .await?;
                match answer.as_str() {
                    "" => break,
                    "n" => return Ok(false),
                    _ => {}
                }
            }
        }
    }

    async fn step_harder(&mut self) -> Result<(), Stop> {
        let neutral = self.neutral.map_or(f64::NAN, Ratio::value);
        let hardest = Ratio::clamped(1.1 * neutral).map_or(0.0, Ratio::value);
        // A step that writes neutral again would say nothing of a harder gear.
        if hardest < 1.05 * neutral {
            self.say(format!(
                "\nThere is no harder gear to try: the neutral gear is at or near the hardest \
                 that this tool writes ({:.2}). Steps 6a and 6b are skipped.",
                Ratio::MOST.value()
            ));
            self.log
                .entry("not-tried", json!({"step": "6", "why": "no harder gear"}));
            return Ok(());
        }
        for (step, factor) in [("6a", 1.1), ("6b", 1.25)] {
            self.begin(
                step,
                &format!(
                    "a harder gear: {factor} of neutral for 30 s, then neutral for 30 s. Pedal \
                     evenly at 60 rpm; stop pedalling if it comes in one blow."
                ),
            );
            self.go_on(ENTER).await?;
            self.try_gear(step, factor, None).await?;
            self.end(step);
        }
        Ok(())
    }

    /// Whether the gears took effect with the variation.
    async fn step_variation(&mut self, variation: Variation) -> Result<bool, Stop> {
        self.begin(
            "7",
            &format!(
                "{}. An easier gear (0.7) and back. FTMS is not written.",
                variation.describe()
            ),
        );
        self.go_on(ENTER).await?;
        if variation == Variation::A {
            self.gear(self.neutral.unwrap_or(Ratio::LEAST), false)
                .await?;
            self.send(Command::Road(Road::LEVEL)).await?;
            self.switch_off_and_on().await?;
            self.hello_tail = true;
            if !self.hello(true).await? {
                return Err(Stop::Failed(
                    "the trainer did not answer the hello with two more bytes".to_owned(),
                ));
            }
            self.send(Command::LogLevel).await?;
            self.pause(2).await?;
            self.tell_neutral().await?;
        }
        let verdict = self.try_gear("7", 0.7, Some(variation)).await?;
        self.end("7");
        Ok(verdict == Verdict::Followed)
    }

    async fn step_incline(&mut self) -> Result<(), Stop> {
        self.begin(
            "8",
            "the slope, in the neutral gear: +1 % for 30 s, level for 30 s, -1 % for 30 s, \
             level for 30 s. Pedal evenly at 60 rpm.",
        );
        self.go_on(ENTER).await?;
        let neutral = self.neutral.unwrap_or(Ratio::LEAST);
        self.seen_within(WAIT_TO_START).await?;
        let before = self.ride(15).await?;
        if let Some(why) = self.is_blind() {
            self.say(format!("  Step 8: not tried: {why}. No slope was written."));
            self.log
                .entry("not-tried", json!({"step": "8", "why": why}));
            return Ok(());
        }
        let mut spans = vec![before];
        let mut expected = Vec::new();
        for percent in [1.0, 0.0, -1.0, 0.0] {
            if percent != 0.0 {
                expected.push(self.expected(neutral, percent));
            }
            self.slope(percent).await?;
            spans.push(self.ride(30).await?);
        }
        let w: Vec<Window> = spans.iter().map(|&span| self.window(span, 5)).collect();
        if let ([a, up, b, down, c], [rise, fall]) = (&w[..], &expected[..]) {
            self.verdict("8 (+1 %)", [a, up, b], *rise, true);
            self.verdict("8 (-1 %)", [b, down, c], *fall, true);
        }
        self.end("8");
        Ok(())
    }

    /// A slope; a steeper one in pieces every three seconds, so that the rules can stop it.
    async fn slope(&mut self, percent: f64) -> Result<(), Stop> {
        loop {
            let next = percent.min(self.road_told.incline.percent() + SLOPE_STEP);
            let incline = Incline::new(next)
                .ok_or_else(|| Stop::Failed("a slope outside the limits".to_owned()))?;
            self.send(Command::Road(Road { incline })).await?;
            if next >= percent {
                return Ok(());
            }
            self.pause(3).await?;
        }
    }

    async fn step_leave(&mut self) -> Result<(), Stop> {
        self.begin(
            "10",
            "leaving. STOP PEDALLING first. The neutral gear, a level road, and the trainer's \
             release.",
        );
        // Whatever is typed, this is where the trial goes.
        self.go_on(ENTER).await?;
        if !self.leave().await {
            return Err(Stop::Failed("the way out did not all arrive".to_owned()));
        }
        self.end("10");
        Ok(())
    }

    /// The gear to leave with. Never a harder one than the trainer has: who was told to stop
    /// pedalling may pedal on, and nothing may be heard any more. If the gear it has is the
    /// load, then the one before it, which was measured; without one, the easiest there is.
    fn way_out_gear(&self) -> Option<Ratio> {
        let (neutral, told) = (self.neutral?, self.ratio_told?);
        Some(if self.is_too_much {
            self.kept.unwrap_or(Ratio::LEAST).min(neutral)
        } else {
            self.gear_read
                .map_or(told, |read| read.min(told))
                .min(neutral)
        })
    }

    /// Reads the gear of the way out back, and tells it again if it is not there.
    async fn is_way_out_gear_read_back(&mut self) -> bool {
        for attempt in 0..3 {
            let Some(gear) = self.way_out_gear() else {
                return true;
            };
            if !self.relink().await {
                return false;
            }
            if (attempt > 0 || self.ratio_told != Some(gear))
                && self.gear(gear, false).await.is_err()
            {
                return false;
            }
            if self.read_back().await.ok().flatten() == Some(gear.wire().into()) {
                return true;
            }
            self.say(format!(
                "  {LET_GO} It is not sure: the gear was NOT read back"
            ));
        }
        false
    }

    /// The way out: a gear no harder than the present one, a level road, and the release the app has
    /// ([`TrainerControl::release`]). Whether all of it was told.
    async fn leave(&mut self) -> bool {
        if !self.has_written {
            return true;
        }
        self.is_leaving = true;
        self.repeats_road = false;
        self.say("Leaving.");
        let mut is_told = true;
        if let (true, Some(gear)) = (self.has_written_ratio, self.way_out_gear()) {
            is_told &= self.relink().await && self.gear(gear, false).await.is_ok();
            // A moment for a link that the write brought down to say so.
            let _ = self.pause(1).await;
            is_told &= self.bench.trainer_is_up();
        }
        if self.has_written_ratio || self.has_written_road {
            is_told &= self.relink().await && self.send(Command::Road(Road::LEVEL)).await.is_ok();
        }
        let level = ControlPointCommand::SetSimulation(SimulationParameters::default()).encode();
        let hex: Vec<String> = level.iter().map(|b| format!("{b:02x}")).collect();
        self.say(format!(
            "  Releasing the trainer the usual way (FTMS: control is asked for [00], then a level \
             road [{}])",
            hex.join(" ")
        ));
        if self.relink().await {
            // Nothing was held through FTMS, so it has to be told that something may be.
            self.bench.ftms.assume_held();
            match self.bench.ftms.release().await {
                Ok(released) => {
                    self.say(format!("  {}", crate::commands::describe_release(released)))
                }
                Err(error) => {
                    is_told = false;
                    let error = self.bench.plain(error);
                    self.say(format!(
                        "  {LET_GO} The trainer could not be released: {error}"
                    ));
                }
            }
        } else {
            is_told = false;
        }
        if self.has_written_ratio && self.neutral.is_some() {
            is_told &= self.is_way_out_gear_read_back().await;
        }
        self.log.entry("left", json!({"all_told": is_told}));
        self.is_leaving = false;
        is_told
    }

    /// Has a link to the trainer again, with a session, if it was lost on the way out.
    async fn relink(&mut self) -> bool {
        if self.bench.trainer_is_up() {
            return true;
        }
        if self.is_gone {
            return false;
        }
        self.say(format!(
            "  {LET_GO} THE LINK IS DOWN and the trainer may hold the last gear. Connecting \
             again takes up to a minute."
        ));
        if let Err(error) = self.bench.reconnect(&mut self.log).await {
            self.is_gone = true;
            self.say(format!("  {error}"));
            return false;
        }
        let with_tail = self.hello_tail;
        self.hello(with_tail).await.is_ok()
    }

    async fn switch_off_and_on(&mut self) -> Result<(), Stop> {
        self.is_apart = true;
        self.bench.disconnect().await;
        let answer = self
            .go_on("  Switch the trainer off and on again (at its plug), wait for it, then Enter.")
            .await;
        self.is_apart = false;
        answer?;
        // What the legs did before says nothing of now.
        self.heard.power.clear();
        self.heard.cadence.clear();
        self.meter_cadence.reset();
        self.bench
            .reconnect(&mut self.log)
            .await
            .map_err(Stop::Failed)?;
        self.bench
            .connect_meter(&mut self.log)
            .await
            .map_err(Stop::Failed)
    }

    async fn step_after(&mut self) -> Result<(), Stop> {
        self.begin(
            "11",
            "at rest. The trainer is connected again and asked for the stored ratio, now and \
             after it was switched off and on: does the gear stay?",
        );
        self.go_on(ENTER).await?;
        for after_power in [false, true] {
            if after_power {
                self.switch_off_and_on().await?;
            } else {
                self.bench
                    .reconnect(&mut self.log)
                    .await
                    .map_err(Stop::Failed)?;
            }
            if !self.hello(self.hello_tail).await? {
                return Err(Stop::Failed(
                    "the trainer did not answer the hello".to_owned(),
                ));
            }
            let stored = self.read_back().await?;
            self.log.entry(
                "stored",
                json!({"after_power_cycle": after_power, "ratio": stored}),
            );
        }
        self.end("11");
        self.say("\nThe trial is done. The log holds it all.");
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use coach_devices::transport::DeviceId;
    use coach_devices::transport::sim::{OwnGears, SimTransport, TRAINER_ADDRESS};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn no_harder_gear_is_written_before_an_easier_one_was_seen_to_work() {
        let sim = SimTransport::new(0).with_own_gears(OwnGears::Obeys);
        let (bench, incoming) = Bench::new(
            Arc::new(sim.clone()),
            DeviceId(TRAINER_ADDRESS.to_owned()),
            None,
        );
        let file = tempfile::tempfile().unwrap();
        let (_keys, pressed) = mpsc::unbounded_channel();
        let (_stop, stopped) = watch::channel(false);
        let person = Person {
            say: Box::new(|_| {}),
            keys: pressed,
            stop: stopped,
        };
        let options = Options {
            variation: None,
            incline_check: false,
            teeth: None,
            masses: Masses::new(8.0, 75.0).unwrap(),
            forget_typeahead: false,
        };
        let mut trial = Trial::new(bench, incoming, Log::new(file, true), person, options);
        trial.neutral = Ratio::new(3.0);
        let harder = Ratio::new(3.0001).unwrap();
        let refused = trial.gear(harder, false).await;
        assert!(matches!(refused, Err(Stop::Failed(_))));
        assert!(!trial.has_written && sim.vendor_writes().is_empty());
    }
}
