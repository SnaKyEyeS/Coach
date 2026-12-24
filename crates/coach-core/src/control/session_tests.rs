//! Whole sessions: engine, controller, simulated plant and metrics wired
//! together. This is the model for the ride session.

use core::time::Duration;

use super::sim::{Plant, PlantConfig};
use super::{Command, Demand, Matching, PowerMatch, PowerMatchConfig};
use crate::engine::{Engine, EngineConfig, EventKind, Input, Phase};
use crate::metrics::{MetricsConfig, RideMetrics, Summary};
use crate::model::PlanFile;
use crate::units::{Instant, Watts};
use crate::workout::{Limits, Step, Target, Workout};

type TestResult = Result<(), Box<dyn core::error::Error>>;

const FTP: Watts = Watts(190);

/// Real sessions to ride: those of the example plan.
fn sessions() -> Result<PlanFile, Box<dyn core::error::Error>> {
    let plan = include_str!("../../../../examples/plans/ronde-van-vlaanderen.json");
    Ok(PlanFile::from_json(plan)?)
}

/// A lap: its step, the watts planned at its middle, and the numbers according
/// to the pedals.
struct RiddenLap {
    step: usize,
    planned: Option<f64>,
    summary: Summary,
}

/// Everything told to the trainer, by the second.
type Commands = Vec<(u64, Command)>;

/// Rides a workout with pedals reading 3 % and 4 W above the trainer. `inputs`
/// are given at their second, in order.
fn ride(
    workout: &Workout,
    matching: Matching,
    inputs: &[(u64, Input)],
) -> Result<(Vec<RiddenLap>, Commands), Box<dyn core::error::Error>> {
    let workout = workout.resolve(FTP, &Limits::default())?;
    let mut engine = Engine::new(workout, EngineConfig::default());
    let mut plant = Plant::new(PlantConfig::default(), 7);
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), matching)?;
    let mut metrics = RideMetrics::new(MetricsConfig::new(FTP), Instant(0));
    let mut inputs = inputs.iter().copied().peekable();
    let mut laps = Vec::new();
    let mut commands = Vec::new();
    let mut now = Instant(0);
    let mut input = Input::Start;
    loop {
        // 1. The engine says where the workout stands.
        let update = engine.handle(input, now);
        for event in &update.events {
            match event.kind {
                EventKind::LapCompleted(lap) => laps.push(RiddenLap {
                    step: lap.step,
                    planned: engine
                        .workout()
                        .and_then(|workout| workout.steps()[lap.step].target.watts_at(0.5)),
                    summary: metrics.lap(event.at),
                }),
                EventKind::Paused(_) => metrics.pause(event.at),
                EventKind::Resumed => metrics.resume(event.at),
                _ => {}
            }
        }
        // 2. The controller says what the trainer is told, also at the end of
        // the ride: that is when the trainer is released.
        let command = controller.update(Demand::from_engine(&engine), now).command;
        match command {
            Command::SetPower(watts) => {
                plant.command(watts);
                controller.command_taken(watts);
            }
            Command::Release => plant.release(),
            Command::Hold => {}
        }
        if command != Command::Hold {
            commands.push((now.0 / 1000, command));
        }
        if matches!(update.snapshot.phase, Phase::Finished(_)) {
            return Ok((laps, commands));
        }
        // 3. Samples arrive until the next tick.
        now.0 += 1000;
        for report in plant.advance(now) {
            if let Some(watts) = report.trainer {
                controller.trainer_power(watts, report.at);
            }
            if let Some(cadence) = report.trainer_cadence {
                controller.trainer_cadence(cadence, report.at);
            }
            if let Some(speed) = report.trainer_speed {
                controller.trainer_speed(speed, report.at);
            }
            if let Some((watts, cadence)) = report.pedals {
                controller.reference_power(watts, report.at);
                controller.reference_cadence(cadence, report.at);
                metrics.power(watts, report.at);
                metrics.cadence(cadence, report.at);
            }
        }
        input = inputs
            .next_if(|&(second, _)| second * 1000 <= now.0)
            .map_or(Input::Tick, |(_, input)| input);
    }
}

/// Largest difference between planned and ridden average power among the laps
/// planned above `watts`, skipping the first lap.
fn worst_error(laps: &[RiddenLap], watts: f64) -> f64 {
    laps[1..]
        .iter()
        .filter_map(|lap| Some((lap.planned?, lap.summary.average_power?)))
        .filter(|&(planned, _)| planned > watts)
        .map(|(planned, ridden)| (ridden - planned).abs())
        .fold(0.0, f64::max)
}

#[test]
fn long_intervals_are_ridden_on_target() -> TestResult {
    let sessions = sessions()?;
    for code in ["SS1", "SS3", "T1"] {
        let workout = sessions.workout(code).ok_or(code)?;
        let (laps, _) = ride(workout, Matching::On, &[])?;
        assert_eq!(laps.len(), workout.step_count());
        let matched = worst_error(&laps, 160.0);
        assert!(matched < 2.0, "{code}: {matched} W");
        let (laps, _) = ride(workout, Matching::Off, &[])?;
        let unmatched = worst_error(&laps, 160.0);
        assert!(unmatched > 7.0, "{code}: {unmatched} W");
    }
    Ok(())
}

#[test]
fn one_minute_climbs_come_close() -> TestResult {
    // 270 W after 95 W: the trainer's lag of 1.5 s and the second between a
    // measurement and the lap it is counted in cost 175 W · 2.5 s / 60 s =
    // 7.3 W of the average. The target itself is right: see the controller's
    // own tests.
    let sessions = sessions()?;
    let climbs = sessions.workout("B1").ok_or("B1")?;
    let (laps, _) = ride(climbs, Matching::On, &[])?;
    let error = worst_error(&laps, 200.0);
    assert!(error < 8.5, "{error} W");
    Ok(())
}

#[test]
fn erg_is_released_for_free_rides_and_pauses_and_taken_up_again() -> TestResult {
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let workout = Workout::new("w")
        .step(Step::new(minutes(5), Target::percent(60.0)))
        .step(Step::new(minutes(2), Target::FreeRide))
        .step(Step::new(minutes(5), Target::percent(90.0)));
    let inputs = [(540, Input::Pause), (600, Input::Resume)];
    let (laps, commands) = ride(&workout, Matching::On, &inputs)?;

    let released: Vec<_> = commands
        .iter()
        .filter(|(_, command)| *command == Command::Release)
        .map(|&(second, _)| second)
        .collect();
    // The free ride at 5 min, the pause, and the end, a minute late for it.
    assert_eq!(released, [300, 540, 780]);
    for second in [420, 600] {
        // Taken up at once, and in full 5 s later: 171 W at the pedals is 162 W
        // at the trainer.
        for (at, watts, tolerance) in [(second, 50, 5), (second + 5, 162, 3)] {
            let told = commands.iter().find(|(told_at, _)| *told_at == at);
            let Some((_, Command::SetPower(told))) = told else {
                return Err(format!("nothing commanded at {at} s").into());
            };
            assert!(told.0.abs_diff(watts) <= tolerance, "{told:?} at {at} s");
        }
    }
    let durations: Vec<_> = laps.iter().map(|lap| lap.summary.duration).collect();
    assert_eq!(durations, [minutes(5), minutes(2), minutes(5)]);
    assert_eq!(
        laps.iter().map(|lap| lap.step).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    Ok(())
}

#[test]
#[ignore = "prints a table for tuning, asserts nothing"]
fn behaviour_in_sessions() -> TestResult {
    println!("\nsession | worst interval error with matching, W | without");
    for session in sessions()?.workouts {
        let workout = session.workout;
        println!(
            "{:7} | {:4.1} | {:4.1}",
            session.code,
            worst_error(&ride(&workout, Matching::On, &[])?.0, 140.0),
            worst_error(&ride(&workout, Matching::Off, &[])?.0, 140.0),
        );
    }
    Ok(())
}
