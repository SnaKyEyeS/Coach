//! A stage and a judge apart from those of the matrix: any road, any trainer, any timeline.
use std::sync::Arc;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::race::laps::Laps;
use coach_core::race::presets::{FieldLevel, Preset, Temper};
use coach_core::road_load::PlayedShelter;
use coach_core::sample::Capability;
use coach_core::units::{GradePercent, Metres, Watts};
use coach_core::workout::{Limits, Step, Target, Workout};
use coach_devices::control::Load;
use coach_devices::hub::{DeviceHub, HubOptions, found};
use coach_devices::transport::sim::{Held, PEDALS, SimTransport, Speedometer, TRAINER};
use coach_record::store::RideStore;
use coach_session::{
    Beginning, RideCommand, RideConfig, RideMode, RideState, Roles, Session, Setup, SleepMeter,
    WallClock,
};
use tokio::time::Instant;

use crate::scene::Do;

const STEP: Duration = Duration::from_millis(50);
pub const G: f64 = 9.806_65;
struct Awake;
impl SleepMeter for Awake {
    fn slept(&self) -> Duration {
        Duration::ZERO
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Erg,
    Virtual,
    Real,
    RaceVirtual,
    RaceReal,
}
impl Kind {
    pub fn gears(self) -> bool {
        matches!(self, Kind::Virtual | Kind::RaceVirtual)
    }
    pub fn race(self) -> bool {
        matches!(self, Kind::RaceReal | Kind::RaceVirtual)
    }
}

#[derive(Debug, Clone)]
pub struct Trip {
    pub kind: Kind,
    /// Percent, or metres and percent.
    pub slope: f32,
    pub course: Vec<(f64, f32)>,
    /// Seconds and percent of his FTP; none is a free ride, in virtual gears.
    pub steps: Vec<(f64, f64)>,
    pub ftp: i16,
    pub watts: f64,
    pub plant: RoadPlantConfig,
    pub meter: Option<Speedometer>,
    /// Gears above the first, and stays there; else shifts for the cadence.
    pub stays: Option<i8>,
    pub standing: bool,
    pub shelter: Option<Vec<(f64, f64)>>,
    pub acts: Vec<(f64, Do)>,
    pub seconds: f64,
    pub seed: u64,
    /// A person: he gives what it takes to turn at this cadence, up to so many watts.
    pub holds: Option<(f64, f64)>,
    /// By so many rpm his cadence wanders, as a person's does.
    pub wobbles: f64,
    /// When the trainer drops what it holds, by itself: it says nothing and goes on taking orders.
    pub drops: Vec<f64>,
    /// A race goes round its course, after so many neutral metres; without it from one end to the
    /// other.
    pub loop_after: Option<u32>,
    /// From then on the trainer tells its speed like this; none if it does not.
    pub tells: Vec<(f64, Option<Speedometer>)>,
    /// The pedals measure whole turns: 0 W until the first one has ended, and the last one again for three
    /// seconds after his legs have stopped.
    pub by_the_turn: bool,
    /// From then on he keeps this cadence, with so many watts at most, in place of what he `holds`.
    pub then: Vec<(f64, (f64, f64))>,
    /// What earlier rides have shown the trainer's flywheel to weigh at most, in kg, right or wrong.
    pub remembers: Option<f64>,
    /// So many seconds he stands on the trainer with the ride open before he starts it.
    pub waits: f64,
}
pub fn plant(flywheel: f64) -> RoadPlantConfig {
    RoadPlantConfig {
        flywheel,
        strength: 110.0,
        ..RoadPlantConfig::default()
    }
}
impl Trip {
    pub fn new(kind: Kind, slope: f32, watts: f64, flywheel: f64) -> Self {
        Self {
            kind,
            slope,
            course: vec![],
            steps: vec![],
            ftp: 250,
            watts,
            plant: plant(flywheel),
            meter: Some(Speedometer::Right),
            stays: None,
            standing: false,
            shelter: None,
            acts: vec![],
            seconds: 90.0,
            seed: 3,
            holds: None,
            wobbles: 0.0,
            drops: vec![],
            loop_after: None,
            tells: vec![],
            by_the_turn: false,
            then: vec![],
            remembers: None,
            waits: 1.0,
        }
    }
    pub fn act(mut self, at: f64, what: Do) -> Self {
        self.acts.push((at, what));
        self
    }
    pub fn acts(mut self, at: f64, what: &[(f64, Do)]) -> Self {
        for (after, w) in what {
            self.acts.push((at + after, w.clone()));
        }
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub at: f64,
    pub wheel: f64,
    pub power: f64,
    pub cadence: f64,
    pub drives: bool,
    pub riding: bool,
    pub aim: Option<Load>,
    pub gear: Option<f64>,
    pub linked: bool,
    pub taken: bool,
}
#[derive(Debug)]
pub struct Seen {
    pub looks: Vec<Look>,
    pub loads: Vec<(f64, Option<Load>, f64)>,
    /// When a race began: at its start, or when the flag dropped.
    pub began: Option<f64>,
}

/// Watts of a load at this speed of the wheel for a trainer of 80 kg.
pub fn takes(load: Option<Load>, v: f64, gain: f64) -> f64 {
    match load {
        None => 0.0,
        Some(Load::Power(w)) => w.as_f64(),
        Some(Load::Level(l)) => f64::from(l.as_percent()),
        Some(Load::Road(r)) => {
            let s = f64::from(r.grade.0).min(16.0) / 100.0 + f64::from(r.rolling_resistance);
            gain * (80.0 * G * s + 0.5 * f64::from(r.wind_resistance) * v * v).max(0.0) * v
        }
    }
}
/// What the road of the bicycle takes in that gear.
pub fn whole(l: &Look, dev: f64) -> f64 {
    match (l.aim, l.gear) {
        (Some(Load::Road(r)), Some(ratio)) => {
            let k = ratio * 2.136 / dev;
            let v = l.wheel * k;
            let f = 80.0 * G * (f64::from(r.grade.0) / 100.0 + f64::from(r.rolling_resistance))
                + 0.5 * f64::from(r.wind_resistance) * v * v;
            (f.max(0.0) * v / 0.976).min(
                80.0 * G * 0.18 * l.wheel
                    + 0.5 * f64::from(r.wind_resistance) * k * k * k * l.wheel.powi(3),
            )
        }
        (aim, _) => takes(aim, l.wheel, 1.0),
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Verdict {
    pub one: (f64, f64),
    pub sec: (f64, f64),
    pub gone: (f64, f64),
    pub half: (f64, f64),
    pub over: (f64, f64),
}
impl core::fmt::Display for Verdict {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "one {:4.0} W @{:5.1} | 1 s {:4.0} W @{:5.1} | gone {:4.1} s @{:5.1} | under half {:4.1} s @{:5.1} | over road {:4.0} W @{:5.1}",
            self.one.0,
            self.one.1,
            self.sec.0,
            self.sec.1,
            self.gone.0,
            self.gone.1,
            self.half.0,
            self.half.1,
            self.over.0,
            self.over.1
        )
    }
}
fn see(m: &mut (f64, f64), v: f64, at: f64) {
    if v > m.0 {
        *m = (v, at);
    }
}

pub fn judge(ride: &Trip, seen: &Seen, from: f64) -> Verdict {
    let mut v = Verdict::default();
    let gain = ride.plant.gain;
    let mut before = None;
    for &(at, load, wheel) in &seen.loads {
        if at >= from {
            see(
                &mut v.one,
                takes(load, wheel, gain) - takes(before, wheel, gain),
                at,
            );
        }
        before = load;
    }
    let held = |at: f64| {
        seen.loads
            .iter()
            .rev()
            .find(|(t, ..)| *t <= at)
            .and_then(|l| l.1)
    };
    let (mut gone, mut half) = (None, None);
    for l in seen.looks.iter().filter(|l| l.at >= from) {
        let now = takes(held(l.at), l.wheel, gain);
        see(
            &mut v.sec,
            now - takes(held(l.at - 1.0), l.wheel, gain),
            l.at,
        );
        // Where a hill falls as much as the wind holds back some percent of the wind are all of the load:
        // nothing is missed there.
        let slower = Look {
            wheel: 0.97 * l.wheel,
            ..*l
        };
        let all = whole(l, ride.plant.development).min(whole(&slower, ride.plant.development));
        let pedals = l.drives && l.power > 30.0 && l.riding;
        let all_road = all;
        let all = all.min(ride.watts);
        if pedals && all > 60.0 && now < 0.3 * all {
            let s = *gone.get_or_insert(l.at);
            see(&mut v.gone, l.at - s, s);
        } else {
            gone = None;
        }
        if pedals && all > 60.0 && now < 0.5 * all {
            let s = *half.get_or_insert(l.at);
            see(&mut v.half, l.at - s, s);
        } else {
            half = None;
        }
        if all_road > 0.0 && ride.kind != Kind::Erg {
            see(&mut v.over, now - 1.1 * all_road.max(50.0), l.at);
        }
    }
    v
}

type Failure = Box<dyn core::error::Error + Send + Sync>;

pub fn play(ride: &Trip) -> Seen {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    rt.block_on(stage(ride)).unwrap()
}

async fn stage(ride: &Trip) -> Result<Seen, Failure> {
    let sim = SimTransport::new(ride.seed).with_one_gear();
    sim.set_plant(RoadPlantConfig {
        power: ride.watts,
        ..ride.plant
    });
    sim.set_speedometer(TRAINER, ride.meter.unwrap_or(Speedometer::Right));
    let never = ride.meter.is_none();
    sim.hush(TRAINER, Capability::Speed, never);
    if ride.by_the_turn {
        sim.measure_whole_turns(PEDALS);
    }
    let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
    let mut scan = hub.scan().await?;
    for _ in 0..3 {
        hub.remember(found(&scan.recv().await.ok_or("nothing")?));
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    // In memory where there is a place for it, as in `legs`: a Mac has none.
    let root = match tempfile::tempdir_in("/dev/shm") {
        Ok(root) => root,
        Err(_) => tempfile::tempdir()?,
    };
    let ftp = Watts(ride.ftp);
    let course = if ride.course.is_empty() {
        None
    } else {
        let s: Vec<_> = ride
            .course
            .iter()
            .map(|&(m, p)| (Metres(m), GradePercent(p)))
            .collect();
        Some(Course::from_gradients(&s)?)
    };
    let mode = match (ride.kind, course) {
        (Kind::Erg, _) => {
            let mut w = Workout::new("steps");
            for &(s, p) in &ride.steps {
                let target = if p > 0.0 {
                    Target::percent(p)
                } else {
                    Target::FreeRide
                };
                w = w.step(Step::new(Duration::from_secs_f64(s), target));
            }
            RideMode::workout(w.resolve(ftp, &Limits::default())?)
        }
        (Kind::Virtual | Kind::Real, None) => RideMode::slope(GradePercent(ride.slope)),
        (Kind::Virtual | Kind::Real, Some(c)) => RideMode::route(Arc::new(c)),
        (_, c) => {
            let c = c.ok_or("a race needs a course")?;
            let c = if ride.loop_after.is_some() {
                c.repeating()
            } else {
                c
            };
            let laps = Laps::after_a_roll_out(&c, 1, ride.loop_after.unwrap_or(0));
            let plan = Preset {
                level: FieldLevel::Easier,
                temper: Temper::Mixed,
            }
            .plan(ride.seed as u32, &laps, 8);
            RideMode::race(plan.resolve(ftp, 70.0, &c)?, Arc::new(c))
        }
    };
    let has_free_steps = ride.steps.iter().any(|(_, percent)| *percent <= 0.0);
    let mut config = RideConfig {
        weight_kg: Some(70.0),
        ftp: Some(ftp),
        gears: (ride.kind.gears() || has_free_steps).then(GearsConfig::default),
        shelter: ride
            .shelter
            .clone()
            .map_or_else(PlayedShelter::default, PlayedShelter::new),
        ..RideConfig::default()
    };
    config.resistance.trainer.shown_flywheel = ride.remembers;
    let setup = Setup {
        beginning: Beginning::New,
        mode,
        roles: Roles::of(&hub.states().borrow()),
        config,
        wall_clock: WallClock {
            now: "2026-12-26T17:00:00Z".parse()?,
            utc_offset_s: Some(3600),
        },
        sleep: Arc::new(Awake),
        store: RideStore::new(root.path().join("rides")),
    };
    if ride.standing {
        sim.set_cadence(0.0);
        tokio::time::sleep(Duration::from_secs(300)).await;
    }
    let session = Session::start(&hub, setup).await?;
    let mut begun = Instant::now();
    let (mut rests, mut soft): (bool, Option<f64>) = (ride.standing, None);
    if ride.standing {
        tokio::time::sleep(Duration::from_secs_f64(ride.waits)).await;
        begun = Instant::now();
        session.send(RideCommand::Start);
        rests = false;
        sim.set_cadence(85.0);
    }
    let mut acts = ride.acts.clone();
    if let Some(up) = ride.stays {
        acts.push((0.5, Do::Press(RideCommand::Shift(up))));
    }
    acts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acts = acts.into_iter().peekable();
    let mut drops = ride.drops.iter().copied().peekable();
    let mut tells = ride.tells.iter().copied().peekable();
    let (mut looks, mut shifted, mut taken) = (Vec::new(), 0.0, false);
    let mut race_began = None;
    let mut holds = ride.holds;
    let mut then = ride.then.iter().copied().peekable();
    loop {
        let now = begun.elapsed().as_secs_f64();
        if now > ride.seconds {
            break;
        }
        while let Some((_, other)) = then.next_if(|(at, _)| *at <= now + 1e-6) {
            holds = Some(other);
        }
        while drops.next_if(|at| *at <= now + 1e-6).is_some() {
            sim.drop_load();
        }
        while let Some((_, meter)) = tells.next_if(|(at, _)| *at <= now + 1e-6) {
            sim.hush(TRAINER, Capability::Speed, meter.is_none());
            sim.set_speedometer(TRAINER, meter.unwrap_or_default());
        }
        while let Some((_, what)) = acts.next_if(|(at, _)| *at <= now + 1e-6) {
            match &what {
                Do::Press(c) => session.send(c.clone()),
                Do::Rest => {
                    rests = true;
                    soft = None;
                    sim.set_cadence(0.0);
                }
                Do::Ride => {
                    sim.set_effort(ride.watts);
                    if core::mem::take(&mut rests) || soft.take().is_some() {
                        soft = None;
                        sim.set_cadence(85.0);
                    }
                }
                Do::Soft(rpm, w) => {
                    rests = false;
                    soft = Some(*rpm);
                    sim.pedal_softly(*rpm, *w);
                }
                Do::Push(w) => sim.set_effort(*w),
                Do::Count(rpm) => sim.miscount(*rpm),
                Do::Hush(n, c, q) => sim.hush(
                    n,
                    *c,
                    *q || (*c == Capability::Speed && *n == TRAINER && never),
                ),
                Do::Silent(q) => {
                    for n in [TRAINER, PEDALS] {
                        sim.mute(n, *q);
                    }
                }
                Do::Drop => {
                    sim.fail_connects(TRAINER, u32::MAX);
                    sim.drop_link(TRAINER);
                    sim.drop_load();
                }
                Do::Back => sim.fail_connects(TRAINER, 0),
                Do::Take { says } => {
                    taken = true;
                    if *says {
                        sim.revoke_control(TRAINER)
                    } else {
                        sim.take_control_silently(TRAINER)
                    }
                    sim.refuse_control(TRAINER, u32::MAX);
                    sim.drop_load();
                }
                Do::LetGo => {
                    taken = false;
                    sim.refuse_control(TRAINER, 0);
                }
                Do::Refuse => sim.answer_next(
                    TRAINER,
                    coach_core::codec::ftms::ResultCode::InvalidParameter,
                ),
                Do::Ignore(n) => sim.ignore_writes(TRAINER, *n),
                Do::Late(s) => sim.delay_responses(TRAINER, Duration::from_secs_f64(*s)),
                Do::FightsBack(_) | Do::LoseTheWheel => {}
            }
        }
        if let (Some((rpm, most)), false, None) = (holds, rests, soft) {
            let (power, cadence) = sim.legs();
            let t = begun.elapsed().as_secs_f64() + ride.seed as f64;
            let rpm = rpm + ride.wobbles * 0.5 * ((t * 1.1).sin() + (t * 2.9).sin());
            let wheel = f64::from(sim.wheel_speed().0);
            let brakes = takes(sim.load(), wheel, ride.plant.gain).max(ride.plant.friction * wheel);
            // Legs answer within half a second or so, and not to the watt.
            let wants = (brakes + 12.0 * (rpm - cadence)).clamp(5.0, most);
            let wants = if wheel < 3.0 { most.min(200.0) } else { wants };
            sim.set_effort(if wheel < 3.0 {
                wants
            } else {
                power + (wants - power) * 0.1
            });
        }
        tokio::time::sleep(STEP).await;
        let now = begun.elapsed().as_secs_f64();
        let snap = session.snapshot();
        if race_began.is_none() && snap.race.as_ref().is_some_and(|race| race.began.is_some()) {
            race_began = Some(now);
        }
        let wheel = f64::from(sim.wheel_speed().0);
        let (power, cadence) = sim.legs();
        let ahead = soft
            .is_some_and(|rpm| wheel / ride.plant.development * 60.0 > rpm + 1.0 && power < 15.0);
        looks.push(Look {
            at: now,
            wheel,
            power,
            cadence,
            drives: !rests && !ahead && power > 0.0,
            riding: snap.state == RideState::Riding,
            aim: snap.resistance.and_then(|r| r.aim),
            gear: snap.gears.map(|s| s.gear.ratio()),
            linked: sim.is_connected(TRAINER),
            taken,
        });
        if !rests
            && soft.is_none()
            && ride.stays.is_none()
            && now - shifted >= 3.0
            && snap.state == RideState::Riding
            && ride.kind != Kind::Erg
        {
            let by = if cadence > 98.0 {
                1
            } else if cadence < 72.0 {
                -1
            } else {
                0
            };
            if by != 0 {
                shifted = now;
                if ride.kind.gears() {
                    session.send(RideCommand::Shift(by));
                } else {
                    let turn = wheel / cadence.max(1.0) * 60.0;
                    let r = if by > 0 { 1.1 } else { 1.0 / 1.1 };
                    if (2.1..=9.7).contains(&(turn * r)) {
                        sim.shift_the_bicycle(r);
                    }
                }
            }
        }
    }
    let s = |at: Instant| {
        if at < begun {
            -(begun - at).as_secs_f64()
        } else {
            (at - begun).as_secs_f64()
        }
    };
    let loads = sim
        .loads()
        .into_iter()
        .map(|Held { at, load, wheel }| (s(at), load, wheel))
        .collect();
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
    drop(hub);
    Ok(Seen {
        looks,
        loads,
        began: race_began,
    })
}

pub fn table(ride: &Trip, seen: &Seen, from: f64, to: f64) -> String {
    let mut out =
        vec!["      s   km/h | legs W  rpm |  aim% gear | grade  wind      W | road W".to_owned()];
    let mut loads = seen.loads.iter().peekable();
    let mut held = None;
    for (i, l) in seen.looks.iter().enumerate() {
        let mut new = false;
        while let Some((_, load, _)) = loads.next_if(|(at, ..)| *at <= l.at) {
            held = *load;
            new = true;
        }
        if !(from..=to).contains(&l.at) || !(new || i % 20 == 0) {
            continue;
        }
        let what = match held {
            None => "   nothing   ".to_owned(),
            Some(Load::Road(r)) => format!("{:6.2} {:5.2}", r.grade.0, r.wind_resistance),
            Some(x) => format!("{x:?}"),
        };
        let aim = match l.aim {
            Some(Load::Road(r)) => f64::from(r.grade.0),
            Some(Load::Power(w)) => w.as_f64(),
            _ => f64::NAN,
        };
        out.push(format!(
            "{:7.2} {:6.1} | {:6.0} {:4.0} | {:5.1} {:4.2} | {what} {:6.0} | {:6.0}{}{}{}",
            l.at,
            l.wheel * 3.6,
            l.power,
            l.cadence,
            aim,
            l.gear.unwrap_or(f64::NAN),
            takes(held, l.wheel, ride.plant.gain),
            whole(l, ride.plant.development),
            if new { " <" } else { "" },
            if l.linked { "" } else { " no link" },
            if l.riding { "" } else { " not riding" }
        ));
    }
    out.join("\n")
}

pub fn play_all(rides: &[Trip]) -> Vec<(Seen, Verdict)> {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<(Seen, Verdict)>>> =
        Mutex::new((0..rides.len()).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(r) = rides.get(i) else { break };
                    let seen = play(r);
                    let v = judge(r, &seen, 1.0);
                    out.lock().unwrap()[i] = Some((seen, v));
                }
            });
        }
    });
    out.into_inner()
        .unwrap()
        .into_iter()
        .map(|x| x.unwrap())
        .collect()
}
