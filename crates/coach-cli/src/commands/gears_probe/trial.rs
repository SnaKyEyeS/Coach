//! The steps of the trial, one for each key press, and the way out.
//!
//! One thing holds wherever it goes: nothing that may change the load is written while the
//! legs are not known to be at rest. The connection itself refuses it (`rest`); here each
//! write waits for it. So every gear is told at rest, and only then is it pedalled. A gear
//! harder than the neutral one is told only after an easier one was seen to change the
//! measured power. And whatever ends it, the trainer is told a gear that was found right, and
//! released, if the legs come to rest; if they do not, it is told nothing.

use std::collections::VecDeque;
use std::time::Duration;

use coach_core::codec::cycling_power::CyclingPowerMeasurement;
use coach_core::codec::ftms::{ControlPointCommand, IndoorBikeData, SimulationParameters};
use coach_devices::control::TrainerControl;
use coach_devices::zwift::trainer::{Command, Info, Masses, Message, Ratio, Road, estimated_power};
use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior, sleep_until};

use super::Variation;
use super::bench::{Bench, Heard, Stream};
use super::judge::{CADENCE, Guard, Verdict, Window, judge};
use super::log::{Log, POWER_METER, TRAINER, kept};
use crate::commands::guarded;

/// How every instruction to stop and to pedal begins.
pub(super) const STOP: &str = "Stop pedalling";
pub(super) const PEDAL: &str = "Pedal now";
/// What the person does where the program can do nothing more.
const PULL: &str = "Stop pedalling, then pull the trainer's plug.";
/// How long the legs may take to be known at rest, in seconds,
const REST: u64 = 30;
/// and on the way out.
const REST_TO_LEAVE: u64 = 20;
/// The trainer gets so long to take a gear before anybody pedals.
const SETTLE: u64 = 3;
/// Who is not at 50 rpm by then has too heavy a gear.
const START: u64 = 15;
/// Up to speed, before it is measured.
const STEADY: u64 = 5;
const MEASURED: u64 = 30;
/// The cadences at which a gear is judged.
const HELD: std::ops::RangeInclusive<f64> = 50.0..=70.0;
/// A stretch at another cadence is pedalled again, so often in all.
const TURNS: u32 = 3;
/// The whole way out takes no longer: a second Ctrl-C is ignored for 180 s.
pub(super) const WAY_OUT: Duration = Duration::from_secs(150);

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
struct Known {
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

/// What came of a stretch in one gear.
enum Pedalled {
    Measured(Window),
    /// Why there is nothing to compare.
    Not(&'static str),
}

/// A finding about the gear, no fault.
const TOO_HEAVY: &str = "too heavy to turn: 50 rpm was not reached in 15 s";

pub(super) struct Trial {
    bench: Bench,
    log: Log,
    person: Person,
    options: Options,
    incoming: mpsc::UnboundedReceiver<Heard>,
    started: Instant,
    heard: Known,
    guard: Guard,
    neutral: Option<Ratio>,
    /// The bicycle's own gear, which may be harder than any that is written.
    own_gear: f64,
    /// The gears that were pedalled for a whole stretch and were not too much.
    right: Vec<Ratio>,
    /// The last stretch at neutral, with which the next gear is compared.
    at_neutral: Option<Window>,
    /// An easier gear was seen to change the power: only then may a harder one be written.
    easier_followed: bool,
    /// What was last written to the vendor's service.
    ratio_told: Option<Ratio>,
    /// Anything was written.
    has_written: bool,
    hello_tail: bool,
    /// On the way out the rules are off: nothing may stop it.
    is_leaving: bool,
    /// Whether all of the way out was told, once it was taken and nothing was told since.
    left: Option<bool>,
    /// The trainer is being switched off and on: that it is gone is no fault.
    is_apart: bool,
    /// Lines typed while a step ran.
    typed: VecDeque<String>,
}

impl Trial {
    pub(super) fn new(
        bench: Bench,
        incoming: mpsc::UnboundedReceiver<Heard>,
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
            heard: Known::default(),
            guard,
            neutral: None,
            own_gear: 0.0,
            right: Vec::new(),
            at_neutral: None,
            easier_followed: false,
            ratio_told: None,
            has_written: false,
            hello_tail: false,
            is_leaving: false,
            left: None,
            is_apart: false,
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
                    let _ = guarded(self.leave()).await;
                    let what = format!("{PULL} Stopped: {error}.");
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
        if self.has_written {
            self.say(format!("{STOP}."));
        }
        self.say(&what);
        // Not once more if it was taken already.
        let is_told = match self.left {
            Some(is_told) => is_told,
            None => self.leave().await,
        };
        let after = self.what_is_left(is_told);
        self.say(&after);
        match stop {
            Stop::Left if is_told => Ok(()),
            _ => Err(format!("{what} {after}")),
        }
    }

    /// What the person has to know at the end.
    fn what_is_left(&self, is_told: bool) -> String {
        const SWITCH: &str = "Switch it off and on before the next ride.";
        if !self.has_written {
            return "Nothing had been written to the trainer.".to_owned();
        }
        if !is_told {
            return format!("THE TRAINER COULD NOT BE TOLD ALL OF THE WAY OUT. {PULL}");
        }
        match (self.ratio_told, self.way_out_gear()) {
            (Some(gear), None) => format!(
                "The trainer was released, but no gear was found right: it may still have the \
                 gear ratio {:.2}. Pull its plug before anybody pedals.",
                gear.value()
            ),
            (Some(_), Some(gear)) => format!(
                "The trainer has the gear ratio {:.2} stored and is released. {SWITCH}",
                gear.value()
            ),
            (None, _) => format!("The trainer was told no gear and is released. {SWITCH}"),
        }
    }

    // What is heard.

    fn take(&mut self, heard: &Heard) -> Result<(), Stop> {
        let result = self.decode(heard);
        if self.is_leaving { Ok(()) } else { result }
    }

    fn decode(&mut self, heard: &Heard) -> Result<(), Stop> {
        let data = heard.data.as_slice();
        let broken = |what: &str, error: coach_core::codec::CodecError| {
            Stop::Rule(format!("a message did not decode ({what}: {error})"))
        };
        match heard.stream {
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
                let cadence = heard.cadence;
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
        let result = self.guard.power(watts, now);
        result.map_err(|rule| self.is_too_much(rule))
    }

    fn cadence(&mut self, rpm: f64) -> Result<(), Stop> {
        self.heard.cadence.push((Instant::now(), rpm));
        let result = self.guard.cadence(rpm);
        result.map_err(|rule| self.is_too_much(rule))
    }

    /// The gear that is set is not one to leave the trainer with.
    fn is_too_much(&mut self, rule: String) -> Stop {
        let told = self.ratio_told;
        self.right.retain(|&gear| Some(gear) != told);
        Stop::Rule(rule)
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
        let mut stop = self.person.stop.clone();
        loop {
            let at = deadline.unwrap_or_else(Instant::now);
            tokio::select! {
                biased;
                Ok(_) = stop.wait_for(|&s| s), if !self.is_leaving => {
                    return Err(Stop::Interrupted);
                }
                Some(heard) = self.incoming.recv() => self.take(&heard)?,
                _ = tick.tick() => self.watch_over()?,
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

    /// What was measured between two times.
    fn window(&self, (from, to): (Instant, Instant)) -> Window {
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

    /// Waits until the legs are known to be at rest, from a word of just now. The one time
    /// limit is the caller's: `false` if it passed.
    async fn rest(&mut self, seconds: u64) -> Result<bool, Stop> {
        self.guard.rest();
        if !self.bench.legs.are_at_rest() {
            self.say(format!(
                "{STOP}. Feet still: waiting until your legs are known to be at rest."
            ));
        }
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            if self.bench.legs.are_at_rest_just_now() {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            self.wait(Some(Instant::now() + Duration::from_millis(100)))
                .await?;
        }
    }

    /// Writes to the vendor's service, after saying what and which bytes. The one way there.
    /// All but a request waits for the legs to rest.
    async fn send(&mut self, command: Command) -> Result<(), Stop> {
        let gear = match command {
            Command::Gear { ratio, .. } => ratio,
            _ => None,
        };
        let is_harder = gear > self.neutral && self.neutral.is_some();
        if is_harder && !self.easier_followed {
            return Err(Stop::Failed(
                "a harder gear was about to be written before an easier one was seen to work"
                    .to_owned(),
            ));
        }
        if !matches!(command, Command::Request(_)) {
            let seconds = if self.is_leaving { REST_TO_LEAVE } else { REST };
            if !self.rest(seconds).await? {
                return Err(Stop::Rule(format!(
                    "your legs were not known to be at rest for {seconds} s, and nothing is \
                     written before they are"
                )));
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
        if matches!(command, Command::Gear { .. } | Command::Road(_)) && !self.is_leaving {
            self.left = None;
        }
        if let Some(gear) = gear {
            self.ratio_told = Some(gear);
            self.guard.set(gear.value());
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

    /// A gear, at rest, in one write. It is read back, and told again if it is not there: the
    /// writes need no response, so nothing else would tell that one was lost.
    async fn gear(&mut self, ratio: Ratio, with_masses: bool) -> Result<(), Stop> {
        let masses = with_masses.then_some(self.options.masses);
        for attempt in 1..=3 {
            if attempt > 1 {
                self.say("  the gear was NOT read back: it is told again");
            }
            self.send(Command::Gear {
                ratio: Some(ratio),
                masses,
            })
            .await?;
            if self.read_back().await? == Some(ratio.wire().into()) {
                return Ok(());
            }
        }
        Err(Stop::Rule(
            "the gear was not read back, told three times".to_owned(),
        ))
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
        // To listen is a write as well, if only to a descriptor.
        let seconds = if self.is_leaving { REST_TO_LEAVE } else { REST };
        if !self.rest(seconds).await? {
            return Err(Stop::Rule(format!(
                "your legs were not known to be at rest for {seconds} s"
            )));
        }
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
    fn expected(&mut self, ratio: Ratio) -> f64 {
        let neutral = self.guard.neutral_power(CADENCE);
        let step = estimated_power(ratio.value(), CADENCE, self.options.masses.total(), 0.0);
        self.say(format!(
            "  by this app's model, an approximation: about {neutral:.0} W at neutral and \
             {step:.0} W in this step, at 60 rpm"
        ));
        step / neutral - 1.0
    }

    fn verdict(&mut self, step: &str, windows: [&Window; 3], expected: f64) -> Verdict {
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
        let words = match verdict {
            Verdict::Followed => "the power followed the gear".to_owned(),
            Verdict::Unchanged => "the trainer took the ratio and nothing changed".to_owned(),
            Verdict::CannotTell(why) => format!(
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

    /// Lets the person get up to speed. `None` once he is.
    async fn get_up_to_speed(&mut self) -> Result<Option<&'static str>, Stop> {
        let from = Instant::now();
        let end = from + Duration::from_secs(START);
        while Instant::now() < end {
            self.ride(1).await?;
            let last = self.heard.cadence.last();
            if last.is_some_and(|(at, rpm)| *at >= from && HELD.start() <= rpm) {
                return Ok(None);
            }
        }
        let window = self.window((from, Instant::now()));
        let fastest = window.cadence.iter().copied().fold(0.0, f64::max);
        let (gear, power) = (self.ratio_told.map(Ratio::value), window.power());
        self.log.entry(
            "not-up-to-speed",
            json!({"gear": gear, "fastest_rpm": fastest, "mean_w": power}),
        );
        if fastest < 10.0 {
            return Ok(Some("nobody pedalled"));
        }
        // That is what this gear is, and not to be left with.
        let told = self.ratio_told;
        self.right.retain(|&gear| Some(gear) != told);
        Ok(Some(TOO_HEAVY))
    }

    /// Pedals in the gear that is set: up to speed, half a minute at 60 rpm, and stop. Nothing
    /// is written from its first word to the last.
    async fn pedal(&mut self) -> Result<Pedalled, Stop> {
        self.pause(SETTLE).await?;
        for turn in 1..=TURNS {
            self.say(format!(
                "{PEDAL}: gently up to 60 rpm in about 10 s, and hold it until you are told to \
                 stop. It may be far heavier than it should, or become so: then just stop."
            ));
            let now = self.since();
            self.guard.start(now);
            self.bench.legs.expect_turning();
            let missing = self.get_up_to_speed().await?;
            if missing.is_none() {
                self.ride(STEADY).await?;
                self.guard.hold();
                let span = self.ride(MEASURED).await?;
                let measured = self.window(span);
                self.guard.rest();
                self.say(format!("{STOP}. Feet still."));
                if measured.power.is_empty() || measured.cadence.is_empty() {
                    return Err(Stop::Failed("no power or cadence was heard".to_owned()));
                }
                let rpm = measured.cadence();
                if HELD.contains(&rpm) {
                    return Ok(Pedalled::Measured(measured));
                }
                self.say(format!(
                    "  that was {rpm:.0} rpm and says nothing of the gear"
                ));
            } else {
                self.guard.rest();
                self.say(format!("{STOP}. Feet still."));
            }
            if let Some(why) = missing {
                self.say(format!("  {why}"));
                return Ok(Pedalled::Not(why));
            }
            if turn < TURNS && !self.rest(REST).await? {
                break;
            }
        }
        Ok(Pedalled::Not("the cadence was far from 60 rpm"))
    }

    /// The gear that is set was pedalled and was not too much.
    fn found_right(&mut self) {
        let told = self.ratio_told;
        self.right
            .extend(told.filter(|gear| !self.right.contains(gear)));
    }

    /// Pedals in the neutral gear, which is set. It has to be what it should be.
    async fn ride_neutral(&mut self) -> Result<Window, Stop> {
        let measured = match self.pedal().await? {
            Pedalled::Measured(measured) => measured,
            Pedalled::Not(why) => {
                return Err(Stop::Rule(format!(
                    "the neutral gear was not measured: {why}"
                )));
            }
        };
        let model = self.guard.neutral_power(measured.cadence());
        if measured.power() > 1.5 * model {
            return Err(self.is_too_much(format!(
                "the neutral gear takes {:.0} W where about {model:.0} W were expected: the \
                 trainer reckons with another gear than this tool",
                measured.power()
            )));
        }
        self.guard
            .measured_at_neutral(measured.power(), measured.cadence());
        self.found_right();
        Ok(measured)
    }

    /// One gear against neutral: neutral, the gear, neutral again, each told at rest.
    async fn try_gear(
        &mut self,
        step: &str,
        factor: f64,
        variation: Option<Variation>,
    ) -> Result<Verdict, Stop> {
        let neutral = self
            .neutral
            .ok_or_else(|| Stop::Failed("there is no neutral gear yet".to_owned()))?;
        let with_masses = variation != Some(Variation::D);
        let road_first = variation == Some(Variation::B);
        let ratio = self.scaled(factor)?;
        let expected = self.expected(ratio);
        let before = match self.at_neutral.take() {
            Some(before) => before,
            None => self.ride_neutral().await?,
        };
        if road_first {
            self.send(Command::Road(Road::LEVEL)).await?;
        }
        self.gear(ratio, with_masses).await?;
        let during = self.pedal().await?;
        if matches!(during, Pedalled::Measured(_)) {
            self.found_right();
        }
        if road_first {
            self.send(Command::Road(Road::LEVEL)).await?;
        }
        self.gear(neutral, with_masses).await?;
        let during = match during {
            Pedalled::Measured(during) => during,
            Pedalled::Not(why) => {
                self.at_neutral = Some(before);
                self.say(format!("  Verdict of step {step}: cannot tell: {why}"));
                self.log.entry(
                    "verdict",
                    json!({"step": step, "verdict": format!("cannot tell: {why}"),
                           "expected_change": expected}),
                );
                return Ok(Verdict::CannotTell(why));
            }
        };
        let after = self.ride_neutral().await?;
        let verdict = self.verdict(step, [&before, &during, &after], expected);
        // A stretch that told nothing is not what the next gear is compared with.
        if !matches!(verdict, Verdict::CannotTell(_)) {
            self.at_neutral = Some(after);
        }
        Ok(verdict)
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
        if let Some(variation) = self.options.variation {
            if followed {
                self.say("\nThe gears work as they are: no variation is needed.");
            } else {
                self.step_variation(variation).await?;
            }
        }
        self.step_leave().await?;
        self.step_after().await
    }

    async fn step_hello(&mut self) -> Result<bool, Stop> {
        self.begin(
            "1",
            "feet still, do not touch the pedals. The trainer's own service is listened to \
             and the hello is written.",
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
            "feet still. Three requests: nothing about the gear is changed.",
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
                 instead, and no harder gear is tried.",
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
        self.say(
            "\nBefore step 1. Feet still until it says \"Pedal now\". Every gear is told while you \
             rest, and you then start in it: start gently, and stop at any surprise.",
        );
        if self.bench.has_meter() {
            self.say(
                "  - the power meter judges every step, and says whether you rest: keep it \
                 connected and awake",
            );
        } else {
            self.say(
                "  - WITHOUT A POWER METER: the trainer's own figures judge, and they are part of \
                 what is tried. A load that they do not show is seen by no rule: only by your \
                 legs. And that you rest is known from the trainer alone, which is weaker: keep \
                 your feet still whenever you were told to stop.",
            );
        }
        self.say(
            "  - take about 10 s to get up to 60 rpm: faster from rest may be over 200 W for the \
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
            "  - a gear that is too heavy: just stop pedalling. The cranks are free",
            "  - to end it: stop pedalling, then q and the return key, or Ctrl-C once. While your \
             legs turn it writes nothing, so it cannot leave as it should",
            "  - if it brakes on with your feet still, or says so: pull the trainer's plug",
            "  - afterwards switch the trainer off and on before the next ride",
        ] {
            self.say(line);
        }
    }

    async fn tell_neutral(&mut self) -> Result<(), Stop> {
        let neutral = self.find_neutral()?;
        self.neutral = Some(neutral);
        self.at_neutral = None;
        self.guard.neutral = neutral.value();
        self.say(format!("  {}", self.what_neutral_takes(self.own_gear)));
        self.send(Command::Gear {
            ratio: None,
            masses: Some(self.options.masses),
        })
        .await?;
        self.send(Command::Road(Road::LEVEL)).await?;
        // Another gear first: a trainer may follow only from the second ratio on, and neutral
        // would else be measured while it does not follow yet.
        let other = self.scaled(0.95)?;
        self.gear(other, false).await?;
        self.gear(neutral, false).await
    }

    async fn step_neutral(&mut self) -> Result<(), Stop> {
        self.begin(
            "3",
            "feet still. Your masses, a level road, another gear, and then the neutral gear.",
        );
        self.go_on(ENTER).await?;
        self.tell_neutral().await?;
        self.end("3");
        Ok(())
    }

    async fn step_baseline(&mut self) -> Result<(), Stop> {
        self.begin(
            "4",
            "the neutral gear, which is set. You will pedal for about 45 s when it says so.",
        );
        let power = self.guard.neutral_power(CADENCE);
        self.say(format!(
            "  by this app's model, an approximation: about {power:.0} W at 60 rpm"
        ));
        self.go_on(ENTER).await?;
        let measured = self.ride_neutral().await?;
        self.say(format!(
            "  measured in the last 30 s: {:.0} W at {:.0} rpm",
            measured.power(),
            measured.cadence()
        ));
        self.at_neutral = Some(measured);
        self.say("  If that did not feel like a light level road, leave now (q).");
        self.end("4");
        Ok(())
    }

    /// Whether the power followed an easier gear.
    async fn step_easier(&mut self) -> Result<bool, Stop> {
        loop {
            self.begin(
                "5",
                "an easier gear first: 0.7 of neutral, then neutral again. Before each you rest, \
                 then you pedal evenly at 60 rpm.",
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
                    "a harder gear: {factor} of neutral, then neutral again. Before each you \
                     rest, then you pedal evenly at 60 rpm. Too heavy? Just stop pedalling."
                ),
            );
            self.go_on(ENTER).await?;
            let verdict = self.try_gear(step, factor, None).await?;
            self.end(step);
            if verdict == Verdict::CannotTell(TOO_HEAVY) {
                self.say("  No harder gear is tried after one that is too heavy.");
                break;
            }
        }
        Ok(())
    }

    async fn step_variation(&mut self, variation: Variation) -> Result<(), Stop> {
        self.begin(
            "7",
            &format!(
                "{}. An easier gear (0.7) and back. FTMS is not written.",
                variation.describe()
            ),
        );
        self.go_on(ENTER).await?;
        if variation == Variation::A {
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
        self.try_gear("7", 0.7, Some(variation)).await?;
        self.end("7");
        Ok(())
    }

    async fn step_leave(&mut self) -> Result<(), Stop> {
        self.begin(
            "8",
            "leaving. Feet still: the neutral gear, and the trainer's release.",
        );
        // Whatever is typed, this is where the trial goes.
        self.go_on(ENTER).await?;
        if !self.leave().await {
            return Err(Stop::Failed("the way out did not all arrive".to_owned()));
        }
        let left = self.what_is_left(true);
        self.say(format!("  {left}"));
        self.end("8");
        Ok(())
    }

    /// The gear to leave the trainer with: neutral if it was found right, else the easiest
    /// that was. None that nobody has pedalled.
    fn way_out_gear(&self) -> Option<Ratio> {
        let neutral = self.neutral.filter(|gear| self.right.contains(gear));
        neutral.or_else(|| self.right.iter().min().copied())
    }

    /// The way out, if the legs come to rest: a gear that was found right, and the release the
    /// app has ([`TrainerControl::release`]). If they do not, nothing is written. Whether all
    /// of it was told.
    async fn leave(&mut self) -> bool {
        if !self.has_written {
            return true;
        }
        self.is_leaving = true;
        self.guard.rest();
        self.say(format!(
            "{STOP}. Leaving: keep your feet still until it says what the trainer has."
        ));
        let is_told = tokio::time::timeout(WAY_OUT, self.tell_way_out()).await;
        let is_told = is_told.unwrap_or(false);
        self.log.entry("left", json!({"all_told": is_told}));
        self.is_leaving = false;
        self.left = Some(is_told);
        is_told
    }

    async fn tell_way_out(&mut self) -> bool {
        // A link that is lost on the way is made once more.
        for _ in 0..2 {
            if self.is_way_out_told().await {
                return true;
            }
            if self.bench.trainer_is_up() {
                break;
            }
        }
        false
    }

    async fn is_way_out_told(&mut self) -> bool {
        if !self.bench.trainer_is_up() {
            self.say(format!(
                "  THE LINK IS DOWN and the trainer may hold the last gear. {PULL} Connecting \
                 again takes up to a minute."
            ));
            if let Err(error) = self.bench.reconnect(&mut self.log).await {
                self.say(format!("  {error}"));
                return false;
            }
        }
        if !self.is_at_rest_to_leave().await {
            return false;
        }
        let mut is_told = true;
        if let (Some(_), Some(gear)) = (self.ratio_told, self.way_out_gear()) {
            let with_tail = self.hello_tail;
            is_told = (self.bench.has_session() || self.hello(with_tail).await.is_ok())
                && self.gear(gear, false).await.is_ok();
            if !self.is_at_rest_to_leave().await {
                return false;
            }
        }
        let level = ControlPointCommand::SetSimulation(SimulationParameters::default()).encode();
        let hex: Vec<String> = level.iter().map(|b| format!("{b:02x}")).collect();
        self.say(format!(
            "  Releasing the trainer the usual way (FTMS: control is asked for [00], then a level \
             road [{}])",
            hex.join(" ")
        ));
        // Nothing was held through FTMS, so it has to be told that something may be.
        self.bench.ftms.assume_held();
        match self.bench.ftms.release().await {
            Ok(released) => {
                self.say(format!("  {}", crate::commands::describe_release(released)));
                is_told
            }
            Err(error) => {
                let error = self.bench.plain(error);
                self.say(format!("  the trainer could not be released: {error}"));
                false
            }
        }
    }

    /// Waits for the legs to rest. If they do not, that is the end, and it says so.
    async fn is_at_rest_to_leave(&mut self) -> bool {
        let is_at_rest = self.rest(REST_TO_LEAVE).await.unwrap_or(false);
        if !is_at_rest {
            self.say(
                "  Your legs are not known to be at rest: NOTHING is written to the trainer while \
                 they may turn.",
            );
        }
        is_at_rest
    }

    async fn switch_off_and_on(&mut self) -> Result<(), Stop> {
        self.is_apart = true;
        self.bench.disconnect().await;
        let answer = self
            .go_on(
                "  Feet still. Switch the trainer off and on again (at its plug), wait for it, \
                 then Enter.",
            )
            .await;
        self.is_apart = false;
        answer?;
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
            "9",
            "feet still. The trainer is connected again and asked for the stored ratio, now and \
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
        self.end("9");
        self.say(
            "\nThe trial is done. The log holds it all. The trainer was greeted again: switch it \
             off and on once more before the next ride.",
        );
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
