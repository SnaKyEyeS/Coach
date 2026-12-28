//! What is known of the wheel only ever makes an order smaller, also where the road has less wind than he has
//! already, as in an easier gear: over states taken at random, and not only those that a ride comes to.

use super::*;
use crate::gears::road::{balance, told as as_told};

/// Numbers that look random and are the same every time.
pub(super) struct Chance(pub(super) u64);

impl Chance {
    pub(super) fn between(&mut self, least: f64, most: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        least + (most - least) * ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub(super) fn one_in(&mut self, of: f64) -> bool {
        self.between(0.0, of) < 1.0
    }

    fn road(&mut self) -> SimulationParameters {
        let road = SimulationParameters {
            grade: GradePercent(self.between(-8.0, 8.0) as f32),
            rolling_resistance: self.between(0.002, 0.01) as f32,
            wind_resistance: self.between(0.0, 1.2) as f32,
            ..SimulationParameters::default()
        };
        // In the steps in which it is told.
        as_told(&road, 0.0, balance(&road, 0.0, 80.0), 16.0, 80.0)
    }
}

/// One state in which an order is worked out: what he has, the road that he is to have, and where the wheel may be.
#[derive(Debug, Clone)]
struct State {
    asked: SimulationParameters,
    under_way: Option<(SimulationParameters, Rise)>,
    eased_to: f64,
    whole: SimulationParameters,
    span: Span,
    grows: Grows,
    rise: Rise,
}

impl State {
    fn any(chance: &mut Chance) -> Self {
        let mut rise = Rise::default();
        rise.earn(chance.between(0.0, 3000.0) as u64);
        let mut on_its_way = Rise::default();
        on_its_way.earn(3000);
        on_its_way.spend(chance.between(0.0, 60.0));
        let (asked, taken, whole) = (chance.road(), chance.road(), chance.road());
        let is_pending = chance.one_in(5.0);
        let slowest = chance.between(0.5, 12.0);
        let runs = slowest
            * if chance.one_in(2.0) {
                1.0
            } else {
                chance.between(1.0, 1.3)
            };
        let arrives = runs * chance.between(1.0, 1.6);
        Self {
            asked,
            under_way: is_pending.then_some((taken, on_its_way)),
            eased_to: if chance.one_in(3.0) {
                chance.between(0.5, 1.0)
            } else {
                1.0
            },
            whole,
            span: Span {
                slowest,
                slower: slowest * chance.between(0.7, 0.96),
                runs,
                arrives,
                // By this ride and by others the same, unless a test says otherwise.
                shown: arrives,
                fastest: (arrives * chance.between(1.0, 2.0)).min(25.0),
            },
            grows: Grows {
                is_light: chance.one_in(8.0),
                by_force: !is_pending && !chance.one_in(4.0),
                by_wind: !is_pending && !chance.one_in(8.0),
            },
            rise,
        }
    }

    /// The order, if with nothing known of the wheel it may be so fast, and by what is known so much faster.
    fn order(&self, gears: &VirtualGears, arrives: f64, fastest: f64) -> SimulationParameters {
        self.worked_out(&mut gears.clone(), [arrives, fastest, fastest])
    }

    /// The same with what this ride has shown and what is remembered of others apart, and the gears are as they are
    /// after it.
    fn worked_out(
        &self,
        gears: &mut VirtualGears,
        [arrives, shown, fastest]: [f64; 3],
    ) -> SimulationParameters {
        (gears.asked, gears.rise) = (self.asked, self.rise);
        let had = Had {
            asked: self.asked,
            under_way: self.under_way,
            eased_to: self.eased_to,
            mass: 80.0,
        };
        let span = Span {
            arrives,
            shown,
            fastest,
            ..self.span
        };
        gears.grow(&self.whole, &had, span, self.grows, 1.0)
    }
}

/// In any state the order for a wheel that may be faster asks for no more than the one with nothing known of it, at the
/// speed of the wheel and at every higher one, to within the steps in which a road is told. What sees to that only takes
/// from the order that there was before it (28.12, the order for a wheel that is taken to be so fast anyway): less slope,
/// and the same in all else.
#[test]
fn whatever_he_has_and_is_to_have_a_faster_wheel_never_makes_an_order_larger() {
    let gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut chance = Chance(1);
    // How often it was more than 5 W larger, with an order still under way and without.
    let mut larger = [0, 0];
    for _ in 0..200_000 {
        let state = State::any(&mut chance);
        let Span {
            runs,
            arrives,
            fastest,
            ..
        } = state.span;
        let unknown = state.order(&gears, arrives, arrives);
        let known = state.order(&gears, arrives, fastest);
        let unchecked = state.order(&gears, fastest, fastest);
        let of = format!("{state:?}: {known:?}, unchecked {unchecked:?}, unknown {unknown:?}");
        assert!(known.grade.0 <= unchecked.grade.0, "{of}");
        let as_steep = SimulationParameters {
            grade: known.grade,
            ..unchecked
        };
        assert_eq!(known, as_steep, "{of}");
        let more = |road: &SimulationParameters| {
            let at = |speed: f64| {
                let more = force(road, speed, 80.0) - force(&unknown, speed, 80.0);
                (more - a_step(80.0) - 0.0051 * speed.powi(2)) * speed
            };
            let speeds = (0..=20).map(|part| runs + (25.0 - runs) * f64::from(part) / 20.0);
            speeds.map(at).fold(0.0, f64::max)
        };
        let watts = more(&known);
        assert!(watts < 1.0, "{watts:.0} W, {of}");
        larger[usize::from(state.under_way.is_some())] += u32::from(more(&unchecked) > 5.0);
    }
    assert!(larger.iter().all(|times| *times > 50), "{larger:?}");
}

/// What was taken from an order counts as taken: the next one goes on from the road that the trainer was told, and not from
/// the larger one that it was worked out as. (Review of 2026-12-28.)
#[test]
fn the_next_order_goes_on_from_what_was_told() {
    let gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut chance = Chance(2);
    let mut lowered = 0;
    for _ in 0..100_000 {
        let state = State::any(&mut chance);
        let Span {
            arrives, fastest, ..
        } = state.span;
        let mut after = gears.clone();
        let told = state.worked_out(&mut after, [arrives, fastest, fastest]);
        assert_eq!(after.asked, told, "{state:?}");
        lowered += u32::from(told != state.order(&gears, fastest, fastest));
    }
    assert!(lowered > 50, "{lowered}");
}

/// The speed with which that is compared is the one of a wheel of which nothing is known, and what is known never makes it
/// slower.
#[test]
fn it_is_compared_with_the_speed_that_the_wheel_would_be_given_with_nothing_known() {
    let mut faster = 0;
    for mass in [5.0, 20.0] {
        for odd in ODD {
            ride(mass, odd, 160, |gears, _, at| {
                let span = |flywheel: Flywheel| {
                    let mut gears = gears.clone();
                    gears.flywheel = flywheel;
                    gears.span(gears.legs.cadence(at), &gears.had(false), at)
                };
                let unknown = span(Flywheel::new(&trainer()));
                for most in [3.0, 9.0, 30.0, 61.0] {
                    let known = span(Flywheel::shown(&trainer(), most));
                    let of = format!("{mass} kg, {odd:?}, {at:?}, {most} kg");
                    let fastest = known.fastest;
                    assert!(fastest >= known.arrives, "{of}: {known:?}");
                    let but_for_that = Span {
                        shown: known.arrives,
                        fastest: known.arrives,
                        ..known
                    };
                    assert_eq!(but_for_that, unknown, "{of}");
                    faster += u32::from(fastest > known.arrives);
                }
            });
        }
    }
    assert!(faster > 1000, "{faster}");
}

/// What is remembered of other rides only takes from the order that there would be with what this ride has shown alone, in
/// any state and however fast it lets the wheel be: a memory of another wheel is no worse than none. And one that lets it
/// be no faster changes nothing.
#[test]
fn whatever_is_remembered_an_order_is_no_larger_than_with_this_ride_alone() {
    let gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut chance = Chance(3);
    let mut larger = 0;
    for _ in 0..200_000 {
        let state = State::any(&mut chance);
        let Span {
            runs,
            arrives,
            fastest,
            ..
        } = state.span;
        let shown = chance.between(arrives, fastest);
        let order = |known| state.worked_out(&mut gears.clone(), known);
        let alone = order([arrives, shown, shown]);
        let with = order([arrives, shown, fastest]);
        assert_eq!(order([arrives, shown, arrives]), alone, "{state:?}");
        let unchecked = order([arrives, fastest, fastest]);
        let more = |road: &SimulationParameters| {
            let at = |speed: f64| {
                let more = force(road, speed, 80.0) - force(&alone, speed, 80.0);
                (more - a_step(80.0) - 0.0051 * speed.powi(2)) * speed
            };
            let speeds = (0..=20).map(|part| runs + (25.0 - runs) * f64::from(part) / 20.0);
            speeds.map(at).fold(0.0, f64::max)
        };
        let watts = more(&with);
        assert!(
            watts < 1.0,
            "{watts:.0} W, {shown}, {state:?}: {with:?}, alone {alone:?}"
        );
        larger += u32::from(more(&unchecked) > 5.0);
    }
    // Held only to the one with nothing known it would be larger now and then.
    assert!(larger > 50, "{larger}");
}

/// The same as far as the wheel is reckoned to go, where that is beyond 25 m/s: a trainer that tells too high a speed, or
/// legs at a cadence that nobody has, make it one that is taken to be so fast.
#[test]
fn a_wheel_that_is_taken_to_be_very_fast_is_no_reason_for_a_larger_order_either() {
    let gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut chance = Chance(4);
    let (mut lowered, mut worst) = (0, 0.0_f64);
    for _ in 0..200_000 {
        let mut state = State::any(&mut chance);
        let times = chance.between(1.5, 3.0);
        for speed in [
            &mut state.span.slowest,
            &mut state.span.slower,
            &mut state.span.runs,
            &mut state.span.arrives,
        ] {
            *speed *= times;
        }
        let Span { runs, arrives, .. } = state.span;
        let fastest = arrives * chance.between(1.0, 1.6);
        if fastest <= FASTEST {
            continue;
        }
        let unknown = state.order(&gears, arrives, arrives);
        let known = state.order(&gears, arrives, fastest);
        for part in 0..=20 {
            let speed = runs + (fastest - runs) * f64::from(part) / 20.0;
            let more = force(&known, speed, 80.0) - force(&unknown, speed, 80.0);
            let steps = a_step(80.0) + 0.0051 * speed.powi(2);
            worst = worst.max((more - steps) * speed);
        }
        lowered += u32::from(known != state.order(&gears, fastest, fastest));
    }
    // Held at 25 m/s only it was up to 269 W more.
    assert!(worst < 1.0 && lowered > 20, "{worst:.0} W, {lowered}");
}

/// What an order brings where the wheel is taken to be fastest by what is remembered is spent, too: the next one has only the
/// rest of what may come at once. (Review of 2026-12-28: no test noticed when it was looked at only as far as this ride
/// lets the wheel go.)
#[test]
fn what_an_order_brings_at_the_speed_that_is_remembered_is_spent() {
    let gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut chance = Chance(5);
    let mut spent = 0;
    for _ in 0..100_000 {
        let mut state = State::any(&mut chance);
        state.under_way = None;
        let Span {
            arrives, fastest, ..
        } = state.span;
        let mut after = gears.clone();
        let told = state.worked_out(&mut after, [arrives, arrives, fastest]);
        let had = force(&state.asked, fastest, 80.0) * state.eased_to;
        let brings = (force(&told, fastest, 80.0) - had) * fastest;
        let left = |rise: &Rise| rise.force(10.0) * 10.0;
        let most = (left(&state.rise) - brings.max(0.0)).max(0.0);
        assert!(left(&after.rise) <= most + 0.01, "{state:?}: {told:?}");
        spent += u32::from(brings > 5.0);
    }
    assert!(spent > 1000, "{spent}");
}
