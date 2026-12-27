use super::*;
use crate::journal::{Athlete, Capability, PauseCause, ReferenceReason, TravelRecord};

const PEDALS: u32 = 1;
const TRAINER: u32 = 2;

fn header() -> Header {
    let athlete = Athlete {
        ftp_w: 200,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("test", jiff::Timestamp::UNIX_EPOCH, athlete);
    let device = |source, role| DeviceRecord {
        source,
        id: source.to_string(),
        name: None,
        capabilities: vec![Capability::Power],
        roles: vec![role],
    };
    header.devices = vec![
        device(PEDALS, Role::PowerReference),
        device(TRAINER, Role::ControlledTrainer),
    ];
    header
}

fn replay(entries: &[(u64, Body)]) -> Result<Ride, ReplayError> {
    let mut replay = Replay::new(header());
    for (at, body) in entries {
        replay.apply(&Entry::new(Instant(*at), body.clone()));
    }
    replay.finish()
}

fn power(src: u32, w: i16) -> Body {
    Body::Power { src, w }
}

fn pause() -> Body {
    Body::Pause {
        reason: PauseCause::User,
    }
}

fn finished() -> Body {
    Body::Finished {
        reason: FinishCause::Stopped,
    }
}

fn powers(ride: &Ride) -> Vec<Option<f64>> {
    ride.seconds().map(|second| second.power).collect()
}

#[test]
fn a_second_is_the_mean_of_its_samples_and_is_held_for_three() -> Result<(), ReplayError> {
    let ride = replay(&[
        (0, Body::Start),
        (100, power(PEDALS, 100)),
        (900, power(PEDALS, 200)),
        // The boundary itself belongs to the next second.
        (1000, power(PEDALS, 300)),
        (7000, finished()),
    ])?;
    let held = Some(300.0);
    assert_eq!(
        powers(&ride),
        [Some(150.0), held, held, held, held, None, None]
    );
    let ends: Vec<_> = ride.seconds().map(|second| second.at.0).collect();
    assert_eq!(ends, [1000, 2000, 3000, 4000, 5000, 6000, 7000]);
    Ok(())
}

#[test]
fn a_pause_has_no_seconds_holds_nothing_and_takes_no_samples() -> Result<(), ReplayError> {
    let ride = replay(&[
        (0, Body::Start),
        (200, power(PEDALS, 100)),
        (1500, pause()),
        (5000, power(PEDALS, 999)),
        (10_000, Body::Resume),
        (12_200, finished()),
    ])?;
    // Second 1 is half before and half after the pause.
    assert_eq!(powers(&ride), [Some(100.0), None, None]);
    let ends: Vec<_> = ride.seconds().map(|second| second.at.0).collect();
    assert_eq!(ends, [1000, 10_500, 11_500]);
    assert_eq!(ride.timer, Duration::from_millis(3700));
    assert_eq!(ride.elapsed(), Duration::from_millis(12_200));
    Ok(())
}

#[test]
fn each_quantity_comes_from_the_right_device() -> Result<(), ReplayError> {
    let ride = replay(&[
        (0, Body::Start),
        (10, power(PEDALS, 210)),
        (20, power(TRAINER, 200)),
        (
            30,
            Body::Cadence {
                src: TRAINER,
                rpm: 80.0,
            },
        ),
        (
            40,
            Body::Cadence {
                src: PEDALS,
                rpm: 90.0,
            },
        ),
        (
            50,
            Body::Travel(TravelRecord {
                distance_m: 7.0,
                speed_mps: 7.0,
            }),
        ),
        // Its flywheel, in some gear: not the ride's speed.
        (
            55,
            Body::Speed {
                src: TRAINER,
                mps: 11.0,
            },
        ),
        (
            60,
            Body::Balance {
                src: PEDALS,
                percent: 48.0,
                leg: Leg::Left,
            },
        ),
        (
            1500,
            Body::Reference {
                src: TRAINER,
                reason: ReferenceReason::Fallback,
            },
        ),
        (1600, power(PEDALS, 220)),
        (1700, power(TRAINER, 190)),
        (2000, finished()),
    ])?;
    let seconds: Vec<_> = ride.seconds().collect();
    assert_eq!(seconds[0].power, Some(210.0));
    assert_eq!(seconds[0].power2, Some(200.0));
    assert_eq!(seconds[0].cadence, Some(90.0));
    assert_eq!(seconds[0].right_balance, Some(52.0));
    assert_eq!(seconds[0].speed, Some(7.0));
    assert_eq!(seconds[0].distance_m, Some(7.0));
    assert_eq!(seconds[0].position, None);
    assert_eq!(seconds[1].power, Some(190.0));
    assert_eq!(seconds[1].power2, Some(220.0));
    assert_eq!(seconds[1].cadence, Some(80.0));
    // Held, and the odometer stands.
    assert_eq!(seconds[1].distance_m, Some(7.0));
    Ok(())
}

#[test]
fn a_lost_link_ends_the_hold() -> Result<(), ReplayError> {
    let ride = replay(&[
        (0, Body::Start),
        (10, power(PEDALS, 210)),
        (
            1100,
            Body::Link {
                src: PEDALS,
                state: LinkStatus::Lost,
                capability: None,
            },
        ),
        (2000, finished()),
    ])?;
    assert_eq!(powers(&ride), [Some(210.0), None]);
    Ok(())
}

#[test]
fn laps_cover_the_timer_without_gap_or_overlap() -> Result<(), ReplayError> {
    let lap = |index| Body::Lap {
        index,
        step: index,
        timer_ms: 0,
        elapsed_ms: 0,
        end: crate::journal::LapEndCause::Completed,
    };
    let ride = replay(&[
        (0, Body::Start),
        (0, Body::StepStarted { step: 0 }),
        (2500, lap(0)),
        (2500, Body::StepStarted { step: 1 }),
        (3000, pause()),
        (8000, Body::Resume),
        (9000, lap(1)),
        (9000, Body::StepStarted { step: 2 }),
        // Stopped with nothing of step 2 ridden: no empty lap.
        (9000, finished()),
        (20_000, power(PEDALS, 1)),
    ])?;
    let laps: Vec<_> = ride.laps().copied().collect();
    assert_eq!(laps.len(), 2);
    assert_eq!(laps[0].timer, Duration::from_millis(2500));
    assert_eq!(laps[1].timer, Duration::from_millis(1500));
    assert_eq!(laps[1].elapsed, Duration::from_millis(6500));
    assert_eq!(laps[0].timer + laps[1].timer, ride.timer);
    assert_eq!(ride.ended_at, Instant(9000));
    Ok(())
}

#[test]
fn a_boundary_found_late_is_put_where_it_was() -> Result<(), ReplayError> {
    let lap = Body::Lap {
        index: 0,
        step: 0,
        timer_ms: 2500,
        elapsed_ms: 2500,
        end: crate::journal::LapEndCause::Completed,
    };
    let ride = replay(&[
        (0, Body::Start),
        (2900, power(PEDALS, 100)),
        (2500, lap),
        (4000, finished()),
    ])?;
    let timers: Vec<_> = ride.laps().map(|lap| lap.timer.as_millis()).collect();
    assert_eq!(timers, [2500, 1500]);
    Ok(())
}

#[test]
fn a_ride_ending_in_a_pause_has_one_final_stop() -> Result<(), ReplayError> {
    let ride = replay(&[(0, Body::Start), (1500, pause()), (9000, finished())])?;
    let changes: Vec<_> = ride
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Timer(at, change) => Some((at.0, *change)),
            _ => None,
        })
        .collect();
    assert_eq!(changes, [(0, TimerChange::Start), (1500, TimerChange::End)]);
    assert_eq!(ride.elapsed(), Duration::from_secs(9));
    Ok(())
}

#[test]
fn climbing_and_distance_follow_the_course() -> Result<(), ReplayError> {
    let at = |distance_m, altitude_m| {
        Body::Position(PositionRecord {
            distance_m,
            altitude_m,
            gradient_pct: 0.0,
            lat: None,
            lon: None,
            speed_mps: Some(7.0),
        })
    };
    let ride = replay(&[
        (0, Body::Start),
        (10, at(7.0, 10.0)),
        (1010, at(14.0, 11.0)),
        (2010, at(21.0, 10.5)),
        (3010, at(28.0, 12.5)),
        (4000, finished()),
    ])?;
    let last = ride.seconds().last();
    assert_eq!(last.and_then(|s| s.distance_m), Some(28.0));
    assert_eq!(last.and_then(|s| s.ascent_m), Some(3.0));
    assert_eq!(last.and_then(|s| s.speed), Some(7.0));
    Ok(())
}

#[test]
fn nothing_recorded_is_said_so() {
    for entries in [
        &[][..],
        &[(0, power(PEDALS, 1))],
        &[(0, Body::Start), (999, finished())],
    ] {
        assert!(matches!(replay(entries), Err(ReplayError::NothingRecorded)));
    }
}

#[test]
fn a_damaged_time_cannot_make_an_endless_ride() -> Result<(), ReplayError> {
    let ride = replay(&[
        (0, Body::Start),
        (1000, power(PEDALS, 1)),
        (u64::MAX / 2, power(PEDALS, 1)),
        (3000, finished()),
    ])?;
    assert_eq!(ride.seconds().count(), 3);
    Ok(())
}

// ---- Lines that are missing --------------------------------------------------

fn travel(distance_m: f64) -> Body {
    Body::Travel(TravelRecord {
        distance_m,
        speed_mps: 8.0,
    })
}

/// A minute of riding from this second on, as a session writes it.
fn riding(from_s: u64, w: i16) -> Vec<(u64, Body)> {
    (0..60)
        .flat_map(|second| {
            let at = (from_s + second) * 1000;
            [
                (at + 500, power(PEDALS, w)),
                (at + 1000, travel(((from_s + second + 1) * 8) as f64)),
            ]
        })
        .collect()
}

#[test]
fn a_ride_whose_start_is_missing_is_a_ride() -> Result<(), ReplayError> {
    // Waiting on the bike with the strap on, then the disk is full for the start.
    let mut entries = vec![
        (0, Body::HeartRate { src: 3, bpm: 70 }),
        (900, power(PEDALS, 3)),
    ];
    entries.extend(riding(100, 150));
    let ride = replay(&entries)?;
    assert!(ride.is_start_missing);
    assert_eq!(ride.started_at, Instant(101_000));
    assert_eq!(ride.timer, Duration::from_secs(59));

    // Only the line itself is damaged: what is written right after it says when.
    entries.insert(2, (100_250, Body::StepStarted { step: 0 }));
    let ride = replay(&entries)?;
    assert_eq!(ride.started_at, Instant(100_250));

    // With the line it is no other ride than before.
    entries.insert(2, (100_250, Body::Start));
    let whole = replay(&entries)?;
    assert!(!whole.is_start_missing);
    assert_eq!((whole.timer, whole.elapsed()), (ride.timer, ride.elapsed()));
    assert_eq!(powers(&whole), powers(&ride));
    Ok(())
}

#[test]
fn samples_alone_are_a_ride_if_there_are_enough() -> Result<(), ReplayError> {
    let samples = |seconds: u64, w| -> Vec<_> {
        (0..seconds)
            .map(|second| (30_000 + second * 1000, power(PEDALS, w)))
            .collect()
    };
    let ride = replay(&samples(3600, 150))?;
    assert_eq!(ride.started_at, Instant(30_000));
    assert_eq!(ride.timer, Duration::from_secs(3599));
    // The timer had run before a pause, a lap or the end.
    let mut entries = samples(600, 150);
    entries.push((630_000, pause()));
    let ride = replay(&entries)?;
    assert_eq!(ride.timer, Duration::from_secs(600));
    // Two turns of the cranks, or an hour of waiting, are none.
    for entries in [samples(3, 150), samples(3600, 5)] {
        assert!(matches!(
            replay(&entries),
            Err(ReplayError::NothingRecorded)
        ));
    }
    Ok(())
}

#[test]
fn a_reference_chosen_before_the_missing_start_holds() -> Result<(), ReplayError> {
    let reference = |src| Body::Reference {
        src,
        reason: ReferenceReason::User,
    };
    let ride = replay(&[
        (0, power(PEDALS, 100)),
        (0, power(TRAINER, 200)),
        (2500, reference(TRAINER)),
        (3000, power(TRAINER, 200)),
        (4000, pause()),
    ])?;
    let reference: Vec<_> = powers(&ride);
    assert_eq!(
        reference,
        [Some(100.0), Some(100.0), Some(200.0), Some(200.0)]
    );
    Ok(())
}

#[test]
fn a_ride_whose_resume_is_missing_goes_on() -> Result<(), ReplayError> {
    let mut entries = vec![(0, Body::Start)];
    entries.extend(riding(0, 150));
    entries.push((60_200, pause()));
    // Comes with the pause: the bicycle does not move on.
    entries.push((60_250, travel(480.5)));
    entries.push((70_000, power(PEDALS, 0)));
    let standing = replay(&entries)?;
    assert_eq!(standing.timer, Duration::from_millis(60_200));
    entries.extend(riding(100, 150));
    let ride = replay(&entries)?;
    // From the first second in which it is seen to move.
    assert_eq!(ride.timer, Duration::from_millis(60_200 + 59_000));
    Ok(())
}

#[test]
fn a_meter_that_counts_no_cadence_is_not_believed_beside_one_that_does() -> Result<(), ReplayError>
{
    let cadence = |src, rpm| Body::Cadence { src, rpm };
    let of = |trainer_w| -> Result<_, ReplayError> {
        let ride = replay(&[
            (0, Body::Start),
            (100, cadence(PEDALS, 0.0)),
            (200, power(PEDALS, 150)),
            (300, cadence(TRAINER, 88.0)),
            (400, power(TRAINER, trainer_w)),
            (1000, finished()),
        ])?;
        Ok(ride.seconds().next().and_then(|second| second.cadence))
    };
    assert_eq!(of(150)?, Some(88.0));
    // A KICKR goes on saying 88 for some seconds after the legs have stopped; its
    // power is at zero at once.
    assert_eq!(of(0)?, Some(0.0));
    Ok(())
}

// ---- Races ----------------------------------------------------------------------------

fn race_of_two() -> crate::journal::RaceRecord {
    use crate::journal::{BicycleRecord, RaceBotRecord, RaceRecord};
    RaceRecord {
        seed: 1,
        finish_m: 1000.0,
        road_width_m: 6.0,
        roll_out: None,
        course_digest: 7,
        start_m: 5.0,
        rider: BicycleRecord::from(coach_core::physics::RidingParameters::default()),
        bots: vec![RaceBotRecord {
            name: "Anna".to_owned(),
            ftp_w: 200.0,
            mass_kg: 60.0,
            style: coach_core::race::plan::Style::Steady,
            attacks: Vec::new(),
        }],
    }
}

/// With the result that is written at the end of a ride, and without it.
#[test]
fn a_race_is_told_whole_or_as_far_as_it_is_known() -> Result<(), Box<dyn std::error::Error>> {
    use crate::journal::{
        RaceEventKind, RaceEventRecord, RacePlaceRecord, RaceRankRecord, RaceStance,
    };
    let finished = |rider, rank, time_s| {
        Body::RaceEvent(RaceEventRecord {
            time_s,
            place_m: 1000.0,
            rider,
            event: RaceEventKind::Finished,
            rank: Some(rank),
        })
    };
    let place = |rank| {
        Body::RacePlace(RacePlaceRecord {
            is_neutral: false,
            rank,
            shelter: 0.0,
            stance: RaceStance::Free,
            wheel: None,
            gap_m: None,
            pushed_j: 0.0,
            braked_j: 0.0,
        })
    };
    let travel = |distance_m| {
        Body::Travel(TravelRecord {
            distance_m,
            speed_mps: 10.0,
        })
    };
    let read = |bodies: Vec<Body>| -> Result<RiddenRace, Box<dyn std::error::Error>> {
        let mut header = header();
        header.race = Some(race_of_two());
        let mut replay = Replay::new(header);
        replay.apply(&Entry::new(Instant(0), Body::Start));
        for (second, body) in (1..).zip(bodies) {
            replay.apply(&Entry::new(Instant(second * 1000), body));
        }
        Ok(replay.finish()?.race.ok_or("no race")?)
    };
    let done = |rider, rank, time_s, place_m| RaceRankRecord {
        rider,
        rank,
        time_s,
        place_m,
    };
    // Interrupted: who is home, and where he was.
    let known = read(vec![
        travel(400.0),
        place(2),
        finished(1, 1, 2.5),
        travel(700.0),
    ])?;
    assert_eq!(known.events.len(), 1);
    assert_eq!(
        known.result,
        [done(1, 1, Some(2.5), 1000.0), done(0, 2, None, 705.0)]
    );
    // He was home himself, and rode on.
    let known = read(vec![finished(0, 1, 2.5), place(1), travel(1400.0)])?;
    assert_eq!(known.result, [done(0, 1, Some(2.5), 1000.0)]);
    assert_eq!(known.person().map(|person| person.rank), Some(1));
    // As it was written at the end.
    let riders = vec![done(1, 1, None, 900.0), done(0, 2, None, 805.0)];
    let result = Body::RaceResult {
        riders: riders.clone(),
    };
    assert_eq!(read(vec![travel(800.0), place(2), result])?.result, riders);
    Ok(())
}
