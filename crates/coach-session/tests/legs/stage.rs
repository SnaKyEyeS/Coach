//! Plays a scene through the real layers: a [`Session`] with its rig, the hub, the control and
//! the simulated trainer, in simulated time.

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::physics::{RidingParameters, VirtualBike};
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
    Alert, Beginning, RideCommand, RideConfig, RideMode, RideState, Roles, Session, Setup,
    SleepMeter, WallClock,
};
use tokio::time::Instant;

use crate::judge::{is_back, takes};
use crate::scene::{Do, Kind, Opening, RIDES_ON_AT_MOST, Scene, Tells, USUAL_DEVELOPMENT, hills};

/// How long he has ridden when the road changes.
const LEAD_IN: f64 = 35.0;
/// And if he has just begun.
const JUST_BEGUN: f64 = 1.0;
/// How long the other app still has a trainer that it had before the ride.
const KEPT_BEFORE: f64 = 12.0;
/// The same with the easiest and the hardest gear of a bicycle whose own gears are ridden.
const REAL_GEARS: core::ops::RangeInclusive<f64> = 2.1..=9.7;
/// From then on a trainer tells its speed late, if it is one that does. When the first road comes the
/// simulated wheel jumps to the speed of his legs, which no wheel does, and one that told that late would
/// tell of a jump.
const LATE_FROM: f64 = 5.0;
const STEP: Duration = Duration::from_millis(50);

struct Awake;

impl SleepMeter for Awake {
    fn slept(&self) -> Duration {
        Duration::ZERO
    }
}

/// How it all is at one moment.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// In seconds, as everywhere here, from the beginning of the session.
    pub at: f64,
    /// Speed of the trainer's wheel, in m/s.
    pub wheel: f64,
    /// Power and cadence of his legs.
    pub power: f64,
    pub cadence: f64,
    /// His legs drive the wheel.
    pub drives: bool,
    pub is_riding: bool,
    /// What the road or the step asks for here, before any gear.
    pub aim: Option<Load>,
    /// Ratio of the virtual gear.
    pub gear: Option<f64>,
    /// Another app has the trainer, the trainer has said so, and its link has been up since.
    pub is_taken: bool,
    pub is_linked: bool,
    /// Nobody else has it, whether that was said or not, and it answers.
    pub is_ours: bool,
    pub says_taken: bool,
    pub says_silent: bool,
}

/// What came of a scene.
#[derive(Debug)]
pub struct Seen {
    pub looks: Vec<Look>,
    /// Every load that the trainer has had.
    pub loads: Vec<(f64, Option<Load>, f64)>,
    /// When it was asked for control.
    pub asked: Vec<f64>,
    /// When the road changed.
    pub road_at: f64,
    /// When all was well again.
    pub well_at: f64,
}

type Failure = Box<dyn core::error::Error + Send + Sync>;

struct Stage<'a> {
    scene: &'a Scene,
    sim: SimTransport,
    session: Session,
    begun: Instant,
    looks: Vec<Look>,
    rests: bool,
    soft: Option<f64>,
    /// A person does what he does when he sprints or eases off, and not what the brake takes.
    pushes: Option<f64>,
    /// Another app has the trainer; whether that was said on the link that there is now.
    taken: Option<bool>,
    fights_back: Option<f64>,
    /// When it takes it back next, and how many requests it has seen.
    strikes_at: Option<f64>,
    seen: usize,
    /// The trainer has had something of ours since it was last lost or known to be taken.
    is_ours: bool,
    /// The next orders are not answered until then.
    unheard_until: f64,
    shifted_at: f64,
    /// Where the slope changes, in metres, on a course.
    changes: f64,
}

fn stretch(metres: f64, percent: f32) -> (Metres, GradePercent) {
    (Metres(metres), GradePercent(percent))
}

/// The road of a scene, changing where he is after so many seconds.
fn course(scene: &Scene, seconds: f64) -> Result<Course, Failure> {
    if !scene.chain.is_empty() {
        let stretches = hills(scene.phase as u64).into_iter();
        let stretches: Vec<_> = stretches
            .map(|(long, slope)| stretch(long, slope))
            .collect();
        return Ok(Course::from_gradients(&stretches)?);
    }
    let (from, to) = scene.road;
    let mut bike = VirtualBike::new(RidingParameters::default());
    let power = Watts::rounded(scene.rider.watts);
    bike.advance(power, GradePercent(from), Duration::from_secs_f64(seconds));
    let metres = bike.distance().0.max(10.0);
    Ok(Course::from_gradients(&[
        stretch(metres, from),
        stretch(8000.0, to),
    ])?)
}

fn mode(scene: &Scene, ftp: Watts, lead_in: f64) -> Result<RideMode, Failure> {
    let half_an_hour = |target| Step::new(Duration::from_secs(1800), target);
    let resolve = |workout: Workout| workout.resolve(ftp, &Limits::default());
    Ok(match scene.kind {
        Kind::Erg => RideMode::workout(resolve(
            Workout::new("steps")
                .step(half_an_hour(Target::percent(100.0)))
                .step(half_an_hour(Target::percent(120.0))),
        )?),
        Kind::FreeStep => RideMode::workout(resolve(
            Workout::new("free")
                .step(half_an_hour(Target::FreeRide))
                .step(half_an_hour(Target::percent(100.0))),
        )?)
        .along(Arc::new(course(scene, lead_in)?)),
        Kind::Virtual | Kind::Real if !scene.chain.is_empty() => {
            RideMode::route(Arc::new(course(scene, lead_in)?))
        }
        Kind::Virtual | Kind::Real => RideMode::slope(GradePercent(scene.road.0)),
        Kind::RaceVirtual | Kind::RaceReal => {
            let course = course(scene, lead_in)?;
            let preset = Preset {
                level: FieldLevel::Easier,
                temper: Temper::Mixed,
            };
            let plan = preset.plan(7, &Laps::new(&course, 1), 3);
            RideMode::race(plan.resolve(ftp, 70.0, &course)?, Arc::new(course))
        }
    })
}

/// A wheel that is held until this many seconds of the ride.
fn a_wheel_until(lost_at: f64) -> PlayedShelter {
    PlayedShelter::new([(0.0, 0.35), (lost_at, 0.35), (lost_at + 0.7, 0.0)])
}

/// Plays it. Everything is as in the app but for the radio, the trainer and the person.
///
/// # Errors
/// If it cannot even begin.
pub async fn play(scene: &Scene) -> Result<Seen, Failure> {
    let is_steady = scene.opening == Opening::Steady;
    let road_at = scene.phase + if is_steady { LEAD_IN } else { JUST_BEGUN };
    // What happens before the change of slope needs its time, too.
    let road_at = road_at.max(-scene.after_the_road + scene.phase);

    let sim = SimTransport::new(3).with_one_gear();
    sim.set_plant(RoadPlantConfig {
        development: if scene.kind.has_gears() {
            scene.development
        } else {
            USUAL_DEVELOPMENT
        },
        gain: scene.brake.times,
        lag: scene.brake.lag,
        flywheel: scene.trainer.flywheel,
        power: scene.rider.watts,
        strength: 110.0,
        ..RoadPlantConfig::default()
    });
    let speedometer = match scene.trainer.tells {
        Tells::Its | Tells::Nothing => Speedometer::Right,
        Tells::Zero => Speedometer::Stuck(0.0),
        Tells::Two => Speedometer::Stuck(2.0),
        Tells::Times(times) => Speedometer::Times(times),
        Tells::Late(_) => Speedometer::Right,
    };
    sim.set_speedometer(TRAINER, speedometer);
    sim.hush(
        TRAINER,
        Capability::Speed,
        scene.trainer.tells == Tells::Nothing,
    );
    let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
    let mut scan = hub.scan().await?;
    for _ in 0..3 {
        hub.remember(found(&scan.recv().await.ok_or("nothing there")?));
    }
    tokio::time::sleep(Duration::from_millis(100)).await;

    // In memory where there is a place for it: a pause is written through to the disk.
    let memory = std::path::Path::new("/dev/shm");
    let root = match tempfile::tempdir_in(memory) {
        Ok(root) => root,
        Err(_) => tempfile::tempdir()?,
    };
    let ftp = Watts::rounded(scene.rider.watts);
    let moments = moments(scene);
    let lost = moments.iter().find(|(_, what)| *what == Do::LoseTheWheel);
    let config = RideConfig {
        weight_kg: Some(70.0),
        ftp: Some(ftp),
        gears: scene.kind.has_gears().then(GearsConfig::default),
        shelter: lost.map_or_else(PlayedShelter::default, |(at, _)| {
            a_wheel_until(if scene.chain.is_empty() {
                road_at + at
            } else {
                *at
            })
        }),
        ..RideConfig::default()
    };
    let mode = mode(scene, ftp, road_at)?;
    let changes = mode.course().and_then(|course| course.points().get(1));
    let changes = changes.map_or(0.0, |point| point.distance.0);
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
    if !is_steady {
        sim.set_cadence(0.0);
    }
    if scene.opening == Opening::FromAStandstill {
        tokio::time::sleep(Duration::from_secs(300)).await;
    }
    if scene.opening == Opening::TakenBeforeTheSession {
        take(&sim, true);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let session = Session::start(&hub, setup).await?;
    let mut stage = Stage {
        scene,
        sim,
        session,
        begun: Instant::now(),
        looks: Vec::new(),
        rests: !is_steady,
        soft: None,
        pushes: None,
        taken: None,
        fights_back: None,
        strikes_at: None,
        seen: 0,
        is_ours: true,
        unheard_until: 0.0,
        shifted_at: 0.0,
        changes,
    };
    if !is_steady {
        tokio::time::sleep(Duration::from_secs(1)).await;
        match scene.opening {
            Opening::TakenBeforeTheSession => {
                (stage.taken, stage.is_ours) = (Some(false), false);
            }
            Opening::TakenBeforeTheRide => {
                stage.act(&Do::Take { says: true });
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            Opening::Steady | Opening::JustBegun | Opening::FromAStandstill => {}
        }
        stage.begun = Instant::now();
        stage.act(&Do::Press(RideCommand::Start));
        stage.act(&Do::Ride);
    }
    let seen = stage.run(moments, road_at).await;
    drop(hub);
    Ok(seen)
}

/// Everything that is to happen, by its time from the change of slope.
fn moments(scene: &Scene) -> Vec<(f64, Do)> {
    let mut moments = Vec::new();
    let first = scene.after_the_road;
    let two = [(first, &scene.first), (first + scene.apart, &scene.second)];
    let chain = scene.chain.iter().map(|(at, event)| (*at, event));
    let is_chain = !scene.chain.is_empty();
    let two = two.into_iter().filter(|_| !is_chain);
    for (at, event) in two.chain(chain) {
        let timeline = event.timeline.iter();
        moments.extend(timeline.map(|(after, what)| (at + after, what.clone())));
    }
    // In the order of time; at one moment what is of the first event goes first.
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    moments
}

fn take(sim: &SimTransport, says: bool) {
    if says {
        sim.revoke_control(TRAINER);
    } else {
        sim.take_control_silently(TRAINER);
    }
    sim.refuse_control(TRAINER, u32::MAX);
    sim.drop_load();
}

impl Stage<'_> {
    fn now(&self) -> f64 {
        self.begun.elapsed().as_secs_f64()
    }

    async fn run(mut self, moments: Vec<(f64, Do)>, road_at: f64) -> Seen {
        let lead = moments.first().map_or(0.0, |(at, _)| at.min(0.0));
        let mut kept_until = (self.taken.is_some()).then_some(KEPT_BEFORE);
        if let Some(gears) = self.scene.rider.stays {
            self.until(0.5, &mut kept_until).await;
            self.act(&Do::Press(RideCommand::Shift(gears)));
        }
        let (from, to) = self.scene.road;
        let is_chain = !self.scene.chain.is_empty();
        let on_a_slope = matches!(self.scene.kind, Kind::Virtual | Kind::Real) && !is_chain;
        let road_at = if is_chain {
            0.0
        } else if on_a_slope || self.scene.kind == Kind::Erg {
            self.until(road_at + lead, &mut kept_until).await;
            road_at
        } else {
            // Where the course has it.
            while !self.is_near(-lead) && self.now() < road_at + 60.0 {
                self.step(&mut kept_until).await;
            }
            self.now() - lead
        };
        let mut moments: Vec<_> = moments
            .into_iter()
            .map(|(at, what)| (road_at + at, what))
            .collect();
        if on_a_slope && (from - to).abs() > 0.0 {
            let change = Do::Press(RideCommand::AdjustSlope(to - from));
            let place = moments.partition_point(|(at, _)| *at < road_at);
            moments.insert(place, (road_at, change));
        }
        for (at, what) in moments {
            self.until(at, &mut kept_until).await;
            self.act(&what);
        }
        self.until(self.now() + 0.5, &mut kept_until).await;
        if let Some(until) = kept_until {
            self.until(until, &mut kept_until).await;
        }
        let well_at = self.now();
        self.make_well();
        while self.now() < well_at + self.scene.rides_on
            || (self.now() < well_at + RIDES_ON_AT_MOST && !self.is_loaded())
        {
            self.step(&mut None).await;
            // By hand he has to go on by hand, also if it was a pause for want of the trainer.
            if self.now() > well_at + 5.0 && !self.is_riding() {
                self.act(&Do::Press(RideCommand::Resume));
            }
        }
        let seconds = |at: Instant| at.saturating_duration_since(self.begun).as_secs_f64();
        let loads = self.sim.loads().into_iter();
        let seen = Seen {
            loads: loads
                .map(|Held { at, load, wheel }| (seconds(at), load, wheel))
                .collect(),
            asked: self
                .sim
                .asked_for_control(TRAINER)
                .into_iter()
                .map(seconds)
                .collect(),
            looks: self.looks,
            road_at,
            well_at,
        };
        self.session.send(RideCommand::Discard);
        let _ = self.session.outcome().await;
        seen
    }

    /// Whether the change of slope is so many seconds ahead, or behind.
    fn is_near(&self, seconds: f64) -> bool {
        let snapshot = self.session.snapshot();
        let Some(course) = &snapshot.course else {
            return true;
        };
        let speed = f64::from(snapshot.speed.unwrap_or_default().0);
        let there = snapshot.race.as_ref().map(|race| race.place);
        let there = there.or(snapshot.distance).unwrap_or(Metres(0.0));
        let ahead = there.0 + speed * seconds;
        let (from, to) = self.scene.road;
        if (from - to).abs() < f32::EPSILON {
            return self.now() >= self.scene.phase + LEAD_IN;
        }
        let has_changed = (course.gradient.0 - from).abs() > 0.05;
        has_changed || ahead >= self.changes
    }

    async fn until(&mut self, at: f64, kept_until: &mut Option<f64>) {
        while self.now() < at - 1e-6 {
            self.step(kept_until).await;
        }
    }

    async fn step(&mut self, kept_until: &mut Option<f64>) {
        tokio::time::sleep(STEP).await;
        let now = self.now();
        if kept_until.take_if(|until| *until <= now).is_some() {
            self.act(&Do::LetGo);
        }
        self.strike(now);
        self.answer_the_brake(now);
        if let Tells::Late(seconds) = self.scene.trainer.tells
            && now >= LATE_FROM
        {
            self.sim
                .set_speedometer(TRAINER, Speedometer::Late(seconds));
        }
        self.look(now);
        self.shift(now);
    }

    /// The other app takes back what Coach got.
    fn strike(&mut self, now: f64) {
        let Some(after) = self.fights_back else {
            return;
        };
        let asked = self.sim.asked_for_control(TRAINER).len();
        if asked > self.seen {
            self.seen = asked;
            self.strikes_at.get_or_insert(now + after);
        }
        if self.strikes_at.take_if(|at| *at <= now).is_some() {
            self.sim.revoke_control(TRAINER);
            self.sim.drop_load();
            self.is_ours = false;
        }
    }

    /// What a person gives: as much as it takes to turn as he likes to, within half a second or so, and not
    /// to the watt.
    fn answer_the_brake(&mut self, now: f64) {
        let is_riding = !self.rests && self.soft.is_none();
        if !self.scene.rider.is_a_person || !is_riding {
            return;
        }
        let (power, cadence) = self.sim.legs();
        let wheel = f64::from(self.sim.wheel_speed().0);
        let brakes = takes(self.sim.load(), wheel) * self.scene.brake.times;
        let likes = 85.0 + 2.5 * ((1.1 * now).sin() + (2.9 * now).sin());
        let most = self.scene.rider.watts;
        // A stop is left with some strength.
        let least = if wheel < 3.0 { 0.6 * most } else { 5.0 };
        let wants = (brakes + 12.0 * (likes - cadence)).clamp(least, most);
        let pushes = self.pushes.unwrap_or(power + (wants - power) * 0.1);
        self.sim.set_effort(pushes);
    }

    /// He keeps his cadence, if he is one who does.
    fn shift(&mut self, now: f64) {
        let is_idle = self.rests || self.soft.is_some() || self.scene.rider.stays.is_some();
        if is_idle || now - self.shifted_at < 3.0 || !self.is_riding() {
            return;
        }
        let (_, cadence) = self.sim.legs();
        let wheel = f64::from(self.sim.wheel_speed().0);
        let by = match cadence {
            rpm if rpm > 98.0 => 1,
            rpm if rpm < 72.0 => -1,
            _ => return,
        };
        self.shifted_at = now;
        if self.scene.kind.has_gears() {
            self.session.send(RideCommand::Shift(by));
        } else {
            // As far as his chainrings and sprockets go.
            let turn = wheel / cadence.max(1.0) * 60.0;
            let ratio = if by > 0 { 1.1 } else { 1.0 / 1.1 };
            if REAL_GEARS.contains(&(turn * ratio)) {
                self.sim.shift_the_bicycle(ratio);
            }
        }
    }

    /// Whether he has all of his load again.
    fn is_loaded(&self) -> bool {
        self.looks
            .last()
            .is_some_and(|look| is_back(self.scene, look, self.sim.load()) > 0.95)
    }

    fn is_riding(&self) -> bool {
        self.session.snapshot().state == RideState::Riding
    }

    fn look(&mut self, now: f64) {
        self.is_ours |= self.sim.load().is_some();
        let snapshot = self.session.snapshot();
        let wheel = f64::from(self.sim.wheel_speed().0);
        let (power, cadence) = self.sim.legs();
        // Nobody gives more than the few watts of the drivetrain to a freewheel: with more than
        // that he drives it, whatever his cadence may look like.
        let runs_ahead = self
            .soft
            .is_some_and(|rpm| wheel / self.metres() * 60.0 > rpm + 1.0 && power < 15.0);
        let says = |what: fn(&Alert) -> bool| snapshot.alerts.iter().any(what);
        self.looks.push(Look {
            at: now,
            wheel,
            power,
            cadence,
            drives: !self.rests && !runs_ahead,
            is_riding: snapshot.state == RideState::Riding,
            aim: snapshot.resistance.and_then(|resistance| resistance.aim),
            gear: snapshot.gears.map(|status| status.gear.ratio()),
            is_taken: self.taken == Some(true) && self.sim.is_connected(TRAINER),
            is_linked: self.sim.is_connected(TRAINER),
            is_ours: self.is_ours && now > self.unheard_until,
            says_taken: says(|alert| *alert == Alert::TrainerTaken),
            says_silent: says(|alert| matches!(alert, Alert::TrainerNotObeying { .. })),
        });
    }

    /// What a turn of the cranks makes, in virtual gears.
    fn metres(&self) -> f64 {
        if self.scene.kind.has_gears() {
            self.scene.development
        } else {
            USUAL_DEVELOPMENT
        }
    }

    fn act(&mut self, what: &Do) {
        let sim = &self.sim;
        match what {
            Do::Press(command) => self.session.send(command.clone()),
            Do::Rest => {
                self.rests = true;
                self.soft = None;
                sim.set_cadence(0.0);
            }
            Do::Ride => {
                self.pushes = None;
                sim.set_effort(self.scene.rider.watts);
                if core::mem::take(&mut self.rests) || self.soft.take().is_some() {
                    self.soft = None;
                    sim.set_cadence(85.0);
                }
            }
            Do::Soft(rpm, watts) => {
                self.rests = false;
                self.soft = Some(*rpm);
                sim.pedal_softly(*rpm, *watts);
            }
            Do::Push(watts) => {
                self.pushes = Some(*watts);
                sim.set_effort(*watts);
            }
            Do::Count(rpm) => sim.miscount(*rpm),
            Do::Hush(name, what, is_hushed) => {
                let never = self.scene.trainer.tells == Tells::Nothing;
                let is_hushed = *is_hushed || (*what == Capability::Speed && never);
                sim.hush(name, *what, is_hushed);
            }
            Do::Silent(is_silent) => {
                for name in [TRAINER, PEDALS] {
                    sim.mute(name, *is_silent);
                }
            }
            Do::Drop => {
                self.is_ours = false;
                sim.fail_connects(TRAINER, u32::MAX);
                sim.drop_link(TRAINER);
                sim.drop_load();
                // Whoever has it now, nobody has said so on the next link.
                self.taken = self.taken.map(|_| false);
            }
            Do::Back => sim.fail_connects(TRAINER, 0),
            Do::Take { says } => {
                self.taken = Some(*says && sim.is_connected(TRAINER));
                // If nobody says so he should not have to wait for long.
                self.is_ours = !says;
                take(sim, *says);
            }
            Do::FightsBack(after) => {
                if self.taken.is_some() {
                    sim.refuse_control(TRAINER, 0);
                    self.fights_back = Some(*after);
                    self.seen = sim.asked_for_control(TRAINER).len();
                }
            }
            Do::LetGo => {
                self.taken = None;
                self.fights_back = None;
                self.strikes_at = None;
                sim.refuse_control(TRAINER, 0);
            }
            Do::Refuse => {
                sim.answer_next(
                    TRAINER,
                    coach_core::codec::ftms::ResultCode::InvalidParameter,
                );
            }
            Do::Ignore(count) => {
                // Each of them is waited for.
                self.unheard_until = self.begun.elapsed().as_secs_f64() + 6.0 * f64::from(*count);
                sim.ignore_writes(TRAINER, *count);
            }
            Do::Late(seconds) => {
                sim.delay_responses(TRAINER, Duration::from_secs_f64(*seconds));
            }
            // It was planned with the ride.
            Do::LoseTheWheel => {}
        }
    }

    /// Whatever is still amiss is over.
    fn make_well(&mut self) {
        for what in [
            Do::Count(None),
            Do::Hush(PEDALS, Capability::Power, false),
            Do::Hush(PEDALS, Capability::Cadence, false),
            Do::Hush(TRAINER, Capability::Cadence, false),
            Do::Hush(TRAINER, Capability::Speed, false),
            Do::Silent(false),
            Do::Back,
            Do::LetGo,
            Do::Late(0.02),
            Do::Ride,
        ] {
            self.act(&what);
        }
        self.sim.ignore_writes(TRAINER, 0);
        if !self.is_riding() {
            self.act(&Do::Press(RideCommand::Resume));
        }
    }
}
