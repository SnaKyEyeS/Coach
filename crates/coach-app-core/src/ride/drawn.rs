//! What the session says, as the screen draws it.

use std::sync::Arc;

use coach_core::control::Matching;
use coach_core::gears::{GearStatus, ShiftMode};
use coach_core::model::RiderOn;
use coach_core::units::{Metres, Watts};
use coach_devices::control::Load;
use coach_session::{Missing, PauseCause, RaceStage, RideSnapshot, RideState, Step, StepTarget};

use super::graph::Graph;
use super::offers::{end_question, of_gears, offers};
use super::race::hold_power;
use super::workout::{drawn_by, strip, workout};
use super::{
    AdherenceWord, AlertText, HeldWord, LiveGears, LiveRide, MatchingWord, PauseWord, Progress,
    RideRoad, RideSetup, ShiftingWord, on_the_road, road,
};
use crate::course::{Loaded, ahead};
use crate::ftp_test::FtpProtocol;
use crate::prepare::{Launch, PowerSource, RIDDEN_WITHOUT_FTP, TESTED_WITHOUT_FTP};
use crate::preview::zone_times;
use crate::rider::zone_reference;
use crate::view::adherence::{Adherence, adherence};
use crate::view::format::{distance, length, place_line, road_length};
use crate::view::strip::{ZoneNumber, power_zone};
use crate::view::zone_bar::{position, segments};
use crate::wire::Span;

/// Turns what the session says into what the screen draws.
pub(super) struct Stage {
    pub(super) rider: RiderOn,
    pub(super) course: Option<Loaded>,
}

/// What the set-up of the ride hangs on. While it is the same, so is the set-up.
#[derive(PartialEq)]
pub(super) struct Turn {
    state: RideState,
    /// The steps with what was added to them: others only if that has changed.
    steps: Arc<[Step]>,
    step: Option<usize>,
    intensity: u16,
    is_trainer: bool,
    other_is_trainer: Option<bool>,
    matching: Option<Matching>,
    race: Option<RaceStage>,
}

impl Turn {
    pub(super) fn of(ride: &RideSnapshot) -> Self {
        Self {
            state: ride.state,
            steps: Arc::clone(&ride.steps),
            step: ride.step.map(|step| step.index),
            intensity: ride.intensity_percent,
            is_trainer: ride.power.is_trainer,
            other_is_trainer: ride.second_power.as_ref().map(|other| other.is_trainer),
            matching: ride.control.map(|control| control.matching),
            race: ride.race.as_ref().map(|race| race.stage),
        }
    }
}

impl Stage {
    pub(super) fn setup(&self, launch: &Launch, snapshot: &RideSnapshot) -> RideSetup {
        let zones = &launch.config.zones;
        let aim = launch.protocol.and_then(FtpProtocol::aim);
        let planned = coach_session::total_duration(&snapshot.steps);
        RideSetup {
            title: launch.title.clone(),
            kind: launch.context.kind(),
            ride_kind: launch.context.kind().word(),
            protocol: launch.context.kind().protocol(),
            ftp_w: snapshot.ftp.map(|ftp| ftp.0),
            no_ftp_text: snapshot.ftp.is_none().then(|| {
                let tested = snapshot.assumed_ftp.map(|_| TESTED_WITHOUT_FTP);
                tested.unwrap_or(RIDDEN_WITHOUT_FTP).to_owned()
            }),
            workout: workout(snapshot, zones, aim),
            offers: offers(snapshot, launch.context.kind()),
            end_question: end_question(snapshot),
            planned: (!planned.is_zero()).then(|| Span::length(planned)),
            // Only a workout has one, and with it an FTP.
            strip: drawn_by(snapshot)
                .map(|ftp| strip(snapshot, ftp, zones, aim))
                .unwrap_or_default()
                .into(),
            steps: snapshot.steps.iter().map(|s| s.name.to_string()).collect(),
            zone_bar: snapshot
                .ftp
                .map(|ftp| segments(ftp, zones).to_vec())
                .unwrap_or_default(),
            course: self.course.as_ref().map(|course| Arc::clone(&course.view)),
            world: launch.context.world.clone(),
        }
    }

    pub(super) fn road(&self, launch: &Launch) -> Option<RideRoad> {
        let road = self.course.as_ref()?;
        Some(road::road(road, launch.context.world.clone()))
    }

    pub(super) fn live(&self, ride: &RideSnapshot, graph: &mut Graph) -> LiveRide {
        let zones = &self.rider.power_zones;
        let on_bar = |watts: Watts| Some(position(watts, ride.ftp?, zones));
        let zone = |watts: Watts| power_zone(zones, watts.as_f64(), ride.ftp?);
        let pedalled = ride.power_3s.filter(|watts| watts.0 > 0);
        let planned = coach_session::total_duration(&ride.steps);
        let has_workout = !ride.steps.is_empty();
        let heart_rate_zone =
            ride.heart_rate
                .zip(zone_reference(&self.rider))
                .map(|(bpm, reference)| {
                    let zones = &self.rider.heart_rate_zones;
                    zones.index_of(f64::from(bpm.0), reference) as ZoneNumber + 1
                });
        // Past the end of the course the road goes on, but not the course.
        let place = self.course.as_ref().map(|course| {
            let length = course.view.length_m;
            let done = course.course.on_the_lap(Metres(on_the_road(ride)));
            (done.0, length, ahead(&course.course, done.0))
        });
        let laps = ride.course.filter(|_| {
            let course = self.course.as_ref();
            course.is_some_and(|course| course.view.is_repeating)
        });
        let lap_text = laps.map(road::lap_text);
        let speed_kmh = ride.speed.map(|speed| speed.0 * 3.6);
        let place_line = self.course.as_ref().map(|course| {
            let in_lap = laps.map(|course| course.distance_in_lap.0.abs());
            place_line(
                &course.view.name,
                lap_text.as_deref(),
                in_lap.or(ride.distance.map(|_| on_the_road(ride))),
                speed_kmh,
                ride.course.map(|course| course.climbed.0),
            )
        });
        let (step, next) = (ride.current_step(), ride.next_step());
        let next_length = next.map(|step| length(step.length()));
        let next_aim = next.map(|step| target_text(ride, step.target, false));
        // Who stands still is not told that he is under his target.
        let adherence = pedalled
            .filter(|_| !progress(ride.state).is_paused())
            .zip(ride.target)
            .map(|(power, target)| adherence(power, target));
        let power_source = PowerSource::of_trainer(ride.power.is_trainer);
        let second = ride.second_power.as_ref();
        let second_from = second.map(|power| PowerSource::of_trainer(power.is_trainer));
        // In a virtual gear the trainer holds the road of the gear; the rider is told of the
        // one he rides on.
        let held = ride.resistance.and_then(|resistance| {
            let held = resistance.held?;
            let is_geared = ride.gears.is_some() && matches!(held, Load::Road(_));
            Some(resistance.aim.filter(|_| is_geared).unwrap_or(held))
        });
        LiveRide {
            progress: progress(ride.state),
            is_paused: progress(ride.state).is_paused(),
            standstill: rolls_out(ride)
                .or_else(|| standstill(ride.state, ride.race.as_ref().map(|race| race.stage))),
            pause: match ride.state {
                RideState::Paused(PauseCause::Rider) => Some(PauseWord::Asked),
                RideState::Paused(PauseCause::NotPedalling) => Some(PauseWord::NotPedalling),
                RideState::Paused(PauseCause::TrainerLost) => Some(PauseWord::TrainerLost),
                RideState::Paused(PauseCause::PowerLost) => Some(PauseWord::PowerLost),
                RideState::Paused(PauseCause::Slept(_)) => Some(PauseWord::Slept),
                RideState::Ready | RideState::Riding | RideState::Finished => None,
            },
            elapsed: Span::ridden(ride.elapsed),
            remaining: has_workout.then(|| Span::left(ride.remaining)),
            strip_position: if has_workout {
                ride.position().div_duration_f32(planned)
            } else {
                0.0
            },
            step: ride.step.map(|step| step.index),
            step_text: ride
                .step
                .map(|step| format!("Step {} of {}", step.index + 1, ride.steps.len())),
            step_name: step.map(|step| step.name.to_string()),
            step_target: step.map(|step| target_text(ride, step.target, true)),
            step_left: ride.step.map(|step| Span::left(step.remaining)),
            step_elapsed: ride.step.map(|step| Span::ridden(step.elapsed)),
            step_done_text: ride.step.zip(step).map(|(at, step)| {
                let (done, length) = (Span::ridden(at.elapsed), Span::length(step.length()));
                format!("{} of {}", done.text, length.text)
            }),
            step_length: step.map(|step| Span::length(step.length())),
            step_progress: ride.step.map(|step| {
                let length = step.elapsed + step.remaining;
                if length.is_zero() {
                    1.0
                } else {
                    step.elapsed.div_duration_f32(length)
                }
            }),
            next_name: next.map(|step| step.name.to_string()),
            next_target: next_length
                .as_ref()
                .zip(next_aim.as_ref())
                .map(|(length, aim)| format!("{length} · {aim}")),
            next_length,
            next_aim,
            power_3s_w: ride.power_3s.map(|watts| watts.0),
            power_w: ride.power.watts.map(|watts| watts.0),
            power_source: ride.power.source.to_string(),
            power_source_kind: power_source,
            power_source_text: power_source.label().to_owned(),
            power_from: power_source,
            power_from_text: power_source.label().to_owned(),
            second_power_w: ride
                .second_power
                .as_ref()
                .and_then(|power| Some(power.watts?.0)),
            second_power_source: ride.second_power.as_ref().map(|p| p.source.to_string()),
            second_power_from: second_from,
            second_power_from_text: second_from.map(|source| source.label().to_owned()),
            step_average_w: ride.step_average.map(|watts| watts.0),
            target_w: ride.target.map(|watts| watts.0),
            adherence,
            adherence_text: adherence.map(Adherence::text),
            adherence_state: adherence.map(|adherence| match adherence {
                Adherence::OnTarget => AdherenceWord::OnTarget,
                Adherence::Under(_) => AdherenceWord::Under,
                Adherence::Over(_) => AdherenceWord::Over,
            }),
            adherence_w: adherence.and_then(|adherence| match adherence {
                Adherence::OnTarget => None,
                Adherence::Under(watts) | Adherence::Over(watts) => Some(watts),
            }),
            power_zone: pedalled.and_then(zone),
            target_zone: ride.target.and_then(zone),
            needle: ride.power_3s.and_then(on_bar),
            // In a race nothing is asked of him but what holds the wheel ahead.
            target_mark: match ride.race.as_deref() {
                Some(race) => hold_power(ride, race),
                None => ride.target,
            }
            .and_then(on_bar),
            zone_times: match ride.ftp {
                Some(_) => zone_times(&ride.time_in_zones),
                None => Vec::new(),
            },
            heart_rate: ride.heart_rate.map(|bpm| bpm.0),
            heart_rate_zone,
            cadence_rpm: ride.cadence.map(|rpm| rpm.0),
            speed_kmh,
            speed_mps: ride.speed.map(|speed| speed.0),
            speed_text: speed_kmh.map(|speed| format!("{speed:.1} km/h")),
            speed_number_text: speed_kmh.map(|speed| format!("{speed:.1}")),
            distance_text: ride.distance.map(|metres| distance(metres.0)),
            distance_number_text: ride
                .distance
                .map(|metres| format!("{:.1}", metres.0 / 1000.0)),
            distance_m: ride.distance.map(|metres| metres.0),
            lap: laps.map(|course| course.lap),
            lap_text,
            place_line,
            lap_distance_m: ride.course.map(|course| course.distance_in_lap.0),
            temperature_c: ride.temperature.map(|celsius| celsius.0),
            intensity_percent: ride.intensity_percent,
            resistance: held.map(load_text),
            held_kind: held.map(|load| match load {
                Load::Power(_) => HeldWord::Power,
                Load::Road(_) => HeldWord::Slope,
                Load::Level(_) => HeldWord::Level,
            }),
            held: held.map(|load| match load {
                Load::Power(watts) => f32::from(watts.0),
                Load::Road(road) => road.grade.0,
                Load::Level(level) => level.as_percent(),
            }),
            held_text: held.map(load_text),
            gears: ride.gears.map(gears),
            matching: ride.control.map(|control| control.describe().to_owned()),
            matching_state: ride.control.map(|control| match control.matching {
                Matching::On => MatchingWord::On,
                Matching::Off => MatchingWord::Off,
                Matching::TrainerIsReference => MatchingWord::NotNeeded,
            }),
            matching_text: ride.control.map(|control| control.describe().to_owned()),
            course_position: place
                .as_ref()
                .map(|(done, length, _)| (done / length) as f32),
            to_go_m: place.as_ref().map(|(done, length, _)| length - done),
            climbed_m: ride.course.map(|course| course.climbed.0),
            altitude_m: ride.course.map(|course| course.altitude.0),
            gradient_percent: ride.course.map(|course| course.gradient.0),
            ahead: place.map(|(_, _, ahead)| ahead).unwrap_or_default(),
            road: self.course.as_ref().and_then(|road| road::live(road, ride)),
            graph: graph.now(ride, self.course.as_ref()),
            // Whoever tells the race from one moment to the next puts it here.
            race: None,
            alerts: ride
                .alerts
                .iter()
                .map(|alert| AlertText::new(alert.title(), alert.explanation()))
                .collect(),
        }
    }
}

fn gears(status: GearStatus) -> LiveGears {
    let (mode, mode_text) = match status.mode {
        ShiftMode::Manual => (ShiftingWord::Manual, "Manual"),
        ShiftMode::Synchro => (ShiftingWord::Synchro, "Synchro"),
    };
    LiveGears {
        text: status.gear.to_string(),
        front: status.gear.front,
        rear: status.gear.rear,
        index: status.place.map(|(index, _)| index),
        count: status.place.map(|(_, count)| count),
        mode,
        mode_text: mode_text.to_owned(),
        can_shift_up: status.can_shift_up,
        can_shift_down: status.can_shift_down,
        can_shift_front_up: status.can_shift_front_up,
        can_shift_front_down: status.can_shift_front_down,
        offers: of_gears(&status),
        limit_text: status
            .is_beyond_trainer
            .then(|| "The trainer cannot make this gear any harder here.".to_owned()),
    }
}

/// The same on the grid of a race that begins with a neutral roll-out.
fn rolls_out(ride: &RideSnapshot) -> Option<AlertText> {
    let car = ride.race.as_ref()?.roll_out.as_ref()?;
    (ride.state == RideState::Ready).then(|| {
        let words = format!(
            "Pedal to roll out behind the lead car; racing starts after {}.",
            road_length(car.left_m)
        );
        AlertText::new("Start pedalling", &words)
    })
}

/// Why nothing moves. Once everybody is home nobody waits for him any more: he is on a ride
/// like any other, until he ends it.
fn standstill(state: RideState, race: Option<RaceStage>) -> Option<AlertText> {
    let progress = progress(state);
    let missing = match state {
        RideState::Paused(PauseCause::Slept(missing)) => missing,
        _ => Missing::default(),
    };
    match race {
        Some(stage) if stage != RaceStage::Over || !progress.is_paused() => {
            progress.standstill_of_race(missing)
        }
        _ => progress.standstill(missing),
    }
}

fn progress(state: RideState) -> Progress {
    match state {
        RideState::Ready => Progress::Ready,
        RideState::Riding => Progress::Riding,
        RideState::Paused(PauseCause::Rider) => Progress::Paused,
        RideState::Paused(PauseCause::NotPedalling) => Progress::PausedNotPedalling,
        RideState::Paused(PauseCause::TrainerLost) => Progress::PausedTrainerLost,
        RideState::Paused(PauseCause::PowerLost) => Progress::PausedPowerLost,
        RideState::Paused(PauseCause::Slept(_)) => Progress::PausedSlept,
        RideState::Finished => Progress::Finished,
    }
}

/// A target at the intensity of the ride, if wanted with its share of FTP.
fn target_text(ride: &RideSnapshot, target: StepTarget, with_share: bool) -> String {
    let StepTarget::Power { from, to } = target else {
        return "your choice".to_owned();
    };
    let (from, to) = (ride.at_intensity(from).0, ride.at_intensity(to).0);
    if from != to {
        return format!("{from} → {to} W");
    }
    match ride.ftp.filter(|_| with_share) {
        Some(ftp) => {
            let share = f64::from(from) / ftp.as_f64() * 100.0;
            format!("{from} W · {share:.0} % FTP")
        }
        None => format!("{from} W"),
    }
}

/// What a trainer holds, in words.
fn load_text(load: Load) -> String {
    match load {
        Load::Power(watts) => format!("{} W", watts.0),
        Load::Road(road) => format!("{:.1} %", road.grade.0),
        Load::Level(level) => format!("level {:.0} %", level.as_percent()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The others are spoken of for as long as they wait for him, and as long as they would
    /// ride away from him.
    #[test]
    fn a_race_that_is_over_pauses_like_any_ride() {
        let causes = [
            (PauseCause::Rider, "until you carry on"),
            (PauseCause::NotPedalling, "Pedal to carry on"),
            (PauseCause::TrainerLost, "Trainer lost"),
            (PauseCause::PowerLost, "No power."),
            (
                PauseCause::Slept(Missing::default()),
                "The computer slept. ",
            ),
        ];
        for (cause, reason) in causes {
            let state = RideState::Paused(cause);
            let told = |stage| standstill(state, stage).map(|said| said.text);
            let alone = told(None);
            assert_eq!(told(Some(RaceStage::Over)), alone);
            let alone = alone.unwrap_or_default();
            assert!(alone.contains(reason), "{alone}");
            assert!(!alone.contains("Everybody") && !alone.contains("others"));
            for stage in [RaceStage::Racing, RaceStage::Finished] {
                let raced = told(Some(stage)).unwrap_or_default();
                assert!(raced.starts_with("Race paused"), "{raced}");
                assert!(raced.contains(reason), "{raced}");
            }
        }
        // Pedalling is asked for where it is enough, and else what is waited for is named.
        for (trainer, power) in [(false, false), (true, false), (false, true), (true, true)] {
            let state = RideState::Paused(PauseCause::Slept(Missing { trainer, power }));
            let told = |stage| standstill(state, stage).map(|said| said.text);
            let raced = told(Some(RaceStage::Racing)).unwrap_or_default();
            assert_eq!(raced.contains("Pedal to carry on"), !trainer && !power);
            assert_eq!(
                raced.contains("Waiting for the trainer."),
                trainer && !power
            );
            assert_eq!(
                raced.contains("the trainer and the power meter"),
                trainer && power
            );
            assert_eq!(raced.contains("urn the cranks"), power);
            // Nobody else waits for his power.
            let alone = told(None).unwrap_or_default();
            assert_eq!(alone.contains("Pedal to carry on"), !trainer);
            assert_eq!(alone.contains("Waiting for the trainer"), trainer);
            assert_eq!(told(Some(RaceStage::Over)).as_deref(), Some(&*alone));
        }
        // The rider has ended it.
        let ended = standstill(RideState::Finished, Some(RaceStage::Over));
        assert_eq!(ended.map(|said| said.title).as_deref(), Some("Race over"));
        assert_eq!(standstill(RideState::Riding, Some(RaceStage::Over)), None);
    }
}
