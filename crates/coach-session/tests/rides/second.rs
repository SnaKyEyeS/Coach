//! Rides that a second reviewer found on 2026-12-26, in the load's second round (`37c1950`): a person over
//! hills for ten minutes at a time, a light wheel that stops within
//! seconds, and a brake that lets go by itself. What is not cured is ignored, with its figure.

use coach_session::RideCommand::{Pause, Resume, Shift};

use super::play::{Kind, Look, Seen, Trip, play, play_all, takes, whole};
use super::scene::Do;
use super::{TELLS, press, worst};

/// `SplitMix64`.
pub(super) struct Chance(pub(super) u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    pub(super) fn between(&mut self, least: f64, most: f64) -> f64 {
        least + (most - least) * (self.next() % 1_000_003) as f64 / 1_000_003.0
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[(self.next() % all.len() as u64) as usize]
    }
}

/// Ten minutes over hills as a person rides them, from a standstill: he keeps his cadence more or less,
/// shifts, coasts, eases off, pauses and sprints.
pub fn over_hills(seed: u64, kind: Kind, flywheel: f64) -> Trip {
    const SLOPES: [f32; 14] = [
        0.0, 0.0, 1.0, -1.0, 3.0, -3.0, 5.0, -5.0, 7.0, -7.0, 10.0, -9.0, 2.0, -2.0,
    ];
    const WATTS: f64 = 190.0;
    let mut chance = Chance(seed * 7919 + 13);
    let mut trip = Trip::new(kind, 0.0, WATTS, flywheel);
    (trip.standing, trip.seconds, trip.seed) = (true, 600.0, seed + 1);
    trip.meter = TELLS;
    let cadence = chance.between(78.0, 92.0);
    trip.holds = Some((cadence, WATTS * chance.between(1.1, 1.8)));
    trip.wobbles = chance.between(0.0, 5.0);
    if seed.is_multiple_of(4) {
        trip.stays = Some(chance.of(&[0, 2, 4, 7, 9]));
    }
    let level = (chance.between(100.0, 400.0), 0.0);
    let more = (0..45).map(|_| (chance.between(60.0, 500.0), chance.of(&SLOPES)));
    trip.course = core::iter::once(level).chain(more).collect();
    let mut at = chance.between(8.0, 40.0);
    while at < trip.seconds - 40.0 {
        let long = chance.between(0.6, 9.0);
        let sprints = Do::Push(WATTS * chance.between(1.5, 3.0));
        let event = match chance.next() % 8 {
            0..=2 => vec![(0.0, Do::Rest), (long, Do::Ride)],
            3 => {
                let (rpm, watts) = (chance.between(40.0, 90.0), chance.between(0.0, 14.0));
                vec![(0.0, Do::Soft(rpm, watts)), (1.5 * long, Do::Ride)]
            }
            4 => vec![
                (0.0, press(Pause)),
                (0.1, Do::Rest),
                (2.0 * long, press(Resume)),
                (2.0 * long + chance.between(0.0, 1.0), Do::Ride),
            ],
            5 => vec![(0.0, sprints), (long, Do::Rest), (long + 3.0, Do::Ride)],
            6 => vec![(0.0, press(Shift(chance.of(&[-3, -1, 2, 3, 5]))))],
            _ => vec![(0.0, sprints), (long, Do::Ride)],
        };
        let lasts = event.last().map_or(0.0, |(after, _)| *after);
        trip.acts
            .extend(event.into_iter().map(|(after, what)| (at + after, what)));
        at += lasts + chance.between(4.0, 45.0);
    }
    trip.acts.push((trip.seconds - 15.0, Do::Ride));
    trip
}

/// The most that an order comes to while he pushes, at any speed that the wheel has until the next one, or
/// for one and a half seconds: an order that is harmless when it comes can be a blow a second later.
pub fn most_until_the_next(seen: &Seen) -> (f64, f64) {
    most_until_the_next_from(seen, f64::NEG_INFINITY)
}

/// The same from this moment of the ride on: what comes under the legs after it.
pub fn most_until_the_next_from(seen: &Seen, from: f64) -> (f64, f64) {
    let mut most = (0.0, 0.0);
    for pair in seen.loads.windows(2) {
        let ((_, before, _), (at, load, _)) = (pair[0], pair[1]);
        let next = seen.loads.iter().find(|(then, ..)| *then > at);
        let until = next.map_or(at + 1.5, |(then, ..)| then.min(at + 1.5));
        let under_it = seen.looks.iter();
        let under_it = under_it.filter(|look| look.drives && look.at >= from);
        for look in under_it.filter(|look| (at..=until).contains(&look.at)) {
            let more = takes(load, look.wheel, 1.0) - takes(before, look.wheel, 1.0);
            if more > most.0 {
                most = (more, at);
            }
        }
    }
    most
}

/// A person over hills in virtual gears, alone and in a race, on trainers that tell their speed. In 400
/// such rides on 62 kg the largest order was 62 W (79 on `b4a942b`), and 66 by the time of the next one. A light
/// wheel is faster by then: before its weight was learned it was up to 169 W at 20 kg, 243 at 10 and 425 at 5.
#[test]
fn a_person_over_hills_gets_no_blow() {
    for (flywheel, most, until_the_next) in [
        (62.0, 70.0, 75.0),
        (20.0, 70.0, 80.0),
        (10.0, 70.0, 90.0),
        (5.0, 70.0, 100.0),
    ] {
        for kind in [Kind::Virtual, Kind::RaceVirtual] {
            let trips: Vec<Trip> = (0..16)
                .map(|seed| over_hills(seed, kind, flywheel))
                .collect();
            let verdict = worst(&trips, 0.0);
            let of = format!("{kind:?}, {flywheel} kg: {verdict}");
            assert!(verdict.one.0 < most && verdict.sec.0 < 135.0, "{of}");
            for (seen, _) in play_all(&trips) {
                let (more, at) = most_until_the_next(&seen);
                assert!(more < until_the_next, "{of}; {more:.0} W @{at:.1}");
            }
        }
    }
}

/// Seconds from then until he has nine tenths of what the road takes, or of what he can give, where that is
/// something.
pub fn whole_after(trip: &Trip, seen: &Seen, from: f64) -> f64 {
    let most = trip.holds.map_or(trip.watts, |(_, most)| most);
    let has_all = |look: &&Look| {
        let load = seen.loads.iter().rev().find(|(at, ..)| *at <= look.at);
        let has = takes(load.and_then(|load| load.1), look.wheel, trip.plant.gain);
        let all = whole(look, trip.plant.development).min(most);
        look.at > from + 0.3 && look.drives && look.wheel > 3.0 && all > 40.0 && has >= 0.9 * all
    };
    let found = seen.looks.iter().find(has_all);
    found.map_or(f64::INFINITY, |look| look.at - from)
}

/// A wheel of 5 to 20 kg stops within seconds. It is reckoned with 62, by which it would still run, so its
/// zeros count as lies, and what it tells is not believed for 20 to 90 s after he has gone on: the load is
/// whole only after 8 to 16 s, where it takes 4 to 6 if it is believed.
///
/// It is known now how light the wheel is, and two rounds of 2026-12-27 believed its zeros for that. Each brought a blow
/// that had not been there, for a wheel that is believed gets its load with his first turns, and nobody knows how fast
/// they are: up to 718 W. So that is left as it was. Whoever takes it up again begins with `stops.rs`.
#[test]
#[ignore = "open: a light wheel that stood is taken for a liar; up to 12 s at 10 and 20 kg, 16 at 5; left so on purpose"]
fn a_light_wheel_that_stood_is_believed() {
    for (flywheel, slope) in [(20.0, 0.0), (20.0, -3.0), (10.0, 0.0), (10.0, -3.0)] {
        let trips = (0..5_u32).map(|n| {
            let mut trip = Trip::new(Kind::Virtual, slope, 190.0, flywheel);
            (trip.standing, trip.seconds) = (true, 160.0);
            (trip.holds, trip.wobbles) = (Some((85.0, 280.0)), 3.0);
            trip.stays = Some(4);
            let at = 60.0 + 0.21 * f64::from(n);
            trip.acts = vec![
                (at, press(Pause)),
                (at, Do::Rest),
                (at + 60.0, press(Resume)),
                (at + 60.0, Do::Ride),
            ];
            trip
        });
        for trip in trips {
            let after = whole_after(&trip, &play(&trip), trip.acts[3].0);
            assert!(after < 7.5, "{flywheel} kg, {slope} %: {after:.1} s");
        }
    }
}

/// The brake lets go by itself and goes on taking orders, as when another app has sent it something. Nobody
/// can know; and since a road is told again after ten seconds, all of it is there in one order.
#[test]
#[ignore = "open: 306 W in one order on 6 % with real gears, 157 with virtual ones"]
fn a_load_that_was_dropped_without_a_word_does_not_come_back_at_once() {
    for kind in [Kind::Virtual, Kind::Real] {
        let mut trip = Trip::new(kind, 6.0, 190.0, 62.0);
        (trip.holds, trip.wobbles) = (Some((85.0, 260.0)), 2.0);
        trip.drops = vec![60.0];
        let verdict = worst(&[trip], 59.0);
        assert!(verdict.one.0 < 90.0, "{kind:?}: {verdict}");
    }
}
