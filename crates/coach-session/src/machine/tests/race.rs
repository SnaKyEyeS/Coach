//! A race in a ride: the rider among simulated others, from the start to long after the line.

use coach_core::race::events::EventKind;
use coach_core::race::hold::Stance;
use coach_core::race::laps::Laps;
use coach_core::race::presets::{FieldLevel, Preset, Temper};
use coach_core::race::race::Race;
use coach_core::race::resolve::ResolvedRace;
use coach_core::race::result::RiderId;
use coach_record::journal::{JournalReader, JournalWriter};

use super::shelter::Outcome;
use super::*;
use crate::snapshot::{RaceStage, RaceStatus};

mod load;

const FTP: Watts = Watts(200);
const WEIGHT: f32 = 70.0;

/// A lap of 1500 m with a climb and a descent in it.
fn hills() -> Outcome<Course> {
    let stretches = [(500.0, 0.0), (400.0, 4.0), (400.0, -4.0), (200.0, 0.0)];
    let stretches = stretches.map(|(metres, percent)| (Metres(metres), GradePercent(percent)));
    Ok(Course::from_gradients(&stretches)?)
}

fn flat(metres: f64) -> Outcome<Course> {
    Ok(Course::from_gradients(&[(
        Metres(metres),
        GradePercent(0.0),
    )])?)
}

/// So many riders of an easy race on this course.
fn race(course: Course, laps: u32, riders: u32, seed: u32) -> Outcome<RideMode> {
    let preset = Preset {
        level: FieldLevel::Easier,
        temper: Temper::Mixed,
    };
    race_of(preset, course, laps, riders, seed)
}

fn race_of(preset: Preset, course: Course, laps: u32, riders: u32, seed: u32) -> Outcome<RideMode> {
    let plan = preset.plan(riders, &Laps::new(&course, laps), seed);
    let race = plan.resolve(FTP, WEIGHT.into(), &course)?;
    Ok(RideMode::race(race, Arc::new(course)))
}

/// Two laps of the hills after 500 neutral metres, against so many riders.
fn after_a_roll_out(riders: u32, seed: u32) -> Outcome<RideMode> {
    let preset = Preset {
        level: FieldLevel::Easier,
        temper: Temper::Mixed,
    };
    let course = hills()?.repeating();
    let race = preset.plan(riders, &Laps::after_a_roll_out(&course, 2, 500), seed);
    let race = race.resolve(FTP, WEIGHT.into(), &course)?;
    Ok(RideMode::race(race, Arc::new(course)))
}

/// Pauses by itself wherever it may.
fn config() -> RideConfig {
    RideConfig {
        ftp: Some(FTP),
        weight_kg: Some(WEIGHT),
        auto_pause: Some(Duration::ZERO),
        ..RideConfig::default()
    }
}

/// Somebody who pedals like a person: never the same twice, by the number that he is told on
/// a wheel, and by himself at what he can hold.
struct Person {
    chance: u64,
    /// How his legs are today, slowly up and down.
    swing: f64,
}

impl Person {
    fn new(seed: u64) -> Self {
        Self {
            chance: seed,
            swing: 0.0,
        }
    }

    /// From 0 to 1 (SplitMix64).
    fn chance(&mut self) -> f64 {
        self.chance = self.chance.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.chance;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn watts(&mut self, race: &RaceStatus) -> f64 {
        self.swing += -self.swing * 0.1 + 0.04 * (self.chance() - 0.5);
        let wants = match race.wheel {
            Some(wheel) => (wheel.power_w + 10.0).min(1.4 * FTP.as_f64()),
            None => 0.9 * FTP.as_f64(),
        };
        wants * (1.0 + self.swing + 0.12 * (self.chance() - 0.5))
    }
}

/// A race ridden by a person on devices that report when they like, with ticks that come when
/// they can.
struct Rider {
    bench: Bench,
    person: Person,
}

impl Rider {
    fn start(mode: &RideMode, seed: u64) -> Outcome<Self> {
        let mut bench = Bench::in_mode(mode.clone(), devices(), Roles::default(), config())?;
        bench.command(RideCommand::Start);
        Ok(Self {
            bench,
            person: Person::new(seed),
        })
    }

    fn status(&self) -> Outcome<Arc<RaceStatus>> {
        Ok(self.bench.machine.snapshot().race.ok_or("no race")?)
    }

    /// A second at a power of his own choice.
    fn ride(&mut self) -> TestResult {
        let status = self.status()?;
        let watts = Watts::rounded(self.person.watts(&status));
        self.second(Some((watts.0, 85.0)));
        Ok(())
    }

    /// A second at this power and cadence; without, the pedals say nothing.
    fn second(&mut self, legs: Option<(i16, f32)>) {
        let from = self.bench.now;
        let at = 100 + (self.person.chance() * 700.0) as u64;
        let mut ticks: Vec<u64> = (0..4)
            .map(|tick| tick * 250 + (self.person.chance() * 200.0) as u64)
            .collect();
        ticks.push(1000);
        let mut is_told = false;
        for tick in ticks {
            if tick >= at && !is_told {
                is_told = true;
                self.bench.now = from + at;
                self.report(legs);
            }
            self.bench.now = from + tick;
            self.bench.input(Input::Tick);
        }
    }

    fn report(&mut self, legs: Option<(i16, f32)>) {
        let Some((watts, rpm)) = legs else { return };
        for (source, share) in [(TRAINER, 0.96), (PEDALS, 1.0)] {
            let has_it = match source {
                TRAINER => self.bench.trainer.is_some(),
                _ => self.bench.pedals.is_some(),
            };
            if has_it {
                let watts = Watts::rounded(f64::from(watts) * share);
                self.bench.sample(source, Reading::Power(watts));
                self.bench.sample(source, Reading::Cadence(Rpm(rpm)));
            }
        }
    }

    /// Rides until this is so, for at most so many seconds.
    fn until(&mut self, seconds: u32, is_so: impl Fn(&RaceStatus) -> bool) -> TestResult {
        for _ in 0..seconds {
            if is_so(self.status()?.as_ref()) {
                return Ok(());
            }
            self.ride()?;
        }
        Err("it does not come".into())
    }

    /// The race to the last bit, with all that the ride keeps of it: a number that is written
    /// out is another one if a single bit of it is.
    fn race(&self) -> String {
        format!("{:?}", self.bench.machine.road)
    }

    fn distance(&self) -> f64 {
        let snapshot = self.bench.machine.snapshot();
        snapshot.distance.unwrap_or_default().0
    }
}

/// The race of the head, ridden again by itself with what the journal says it was given.
fn ridden_again(mode: &RideMode, written: &[Entry], timer: Duration) -> Outcome<Race> {
    let head = RideMachine::new(
        mode.clone(),
        devices(),
        Roles::default(),
        config(),
        Instant(0),
    )?;
    let record = head.race().ok_or("no race")?;
    let course = mode.course().ok_or("no course")?;
    let resolved = ResolvedRace::from(&record);
    let mut race = Race::new(&resolved, course.as_ref().clone(), record.rider.into());
    let (mut at, mut watts) = (Duration::ZERO, Watts(0));
    for entry in written {
        if let Body::RacePower { from_ms, w } = entry.body {
            let from = Duration::from_millis(from_ms);
            race.advance(watts, from.checked_sub(at).ok_or("time runs back")?);
            (at, watts) = (from, Watts(w));
        }
    }
    race.advance(watts, timer.checked_sub(at).ok_or("time runs back")?);
    Ok(race)
}

/// A whole race of two laps by somebody who does everything that people do, and what the ride
/// says of it all the while.
#[test]
fn a_whole_race_on_a_loop() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 6, 3)?;
    let mut rider = Rider::start(&mode, 1)?;
    let start = rider.bench.machine.race().ok_or("no race")?.start_m;
    let course = Arc::clone(mode.course().ok_or("no course")?);
    let (mut before, mut second) = (0.0, 0);
    while rider.status()?.stage != RaceStage::Over && second < 1500 {
        second += 1;
        match second {
            // The pedals are not heard for a moment.
            60..=62 => rider.second(None),
            // He freewheels, and later stops altogether.
            90..=99 | 230..=250 => rider.second(Some((0, 0.0))),
            120..=128 => rider.second(Some((640, 105.0))),
            150 => {
                rider.bench.command(RideCommand::Pause);
                let race = rider.race();
                for _ in 0..30 {
                    rider.second(Some((180, 85.0)));
                    assert_eq!(rider.race(), race);
                    assert_eq!(rider.bench.state(), RideState::Paused(PauseCause::Rider));
                }
                rider.bench.command(RideCommand::Resume);
            }
            _ => rider.ride()?,
        }
        assert_eq!(rider.bench.state(), RideState::Riding, "{second} s");
        let snapshot = rider.bench.machine.snapshot();
        let status = rider.status()?;
        // His distance is from his own start, his place from that of the course.
        let ridden = rider.distance();
        assert!(ridden >= before, "{ridden} after {before}");
        before = ridden;
        let place = start + ridden;
        let me = status
            .riders
            .iter()
            .find(|rider| rider.ranked.rider == RiderId::Human);
        let me = me.ok_or("he is not there")?;
        assert!((me.place.along_m - place).abs() < 1e-6);
        assert_eq!(status.place.0, me.place.along_m);
        assert_eq!(me.ranked.rank, status.rank);
        // The race has the power that counts for the ride, as it is. In the pause it had none.
        let given = rider.bench.effects.iter().rev();
        let given = given.filter_map(|(_, effect)| match effect {
            Effect::Record(entry) => match entry.body {
                Body::RacePower { w, .. } => Some(Watts(w)),
                _ => None,
            },
            _ => None,
        });
        if second != 150 {
            assert_eq!(given.take(1).last(), snapshot.power.watts, "{second} s");
        }
        let progress = snapshot.course.ok_or("no course")?;
        assert_eq!(progress.lap, (place / 1500.0) as u32);
        let gradient = course.gradient_at(Metres(place), Metres(20.0));
        assert!((progress.gradient.0 - gradient.0).abs() < 1e-3);
        assert_eq!(status.lap, (progress.lap + 1).min(2));
        assert_eq!(status.left.0, (3000.0 - me.place.along_m).max(0.0));
        assert_eq!(status.riders.len(), 7);
        let in_groups: usize = status.groups.iter().map(|group| group.size).sum();
        assert_eq!(in_groups + status.result.len(), 7);
        // Ahead is ahead, and behind behind.
        assert!(status.groups.is_sorted_by(|a, b| a.place.0 > b.place.0));
        if let Some(mine) = status.groups.iter().position(|group| group.has_me) {
            for (index, group) in status.groups.iter().enumerate() {
                let is_so = match index.cmp(&mine) {
                    core::cmp::Ordering::Less => group.ahead_s >= 0.0,
                    core::cmp::Ordering::Equal => group.ahead_s == 0.0,
                    core::cmp::Ordering::Greater => group.ahead_s <= 0.0,
                };
                assert!(is_so, "{:?}", status.groups);
                // To the one who is the nearest.
                let members = status.riders.iter().filter(|r| r.group == Some(index));
                let away = members.map(|r| (me.gap_s - r.gap_s).abs());
                let nearest = away.fold(f64::INFINITY, f64::min);
                assert!(index == mine || (group.ahead_s.abs() - nearest).abs() < 1e-9);
            }
        }
    }
    let status = rider.status()?;
    assert_eq!(status.stage, RaceStage::Over, "after {second} s");
    assert_eq!((status.result.len(), status.left.0), (7, 0.0));
    // It is a free ride now, along the loop and for as long as he likes.
    let laps = |rider: &Rider| rider.bench.machine.snapshot().course.map(|on| on.lap);
    for _ in 0..400 {
        rider.ride()?;
    }
    assert_eq!(rider.bench.state(), RideState::Riding);
    assert!(laps(&rider) > Some(2), "{:?}", laps(&rider));
    assert_eq!(rider.status()?.result, status.result);

    // Nothing but the journal's own words makes the same race.
    let timer = rider.bench.machine.snapshot().elapsed;
    let written = written(&rider.bench);
    let again = ridden_again(&mode, &written, timer)?;
    assert_eq!(again.human().ridden_m.to_bits(), rider.distance().to_bits());
    assert_eq!(again.riders(), rider.status()?.riders);
    assert_eq!(again.events(), &*rider.status()?.events);

    rider.bench.command(RideCommand::Finish);
    assert_eq!(rider.bench.state(), RideState::Finished);
    let records = rider.bench.records();
    let events = records
        .iter()
        .filter(|body| matches!(body, Body::RaceEvent(_)));
    assert_eq!(events.count(), again.events().len());
    let result = records.iter().find_map(|body| match body {
        Body::RaceResult { riders } => Some(riders),
        _ => None,
    });
    let riders = result.ok_or("no result")?;
    // Before the ride is finished: what comes after that is not read.
    let place = |is_it: fn(&Body) -> bool| records.iter().position(is_it);
    let finished = place(|body| matches!(body, Body::Finished { .. }));
    assert!(place(|body| matches!(body, Body::RaceResult { .. })) < finished);
    let told: Vec<_> = riders.iter().map(|r| (r.rank, r.time_s)).collect();
    let ranked: Vec<_> = status.result.iter().map(|r| (r.rank, r.time_s)).collect();
    assert_eq!(told, ranked);
    Ok(())
}

/// Past the end of a course that does not repeat there is a level road, and the ride goes on.
#[test]
fn a_whole_race_from_start_to_finish() -> TestResult {
    let mode = race(hills()?, 1, 5, 8)?;
    let mut rider = Rider::start(&mode, 5)?;
    rider.until(600, |race| race.stage != RaceStage::Racing)?;
    let rank = rider.status()?.rank;
    for _ in 0..120 {
        rider.ride()?;
    }
    let snapshot = rider.bench.machine.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    let distance = snapshot.distance.unwrap_or_default().0;
    assert!(distance > 2000.0, "{distance}");
    let progress = snapshot.course.ok_or("no course")?;
    assert_eq!((progress.lap, progress.gradient), (0, GradePercent(0.0)));
    assert_eq!(rider.bench.machine.road_load().gradient, GradePercent(0.0));
    // The others have ridden on to their finish.
    let status = rider.status()?;
    assert_eq!((status.rank, status.stage), (rank, RaceStage::Over));
    assert_eq!((status.lap, status.laps), (1, 1));
    Ok(())
}

/// Before the finish as at any other time: he keeps his place, and has no time.
#[test]
fn he_may_end_it_whenever_he_likes() -> TestResult {
    let mode = race(hills()?.repeating(), 5, 4, 1)?;
    for is_paused in [false, true] {
        let mut rider = Rider::start(&mode, 2)?;
        for _ in 0..90 {
            rider.ride()?;
        }
        let rank = rider.status()?.rank;
        if is_paused {
            rider.bench.command(RideCommand::Pause);
        }
        rider.bench.command(RideCommand::Finish);
        assert_eq!(rider.bench.state(), RideState::Finished);
        let status = rider.status()?;
        assert_eq!((status.stage, status.rank), (RaceStage::Over, rank));
        let records = rider.bench.records();
        let result = records.iter().find_map(|body| match body {
            Body::RaceResult { riders } => Some(riders),
            _ => None,
        });
        let result = result.ok_or("no result")?;
        assert_eq!(result.len(), 5);
        assert!(result.iter().all(|rider| rider.time_s.is_none()));
        let me = result.iter().find(|rider| rider.rider == 0);
        assert_eq!(me.map(|me| me.rank), Some(rank));
    }
    Ok(())
}

#[test]
fn a_race_stands_still_until_the_start() -> TestResult {
    let mode = race(flat(3000.0)?, 1, 9, 4)?;
    let manual = RideConfig {
        auto_start: false,
        ..config()
    };
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), manual)?;
    let grid = format!("{:?}", bench.machine.road);
    bench.run(20);
    assert_eq!(format!("{:?}", bench.machine.road), grid);
    let snapshot = bench.machine.snapshot();
    let race = snapshot.race.ok_or("no race")?;
    assert_eq!((snapshot.distance, race.lap), (Some(Metres(0.0)), 1));
    let places: Vec<f64> = race.riders.iter().map(|r| r.place.along_m).collect();
    assert!(places.iter().all(|along| (0.0..24.0).contains(along)));
    assert!(bench.orders().is_empty());
    // The first pedal stroke, if he wants that.
    let mode = self::race(flat(3000.0)?, 1, 9, 4)?;
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config())?;
    bench.run(20);
    assert_eq!(bench.state(), RideState::Riding);
    Ok(())
}

/// Two riders, him and one other: hardly a race, and still one.
#[test]
fn a_race_against_one() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 1, 6)?;
    let mut rider = Rider::start(&mode, 9)?;
    rider.until(900, |race| race.stage == RaceStage::Over)?;
    let mut ranks: Vec<_> = rider.status()?.result.iter().map(|r| r.rank).collect();
    ranks.sort_unstable();
    assert_eq!(ranks, [1, 2]);
    Ok(())
}

#[test]
fn a_race_that_makes_no_sense_is_refused() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 4, 1)?;
    let build =
        |mode| RideMachine::new(mode, devices(), Roles::default(), config(), Instant(0)).err();
    assert_eq!(build(mode.clone()), None);
    let workout = workout().resolve(FTP, &Limits::default())?;
    for resistance in [
        ResistanceSource::Workout(workout),
        ResistanceSource::Slope(GradePercent(2.0)),
        ResistanceSource::Level(ResistanceLevel::percent(30.0)),
        ResistanceSource::None,
    ] {
        let mode = RideMode {
            resistance,
            ..mode.clone()
        };
        assert_eq!(build(mode), Some(SetupError::RaceWithoutItsRoad));
    }
    // Made for another course.
    let PositionSource::Race(ride) = mode.position else {
        return Err("no race".into());
    };
    let elsewhere = RideMode::race(ride.race, Arc::new(flat(2900.0)?));
    assert_eq!(build(elsewhere), Some(SetupError::Race));
    Ok(())
}

// ---- What stops by itself ---------------------------------------------------------------

/// The race among several, some hundred metres after the start.
fn under_way() -> Outcome<Rider> {
    let mode = race(flat(20_000.0)?, 1, 6, 3)?;
    let mut rider = Rider::start(&mode, 4)?;
    for _ in 0..60 {
        rider.ride()?;
    }
    Ok(rider)
}

/// He rests his legs for as long as he likes, rolls out and stands: nobody waits for him.
#[test]
fn legs_at_rest_never_stop_a_race() -> TestResult {
    let mut rider = under_way()?;
    for _ in 0..300 {
        rider.second(Some((0, 0.0)));
        assert_eq!(rider.bench.state(), RideState::Riding);
    }
    let speed = rider.bench.machine.snapshot().speed.unwrap_or_default();
    assert!(speed < ROLLING, "{speed:?}");
    let status = rider.status()?;
    assert_eq!(status.rank, 7);
    assert!(status.groups[0].ahead_s > 100.0, "{:?}", status.groups);
    Ok(())
}

/// Over the line he may stop, take his feet off the pedals and switch the trainer off: the
/// others come in all the same. When everybody is home it is a ride like any other, which
/// stops with his legs if that is what he has set.
#[test]
fn after_the_finish_the_others_come_in_and_then_it_is_a_free_ride() -> TestResult {
    let home = || -> Outcome<Rider> {
        let mode = race(flat(1200.0)?, 1, 5, 8)?;
        let mut rider = Rider::start(&mode, 5)?;
        // Hard enough to be home before somebody else.
        while rider.status()?.stage == RaceStage::Racing {
            rider.second(Some((330, 90.0)));
        }
        assert_eq!(rider.status()?.stage, RaceStage::Finished);
        Ok(rider)
    };
    let left_alone = |rider: &mut Rider, legs: Option<(i16, f32)>| -> TestResult {
        for _ in 0..600 {
            if rider.status()?.stage == RaceStage::Over {
                return Ok(());
            }
            assert_eq!(rider.bench.state(), RideState::Riding);
            rider.second(legs);
        }
        Err("they do not come in".into())
    };

    // His legs rest. He still rolls when the last one is home, and stops when he stands.
    let mut rider = home()?;
    left_alone(&mut rider, Some((0, 0.0)))?;
    assert_eq!(rider.status()?.result.len(), 6);
    for _ in 0..300 {
        rider.second(Some((0, 0.0)));
    }
    let still = RideState::Paused(PauseCause::NotPedalling);
    assert_eq!(rider.bench.state(), still);
    rider.second(Some((150, 85.0)));
    rider.second(Some((150, 85.0)));
    assert_eq!(rider.bench.state(), RideState::Riding);
    // Meters that say nothing are no reason to stop any more, and no cause to tell.
    for _ in 0..30 {
        rider.second(None);
        assert_eq!(rider.bench.state(), RideState::Riding);
    }

    // Everything is switched off.
    let mut rider = home()?;
    rider.bench.lose(PEDALS);
    rider.bench.lose(TRAINER);
    left_alone(&mut rider, None)?;
    for _ in 0..12 {
        rider.second(None);
    }
    let lost = RideState::Paused(PauseCause::TrainerLost);
    assert_eq!(rider.bench.state(), lost);

    // Without auto-pause nothing ever stops it.
    let mut rider = home()?;
    rider.bench.machine.config.auto_pause = None;
    left_alone(&mut rider, Some((0, 0.0)))?;
    for _ in 0..300 {
        rider.second(Some((0, 0.0)));
        assert_eq!(rider.bench.state(), RideState::Riding);
    }
    Ok(())
}

/// The trainer is gone and the pedals still tell what he does: the race goes on for the ten
/// seconds that a reconnection usually takes. Then the others wait for him.
#[test]
fn a_lost_trainer_stops_the_race_after_a_while() -> TestResult {
    let mut rider = under_way()?;
    rider.bench.lose(TRAINER);
    for _ in 0..9 {
        rider.ride()?;
        assert_eq!(rider.bench.state(), RideState::Riding);
    }
    for _ in 0..2 {
        rider.ride()?;
    }
    let is_waiting = RideState::Paused(PauseCause::TrainerLost);
    assert_eq!(rider.bench.state(), is_waiting);
    let race = rider.race();
    for _ in 0..60 {
        rider.ride()?;
    }
    assert_eq!((rider.bench.state(), rider.race()), (is_waiting, race));
    // It is back, and he pedals: on from where they all were.
    let distance = rider.distance();
    rider.bench.trainer = Some((0, 0.0));
    rider.bench.notice(TRAINER, Notice::Reconnected);
    rider.bench.new_orders();
    rider.ride()?;
    rider.ride()?;
    assert_eq!(rider.bench.state(), RideState::Riding);
    assert!(rider.distance() - distance < 25.0);
    // Without waiting for it, if he says so.
    let mut rider = under_way()?;
    rider.bench.lose(TRAINER);
    for _ in 0..12 {
        rider.ride()?;
    }
    rider.bench.command(RideCommand::Resume);
    for _ in 0..60 {
        rider.ride()?;
        assert_eq!(rider.bench.state(), RideState::Riding);
    }
    Ok(())
}

/// Nothing tells his power any more: the others would ride away from somebody who pedals.
#[test]
fn a_race_waits_for_a_power() -> TestResult {
    // The only meter that is left goes with the trainer.
    let mut rider = under_way()?;
    rider.bench.lose(PEDALS);
    rider.ride()?;
    rider.bench.lose(TRAINER);
    let distance = rider.distance();
    rider.ride()?;
    let is_waiting = RideState::Paused(PauseCause::TrainerLost);
    assert_eq!(rider.bench.state(), is_waiting);
    assert!(rider.distance() - distance < 4.0);
    rider.bench.trainer = Some((0, 0.0));
    rider.bench.notice(TRAINER, Notice::Reconnected);
    // That it is back is no sign that he pedals.
    for _ in 0..3 {
        rider.second(None);
        assert!(matches!(rider.bench.state(), RideState::Paused(_)));
    }
    rider.ride()?;
    assert_eq!(rider.bench.state(), RideState::Riding);

    // Everything is connected, and silent.
    let mut rider = under_way()?;
    for _ in 0..7 {
        rider.second(None);
    }
    // He pedals, and is not told that he has stopped.
    let is_waiting = RideState::Paused(PauseCause::PowerLost);
    assert_eq!(rider.bench.state(), is_waiting);
    assert!(matches!(rider.bench.alerts()[..], [Alert::NoPower { .. }]));
    // Pedals that count the turns of his legs and nothing else are not enough to go on.
    for _ in 0..5 {
        rider.bench.sample(PEDALS, Reading::Cadence(Rpm(85.0)));
        rider.second(None);
        assert!(matches!(rider.bench.state(), RideState::Paused(_)));
    }
    let pauses = rider.bench.pauses().len();
    assert_eq!(pauses, 1);
    // He may go on all the same, and is asked again a while later.
    rider.bench.command(RideCommand::Resume);
    for _ in 0..9 {
        rider.second(None);
        assert_eq!(rider.bench.state(), RideState::Riding);
    }
    rider.second(None);
    rider.second(None);
    assert!(matches!(rider.bench.state(), RideState::Paused(_)));
    rider.ride()?;
    assert_eq!(rider.bench.state(), RideState::Riding);
    Ok(())
}

/// While the computer sleeps nobody rides.
#[test]
fn nobody_rides_while_the_computer_sleeps() -> TestResult {
    let mut rider = under_way()?;
    let race = rider.race();
    rider.bench.input(Input::Slept(Duration::from_secs(1800)));
    rider.bench.now += 1_800_000;
    rider.bench.input(Input::Tick);
    let asleep = |trainer, power| RideState::Paused(PauseCause::Slept(Missing { trainer, power }));
    // What was last heard is long ago.
    assert_eq!(rider.bench.state(), asleep(false, true));
    assert_eq!(rider.race(), race);
    // Whatever is lost with it, that is what has stopped him, until he rides again.
    for _ in 0..7 {
        rider.second(None);
        assert_eq!(rider.bench.state(), asleep(false, true));
    }
    rider.bench.lose(TRAINER);
    rider.second(None);
    assert_eq!(rider.bench.state(), asleep(true, true));
    // The pedals wake up, and he pedals: not without the trainer.
    for _ in 0..5 {
        rider.second(Some((200, 85.0)));
        assert_eq!(rider.bench.state(), asleep(true, false));
    }
    rider.bench.trainer = Some((0, 0.0));
    rider.bench.notice(TRAINER, Notice::Reconnected);
    assert_eq!(rider.bench.state(), asleep(false, false));
    let distance = rider.distance();
    rider.ride()?;
    rider.ride()?;
    assert_eq!(rider.bench.state(), RideState::Riding);
    assert!((5.0..25.0).contains(&(rider.distance() - distance)));
    Ok(())
}

/// The computer is busy for 20 s: they are ridden step by step at the power last heard, and
/// not in one leap.
#[test]
fn a_stall_is_ridden_through() -> TestResult {
    let mut rider = under_way()?;
    let mut smooth = Rider {
        bench: Bench {
            machine: rider.bench.machine.clone(),
            effects: Vec::new(),
            answers: Answers::AtOnce,
            answer: None,
            ..under_way()?.bench
        },
        person: Person::new(4),
    };
    smooth.bench.now = rider.bench.now;
    let from = rider.bench.now;
    for (rider, ticks) in [(&mut rider, 1), (&mut smooth, 80)] {
        for tick in 1..=ticks {
            rider.bench.now = from + 20_000 / ticks * tick;
            // As the queue has it when he wakes up.
            rider.bench.sample(PEDALS, Reading::Power(Watts(170)));
            rider.bench.input(Input::Tick);
        }
    }
    assert_eq!(rider.race(), smooth.race());
    Ok(())
}

// ---- Carrying on ------------------------------------------------------------------------

/// The journal as it is read back from a file.
fn from_a_file(
    head: &journal::Header,
    entries: &[Entry],
) -> Outcome<(journal::Header, Vec<Entry>)> {
    let mut writer = JournalWriter::create(Vec::new(), head)?;
    for entry in entries {
        writer.append(entry)?;
    }
    let bytes = writer.into_sink();
    let mut reader = JournalReader::new(&bytes[..])?;
    let entries = reader.by_ref().collect::<Result<_, _>>()?;
    Ok((reader.header().clone(), entries))
}

/// Cut at every moment of a race with everything in it, the race that comes out of the journal
/// is the one that was ridden, to the last bit; and one that was carried on and is cut again
/// is, too.
#[test]
fn a_race_is_carried_on_as_it_was_to_the_last_bit() -> TestResult {
    let rider = cut_at_every_moment(&race(hills()?.repeating(), 2, 5, 11)?)?;
    assert_eq!(rider.status()?.stage, RaceStage::Over);
    Ok(())
}

/// The same with a neutral roll-out before it, cut on both sides of the flag.
#[test]
fn a_roll_out_is_carried_on_as_it_was_to_the_last_bit() -> TestResult {
    let rider = cut_at_every_moment(&after_a_roll_out(5, 11)?)?;
    let began = rider.status()?.began.ok_or("no flag")?.as_secs();
    assert!((40..200).contains(&began), "{began} s");
    Ok(())
}

fn cut_at_every_moment(mode: &RideMode) -> Outcome<Rider> {
    let mut rider = Rider::start(mode, 12)?;
    let head = head(&rider.bench.machine)?;
    let mut moments = 0;
    for second in 0..420 {
        match second {
            40..=43 => rider.second(None),
            60..=75 => rider.second(Some((0, 0.0))),
            100..=106 => rider.second(Some((700, 110.0))),
            130 => rider.bench.command(RideCommand::Pause),
            131..=140 => rider.second(Some((150, 80.0))),
            141 => rider.bench.command(RideCommand::Resume),
            // Another meter for a while.
            200 => rider.bench.command(RideCommand::SwitchReference),
            _ => rider.ride()?,
        }
        if second % 3 != 0 {
            continue;
        }
        moments += 1;
        // Some of them in the middle of a second, with a tick that nothing else tells of.
        rider.bench.now += (rider.person.chance() * 300.0) as u64;
        rider.bench.input(Input::Tick);
        rider.bench.command(RideCommand::Mark("now".to_owned()));
        let entries = written(&rider.bench);
        let now = rider.bench.now;
        let (head, entries) = from_a_file(&head, &entries)?;
        let (machine, first) = carried_on(mode, &config(), &entries, &head, now + 60_000)?;
        assert_eq!(
            format!("{:?}", machine.road),
            rider.race(),
            "after {second} s"
        );
        if second % 60 == 0 {
            // The ride goes on in the same journal, and is interrupted again.
            let effects = entries.into_iter().map(Effect::Record).chain(first);
            rider.bench.effects = effects.map(|effect| (0, effect)).collect();
            rider.bench.machine = machine;
            rider.bench.now = now + 60_000;
            for source in [TRAINER, PEDALS, STRAP] {
                rider.bench.notice(source, Notice::Connected);
            }
            rider.bench.command(RideCommand::Resume);
        }
    }
    assert_eq!(moments, 140);
    Ok(rider)
}

/// The computer may stop between any two lines: what is there is enough, and what was not
/// told yet is told then, once.
#[test]
fn a_race_is_carried_on_from_any_line() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 5, 11)?;
    let mut rider = Rider::start(&mode, 12)?;
    let head = head(&rider.bench.machine)?;
    rider.until(600, |race| race.stage == RaceStage::Over)?;
    let entries = written(&rider.bench);
    let events = rider.status()?.events.len();
    assert!(events > 6, "{events}");
    let first_event = entries
        .iter()
        .position(|entry| matches!(entry.body, Body::RaceEvent(_)))
        .ok_or("nothing happens")?;
    let cuts = (30..entries.len()).step_by(97);
    // Around everything that happens, line by line.
    let around = first_event.saturating_sub(12)..first_event + 12;
    for cut in cuts.chain(around) {
        let known = &entries[..cut];
        let now = known.last().ok_or("nothing")?.at.0 + 5000;
        let (machine, first) = carried_on(&mode, &config(), known, &head, now)?;
        let mut bench = Bench::in_mode(mode.clone(), devices(), Roles::default(), config())?;
        bench.machine = machine;
        bench.now = now;
        bench.effects = first.into_iter().map(|effect| (now, effect)).collect();
        bench.input(Input::Tick);
        let race = bench.machine.snapshot().race.ok_or("no race")?;
        let has = |entries: &[Entry]| {
            let events = entries.iter();
            events
                .filter(|entry| matches!(entry.body, Body::RaceEvent(_)))
                .count()
        };
        let told = has(known) + has(&written(&bench));
        assert_eq!(told, race.events.len(), "{cut}");
    }
    Ok(())
}

/// The rider has ended the ride, and the computer stopped before that was written: there is a
/// result, and nobody races any more.
#[test]
fn a_race_with_its_result_is_over() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 5, 11)?;
    let mut rider = Rider::start(&mode, 12)?;
    let head = head(&rider.bench.machine)?;
    for _ in 0..60 {
        rider.ride()?;
    }
    rider.bench.command(RideCommand::Finish);
    let entries = written(&rider.bench);
    let result = entries
        .iter()
        .position(|entry| matches!(entry.body, Body::RaceResult { .. }))
        .ok_or("no result")?;
    let carried_on = |count: usize| {
        let now = rider.bench.now + 5000;
        carried_on(&mode, &config(), &entries[..count], &head, now).err()
    };
    assert_eq!(carried_on(result), None);
    assert_eq!(carried_on(result + 1), Some(ResumeError::Finished));
    Ok(())
}

#[test]
fn a_race_that_cannot_be_made_again_is_not_carried_on() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 5, 11)?;
    let mut rider = Rider::start(&mode, 12)?;
    let head = head(&rider.bench.machine)?;
    for _ in 0..120 {
        rider.ride()?;
    }
    let (now, entries) = (rider.bench.now, written(&rider.bench));
    let refused = |mode: &RideMode, head: &journal::Header, entries: &[Entry]| {
        carried_on(mode, &config(), entries, head, now).err()
    };
    assert_eq!(refused(&mode, &head, &entries), None);
    // Any other race or course, and none.
    let course = hills()?.repeating();
    let longer = race(course.clone(), 3, 5, 11)?;
    let again = race(course.clone(), 2, 5, 12)?;
    let alone = RideMode::route(Arc::new(course));
    for other in [longer, again, alone] {
        let other = refused(&other, &head, &entries);
        assert_eq!(other, Some(ResumeError::DifferentRide));
    }
    let course = Course::from_gradients(&[(Metres(1500.0), GradePercent(0.0))])?;
    let elsewhere = race(course.repeating(), 2, 5, 11)?;
    assert_eq!(
        refused(&elsewhere, &head, &entries),
        Some(ResumeError::DifferentRide)
    );
    // The figures of the rider that have changed since do not matter: they are in the head.
    let heavier = RideConfig {
        equipment_kg: 14.0,
        ..config()
    };
    assert!(carried_on(&mode, &heavier, &entries, &head, now).is_ok());
    // A line that is missing.
    let powers = entries.iter().enumerate();
    let powers = powers.filter(|(_, entry)| matches!(entry.body, Body::RacePower { .. }));
    let (missing, at) = powers
        .map(|(index, entry)| (index, entry.at))
        .nth(40)
        .ok_or("no powers")?;
    let mut holed = entries.clone();
    holed.remove(missing);
    let told = refused(&mode, &head, &holed);
    let Some(ResumeError::RaceDiffers { at: from }) = told else {
        return Err(format!("{told:?}").into());
    };
    assert!((at.0..at.0 + 1100).contains(&from.0), "{from:?}, {at:?}");
    // One that says what cannot be.
    for from_ms in [0, u64::MAX] {
        let mut wrong = entries.clone();
        if let Body::RacePower { w, .. } = wrong[missing].body {
            wrong[missing].body = Body::RacePower { from_ms, w };
        }
        let told = refused(&mode, &head, &wrong);
        assert_eq!(told, Some(ResumeError::RaceDiffers { at }));
    }
    Ok(())
}

/// An interrupted race waits for him like any ride, the others with him.
#[test]
fn a_race_carried_on_goes_on_with_the_first_pedal_stroke() -> TestResult {
    let mode = race(hills()?.repeating(), 2, 5, 11)?;
    let mut rider = Rider::start(&mode, 12)?;
    let head = head(&rider.bench.machine)?;
    for _ in 0..90 {
        rider.ride()?;
    }
    let (now, entries) = (rider.bench.now, written(&rider.bench));
    let (machine, _) = RideMachine::carry_on(
        mode,
        devices(),
        Roles::default(),
        config(),
        (&head, &entries),
        Instant(now + 60_000),
        Resumption::default(),
    )?;
    rider.bench.machine = machine;
    rider.bench.now = now + 60_000;
    for source in [TRAINER, PEDALS, STRAP] {
        rider.bench.notice(source, Notice::Connected);
    }
    let race = rider.race();
    for _ in 0..30 {
        rider.second(Some((0, 0.0)));
    }
    assert_eq!(rider.race(), race);
    rider.until(600, |race| race.stage == RaceStage::Over)?;
    Ok(())
}

// ---- What is told -----------------------------------------------------------------------

/// The help to hold a wheel is in the journal, and grows only while he has one.
#[test]
fn the_journal_explains_his_speed() -> TestResult {
    let mode = race(flat(4000.0)?, 1, 6, 3)?;
    let mut rider = Rider::start(&mode, 4)?;
    rider.until(700, |race| race.stage != RaceStage::Racing)?;
    let places: Vec<_> = rider
        .bench
        .records()
        .into_iter()
        .filter_map(|body| match body {
            Body::RacePlace(place) => Some(place),
            _ => None,
        })
        .collect();
    let seconds = rider.bench.machine.snapshot().elapsed.as_secs() as usize;
    assert!(places.len().abs_diff(seconds) <= 1, "{}", places.len());
    let last = places.last().ok_or("no places")?;
    assert!(last.braked_j > 100.0 && last.pushed_j > 0.0, "{last:?}");
    assert!(places.is_sorted_by_key(|place| place.braked_j));
    assert!(places.iter().any(|place| place.shelter > 0.25));
    let events = rider.status()?.events.clone();
    let finished =
        |event: &&coach_core::race::events::Event| matches!(event.kind, EventKind::Finished(_));
    assert_eq!(
        events.iter().filter(finished).count(),
        rider.status()?.result.len()
    );
    let status = rider.status()?;
    assert_eq!(status.events_since(events.len()), []);
    assert_eq!(status.events_since(events.len() - 1).len(), 1);
    assert_eq!(status.events_since(usize::MAX), []);
    Ok(())
}

/// Without a race nothing of one is said.
#[test]
fn a_ride_without_a_race_says_nothing_of_one() -> TestResult {
    let mut bench = on(RideMode::route(Arc::new(hills()?)), config())?;
    bench.run(60);
    let mut writer = JournalWriter::create(Vec::new(), &head(&bench.machine)?)?;
    for entry in written(&bench) {
        writer.append(&entry)?;
    }
    let text = String::from_utf8(writer.into_sink())?;
    assert!(!text.contains("race"));
    assert_eq!(bench.machine.snapshot().race, None);
    Ok(())
}

/// For whoever wants to know: three hours among twenty others.
#[test]
#[ignore = "measures, checks nothing"]
fn show_what_a_long_race_costs() -> TestResult {
    use std::time::Instant as Clock;

    let mode = race(hills()?.repeating(), 70, 20, 5)?;
    let mut rider = Rider::start(&mode, 6)?;
    let head = head(&rider.bench.machine)?;
    let (mut spent, mut longest) = (Duration::ZERO, Duration::ZERO);
    let seconds = 3 * 3600;
    for _ in 0..seconds {
        rider.ride()?;
        // What the ride does five times a second, on the machine as it is now.
        let mut machine = rider.bench.machine.clone();
        let at = Instant(rider.bench.now + 250);
        let begun = Clock::now();
        let effects = machine.handle(Input::Tick, at);
        let snapshot = machine.snapshot();
        let took = begun.elapsed();
        drop((effects, snapshot));
        spent += took;
        longest = longest.max(took);
    }
    let status = rider.status()?;
    println!("{:?}, {} events", status.stage, status.events.len());
    println!(
        "a tick and its snapshot: {:?}, {longest:?} at most",
        spent / seconds
    );
    let entries = written(&rider.bench);
    let size = |is_it: &dyn Fn(&Body) -> bool| -> Outcome<(usize, usize)> {
        let mut writer = JournalWriter::create(Vec::new(), &head)?;
        let entries = entries.iter().filter(|entry| is_it(&entry.body));
        let count = entries.clone().count();
        for entry in entries {
            writer.append(entry)?;
        }
        Ok((count, writer.into_sink().len() / 1024))
    };
    println!("(lines, kB) all: {:?}", size(&|_| true)?);
    println!("head: {:?}", size(&|_| false)?);
    let powers = |body: &Body| matches!(body, Body::RacePower { .. });
    println!("powers: {:?}", size(&powers)?);
    let places = |body: &Body| matches!(body, Body::RacePlace(_));
    println!("places: {:?}", size(&places)?);
    let events = |body: &Body| matches!(body, Body::RaceEvent(_));
    println!("events: {:?}", size(&events)?);
    let begun = Clock::now();
    let (machine, _) = carried_on(&mode, &config(), &entries, &head, rider.bench.now)?;
    println!("carried on in {:?}", begun.elapsed());
    assert_eq!(format!("{:?}", machine.road), rider.race());
    let begun = Clock::now();
    let race = ridden_again(&mode, &entries, machine.snapshot().elapsed)?;
    println!("of which the race alone {:?}", begun.elapsed());
    println!(
        "the state of it: {} kB as text",
        format!("{:?}", race.state()).len() / 1024
    );
    Ok(())
}

/// A roll-out in a ride: what is told while it lasts, at the flag and after it; what the journal has
/// of it makes the same race again, and a ride that is broken off in it goes on.
#[test]
fn a_race_begins_behind_a_lead_car() -> TestResult {
    let mode = after_a_roll_out(6, 3)?;
    let course = Arc::clone(mode.course().ok_or("no course")?);
    let mut rider = Rider::start(&mode, 4)?;
    let start = rider.bench.machine.race().ok_or("no race")?.start_m;
    assert!((-500.0..-470.0).contains(&start), "{start}");
    let (mut began, mut second) = (None, 0);
    while rider.status()?.stage != RaceStage::Over && second < 1500 {
        second += 1;
        // He stops for ten seconds on the way.
        if (20..30).contains(&second) {
            rider.second(Some((0, 0.0)));
        } else {
            rider.ride()?;
        }
        assert_eq!(rider.bench.state(), RideState::Riding, "{second} s");
        let (status, snapshot) = (rider.status()?, rider.bench.machine.snapshot());
        let progress = snapshot.course.ok_or("no course")?;
        // His place is where he has come to from before the line, and the road is that of the lap
        // that ends there.
        assert!((status.place.0 - start - rider.distance()).abs() < 1e-6);
        let gradient = course.gradient_at(status.place, Metres(20.0));
        assert!((progress.gradient.0 - gradient.0).abs() < 1e-3);
        if let Some(car) = status.roll_out {
            assert_eq!((status.began, status.lap), (None, 1));
            assert!(status.events.is_empty() && status.result.is_empty());
            // To go in the race: less only by his place in the field.
            assert!(
                (2990.0..=3012.0).contains(&status.left.0),
                "{:?}",
                status.left
            );
            assert_eq!(status.left.0, 3000.0 - car.left_m - status.place.0);
            began = Some(snapshot.elapsed);
        } else {
            let flag = status.began.ok_or("no flag")?;
            let last = began.ok_or("no roll-out")?;
            assert!((last..=last + Duration::from_secs(1)).contains(&flag));
            assert_eq!(status.left.0, (3000.0 - status.place.0).max(0.0));
        }
    }
    let status = rider.status()?;
    assert_eq!((status.stage, status.result.len()), (RaceStage::Over, 7));
    // The time of the race is that from the flag on.
    let mine = status.result.iter().find(|one| one.rider == RiderId::Human);
    let time_s = mine.and_then(|one| one.time_s).ok_or("not home")?;
    let began_s = status.began.ok_or("no flag")?.as_secs_f64();
    assert!(time_s + began_s < rider.bench.machine.snapshot().elapsed.as_secs_f64());

    let timer = rider.bench.machine.snapshot().elapsed;
    let written = written(&rider.bench);
    let again = ridden_again(&mode, &written, timer)?;
    assert_eq!(again.human().ridden_m.to_bits(), rider.distance().to_bits());
    assert_eq!(again.riders(), status.riders);
    assert_eq!(again.began(), status.began);
    // The journal says which of its seconds were neutral: the first ones.
    let places = written.iter().filter_map(|entry| match &entry.body {
        Body::RacePlace(place) => Some(place.is_neutral),
        _ => None,
    });
    let neutral: Vec<bool> = places.collect();
    let count = neutral.iter().take_while(|is_neutral| **is_neutral).count();
    assert!(neutral[count..].iter().all(|is_neutral| !is_neutral));
    assert!((count as f64 - began_s).abs() < 2.0, "{count} {began_s}");
    Ok(())
}
