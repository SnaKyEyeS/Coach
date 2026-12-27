//! Which part of the workout or of the road the graph of a ride shows, now.
//!
//! The core says it with its bounds, movement included: an interface draws from there to
//! there, and whoever attaches in the middle sees the right thing. The rider is always in it.

use std::time::Duration;

use coach_core::course::AfterTheEnd;
use coach_core::units::Metres;
use coach_session::{RideSnapshot, Step};
use serde::{Deserialize, Serialize};

use super::on_the_road;
use super::road::{self, Near};
use crate::course::Loaded;

// Short steps, in seconds of the workout. The owner asked for a window onto them "when they
// are on/upcoming"; the numbers are the mock-up's (B3), unless said otherwise.

/// A step of at most this is a short one, recoveries as well, ...
const SHORT_STEP: f64 = 60.0;
/// ... and so many in a row are a run, which is too narrow in the whole workout.
const SHORT_RUN: usize = 4;
/// What is shown before and after the run.
const AROUND_RUN: f64 = 60.0;
/// The window begins to narrow so long before the run, ...
const NARROW_FROM: f64 = 120.0;
/// ... and has done so by then.
const NARROW_UNTIL: f64 = 30.0;
/// It is as wide as before so long after the run.
const WIDEN_OVER: f64 = 30.0;
/// Runs closer than this are shown as one.
const RUNS_ARE_ONE: f64 = 120.0;
/// A longer window slides instead (the numbers are an agent's: no mock-up has it): ...
const LONGEST_WINDOW: f64 = 720.0;
/// ... so much before the rider, ...
const SLIDE_BEHIND: f64 = 120.0;
/// ... and so much ahead of him.
const SLIDE_AHEAD: f64 = 480.0;

// The road, in metres.

/// Of a longer route only a stretch is shown (an agent's number).
const LONG_ROUTE: f64 = 20_000.0;
/// The stretch: so much behind the rider, ...
const ROAD_BEHIND: f64 = 1000.0;
/// ... and so much ahead (mock-up).
const ROAD_AHEAD: f64 = 9000.0;
/// The vertical scale never spans less, or a flat road would look alpine (mock-up).
const LEAST_HEIGHT: f64 = 80.0;
/// How often the altitude is looked at for that.
const LOOK_EVERY: f64 = 20.0;
/// Time ridden over which the window moves from one part of the road to another (an agent's
/// number).
const MOVE_OVER: Duration = Duration::from_secs(10);

/// What the graph shows now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideGraph {
    /// Whether it is the workout or the road. A ride with a workout shows the workout, on a
    /// climb as well.
    pub shows: GraphShows,
    /// Why this part of it.
    pub reason: GraphReason,
    /// Where it begins: seconds of the workout, or metres since the beginning of the road. On a
    /// road that repeats the place in the lap is what is left after whole laps.
    pub from: f64,
    /// Where it ends, in the same.
    pub to: f64,
    /// The altitude at the bottom of the graph; none for a workout.
    pub low_m: Option<f64>,
    /// The altitude at its top; none for a workout.
    pub high_m: Option<f64>,
    /// It is the whole workout, or the whole road or lap. If not, a line of the whole with
    /// this part marked helps.
    pub is_whole: bool,
    /// What to say at its left edge: "Climb in 670 m", "1.5 km into the climb".
    pub left_text: Option<String>,
    /// What to say at its right edge: "2.7 km at 8 % · 213 m", "1.2 km · 104 m to the top".
    pub right_text: Option<String>,
}

/// What the graph of a ride is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphShows {
    /// The steps of the workout, with what was ridden: `ride_setup` and `ride_curve`.
    Workout,
    /// The profile of the road: `ride_road`.
    Road,
}

/// Why the graph of a ride shows this part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphReason {
    /// It is everything there is, or it is moving back there.
    Whole,
    /// Short steps come or are ridden, too narrow to be seen in the whole.
    ShortSteps,
    /// A climb comes or is ridden.
    Climb,
    /// The route is long: this is the part around the rider.
    Stretch,
}

/// From where to where.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    from: f64,
    to: f64,
}

impl Span {
    /// So far from this one to the other.
    fn towards(self, other: Self, share: f64) -> Self {
        // Slow at both ends.
        let share = share.clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        let between = |from: f64, to: f64| from + (to - from) * share;
        Self {
            from: between(self.from, other.from),
            to: between(self.to, other.to),
        }
    }

    fn with(self, here: f64) -> Self {
        Self {
            from: self.from.min(here),
            to: self.to.max(here),
        }
    }
}

/// The runs of short steps, for the lengths of all steps in seconds.
fn runs(lengths: &[f64]) -> Vec<Span> {
    let mut runs: Vec<Span> = Vec::new();
    let mut at = 0.0;
    for group in lengths.chunk_by(|a, b| (*a <= SHORT_STEP) == (*b <= SHORT_STEP)) {
        let run = Span {
            from: at,
            to: at + group.iter().sum::<f64>(),
        };
        at = run.to;
        if group.len() < SHORT_RUN || group[0] > SHORT_STEP {
            continue;
        }
        match runs.last_mut() {
            Some(last) if run.from - last.to < RUNS_ARE_ONE => last.to = run.to,
            _ => runs.push(run),
        }
    }
    runs
}

/// The part of the workout to show so many seconds into it. It hangs on nothing else: who
/// skips into a run finds the window there.
fn of_workout(lengths: &[f64], here: f64) -> (GraphReason, Span) {
    let whole = Span {
        from: 0.0,
        to: lengths.iter().sum(),
    };
    let mut free_from = f64::MIN;
    for run in runs(lengths) {
        // Not before the window has widened after the run before.
        let begin = (run.from - NARROW_FROM).max(free_from);
        free_from = run.to + WIDEN_OVER;
        if here < begin {
            break;
        }
        if here >= free_from {
            continue;
        }
        let mut target = Span {
            from: (run.from - AROUND_RUN).max(whole.from),
            to: (run.to + AROUND_RUN).min(whole.to),
        };
        if target.to - target.from > LONGEST_WINDOW {
            let length = SLIDE_BEHIND + SLIDE_AHEAD;
            let from = (here - SLIDE_BEHIND).clamp(target.from, target.to - length);
            target = Span {
                from,
                to: from + length,
            };
        }
        let share = if here < run.to {
            (here - begin) / (run.from - NARROW_UNTIL - begin)
        } else {
            1.0 - (here - run.to) / WIDEN_OVER
        };
        let window = whole.towards(
            target,
            if here >= run.from && here < run.to {
                1.0
            } else {
                share
            },
        );
        return (GraphReason::ShortSteps, window.with(here));
    }
    (GraphReason::Whole, whole)
}

/// What part of the road is meant: when it is another, the window moves there.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    /// This lap, from 0.
    Lap(u32),
    Around,
    /// The climb with its foot here.
    Climb(f64),
}

/// The window with its movement.
#[derive(Debug, Default)]
pub(super) struct Graph {
    road: Option<Moving>,
}

#[derive(Debug)]
struct Moving {
    part: Part,
    /// Where the window was when it began to move, and when that was; none if it did not
    /// have to.
    began: Option<(Span, Duration)>,
    /// What was shown last.
    shown: Span,
}

/// The part of the road that matters here, and from where to where that is.
fn of_road(road: &Loaded, near: Option<Near>, here: f64) -> (Part, Span) {
    let length = road.course.length().0;
    let is_repeating = road.course.after_the_end() != AfterTheEnd::Over;
    let end = if is_repeating { f64::MAX } else { length };
    if let Some(near) = near {
        let lead = road::lead(&road.climbs[near.index]);
        let span = Span {
            from: (near.foot - lead).max(0.0),
            to: (near.top + road::BEYOND).min(end),
        };
        return (Part::Climb(near.foot), span);
    }
    if length > LONG_ROUTE {
        // As long at its ends as elsewhere.
        let from = (here - ROAD_BEHIND)
            .min(end - ROAD_AHEAD - ROAD_BEHIND)
            .max(0.0);
        let to = from + ROAD_BEHIND + ROAD_AHEAD;
        return (Part::Around, Span { from, to });
    }
    let (lap, _) = road.course.lap_at(Metres(here));
    let from = f64::from(lap) * length;
    let to = from + length;
    (Part::Lap(lap), Span { from, to })
}

impl Graph {
    /// The part of the road to show, moved there over some seconds of riding.
    fn on_road(
        &mut self,
        road: &Loaded,
        near: Option<Near>,
        here: f64,
        now: Duration,
    ) -> (Part, Span) {
        let (part, target) = of_road(road, near, here);
        let began = match &self.road {
            Some(before) if before.part == part => before.began,
            // From one lap to the next there is nothing in between.
            Some(before) if !matches!((before.part, part), (Part::Lap(_), Part::Lap(_))) => {
                Some((before.shown, now))
            }
            _ => None,
        };
        let shown = match began {
            Some((from, since)) if now.saturating_sub(since) < MOVE_OVER => {
                let share = now.saturating_sub(since).div_duration_f64(MOVE_OVER);
                from.towards(target, share)
            }
            _ => target,
        }
        .with(here);
        self.road = Some(Moving { part, began, shown });
        (part, shown)
    }

    /// What the graph shows now; none in a ride that has neither a workout nor a road.
    pub(super) fn now(&mut self, ride: &RideSnapshot, road: Option<&Loaded>) -> Option<RideGraph> {
        if !ride.steps.is_empty() {
            let lengths: Vec<f64> = ride
                .steps
                .iter()
                .map(Step::length)
                .map(|l| l.as_secs_f64())
                .collect();
            let (reason, window) = of_workout(&lengths, ride.position().as_secs_f64());
            return Some(RideGraph {
                shows: GraphShows::Workout,
                reason,
                from: window.from,
                to: window.to,
                low_m: None,
                high_m: None,
                is_whole: window.from <= 0.0 && window.to >= lengths.iter().sum(),
                left_text: None,
                right_text: None,
            });
        }
        let road = road?;
        let length = road.course.length().0;
        let here = on_the_road(ride);
        // Past the end of a road that is over, its end is what there is.
        let place = if road.course.after_the_end() == AfterTheEnd::Over {
            here.min(length)
        } else {
            here
        };
        let near = road::near(road, here);
        let (part, window) = self.on_road(road, near, place, ride.elapsed);
        let (low_m, high_m) = scale(road, window);
        let climb = near.map(|near| road::live_climb(road, near, here, road::began(ride)));
        Some(RideGraph {
            shows: GraphShows::Road,
            reason: match part {
                Part::Lap(_) => GraphReason::Whole,
                Part::Around => GraphReason::Stretch,
                Part::Climb(_) => GraphReason::Climb,
            },
            from: window.from,
            to: window.to,
            low_m: Some(low_m),
            high_m: Some(high_m),
            is_whole: window.to - window.from >= length,
            left_text: climb.as_ref().map(|climb| climb.text.clone()),
            right_text: climb.map(|climb| climb.facts_text),
        })
    }
}

/// The altitudes at the bottom and the top of the graph.
fn scale(road: &Loaded, window: Span) -> (f64, f64) {
    let count = ((window.to - window.from) / LOOK_EVERY).ceil().max(1.0);
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for index in 0..=count as usize {
        let at = window.from + (window.to - window.from) * index as f64 / count;
        let altitude = road.course.altitude_at(Metres(at)).0;
        low = low.min(altitude);
        high = high.max(altitude);
    }
    // The road stays at the bottom: what is above it is sky.
    (low, high.max(low + LEAST_HEIGHT))
}

#[cfg(test)]
mod tests {
    use coach_core::course::{Course, CourseError};
    use coach_core::units::GradePercent;

    use super::*;
    use crate::course::view;

    /// 15 min, 8 × 30/30, 10 min, 8 × 30/30, 10 min: the session of the mock-up.
    fn session() -> Vec<f64> {
        let set = [30.0; 16];
        [&[900.0][..], &set, &[600.0], &set, &[600.0]].concat()
    }

    fn at(lengths: &[f64], here: f64) -> (GraphReason, f64, f64) {
        let (reason, window) = of_workout(lengths, here);
        (reason, window.from.round(), window.to.round())
    }

    #[test]
    fn the_graph_moves_in_on_short_steps_and_out_again() {
        use GraphReason::{ShortSteps, Whole};
        let session = session();
        assert_eq!(at(&session, 0.0), (Whole, 0.0, 3060.0));
        assert_eq!(at(&session, 779.0), (Whole, 0.0, 3060.0));
        // Half way: from 120 s to 30 s before the set, which begins at 900 s.
        assert_eq!(at(&session, 825.0), (ShortSteps, 420.0, 2250.0));
        for here in [870.0, 900.0, 1200.0, 1379.0] {
            assert_eq!(at(&session, here), (ShortSteps, 840.0, 1440.0), "{here}");
        }
        assert_eq!(at(&session, 1395.0), (ShortSteps, 420.0, 2250.0));
        assert_eq!(at(&session, 1411.0), (Whole, 0.0, 3060.0));
        // The second set, and the end.
        assert_eq!(at(&session, 2000.0), (ShortSteps, 1920.0, 2520.0));
        assert_eq!(at(&session, 3060.0), (Whole, 0.0, 3060.0));
    }

    #[test]
    fn what_is_a_run_of_short_steps() {
        let spans = |lengths: &[f64]| -> Vec<(f64, f64)> {
            runs(lengths).iter().map(|run| (run.from, run.to)).collect()
        };
        assert_eq!(spans(&[600.0, 60.0, 60.0, 60.0, 600.0]), []);
        assert_eq!(
            spans(&[600.0, 60.0, 60.0, 60.0, 60.0, 600.0]),
            [(600.0, 840.0)]
        );
        assert_eq!(spans(&[600.0, 61.0, 60.0, 60.0, 60.0, 600.0]), []);
        // With less than two minutes between them two are one.
        let two = |rest: f64| [&[30.0; 4][..], &[rest], &[30.0; 4]].concat();
        assert_eq!(spans(&two(119.0)), [(0.0, 359.0)]);
        assert_eq!(spans(&two(120.0)), [(0.0, 120.0), (240.0, 360.0)]);
    }

    #[test]
    fn a_long_run_slides() {
        // 20 × 30/30 between two quarters of an hour.
        let session = [&[900.0][..], &[30.0; 40], &[900.0]].concat();
        let window = |here| {
            let (_, from, to) = at(&session, here);
            (from, to)
        };
        assert_eq!(window(900.0), (840.0, 1440.0));
        assert_eq!(window(1200.0), (1080.0, 1680.0));
        assert_eq!(window(2099.0), (1560.0, 2160.0));
    }

    #[test]
    fn the_rider_is_always_in_it_and_nothing_jumps() {
        let close = [&[30.0; 8][..], &[130.0], &[30.0; 8]].concat();
        let long = [&[900.0][..], &[30.0; 40], &[900.0]].concat();
        // The second begins to be near before the window has widened after the first.
        let set = [30.0; 8];
        let near = [&[900.0][..], &set, &[125.0], &set, &[900.0]].concat();
        for lengths in [session(), close, long, near] {
            let total: f64 = lengths.iter().sum();
            let mut before = of_workout(&lengths, 0.0).1;
            for second in 0..=total as usize {
                let here = second as f64;
                let (_, window) = of_workout(&lengths, here);
                assert!(
                    window.from <= here && here <= window.to,
                    "{here}: {window:?}"
                );
                assert!(window.from >= 0.0 && window.to <= total + 1e-6);
                // At most as fast as the whole workout in some twenty seconds.
                let step = (window.from - before.from)
                    .abs()
                    .max((window.to - before.to).abs());
                assert!(step <= total / 15.0, "{here}: {before:?} to {window:?}");
                before = window;
            }
        }
    }

    fn loaded(stretches: &[(f64, f32)], is_repeating: bool) -> Result<Loaded, CourseError> {
        let stretches = stretches.iter();
        let stretches = stretches.map(|&(length, grade)| (Metres(length), GradePercent(grade)));
        let mut course = Course::from_gradients(&stretches.collect::<Vec<_>>())?;
        if is_repeating {
            course = course.repeating();
        }
        let view = view("Hills".to_owned(), &course);
        Ok(Loaded::new(course, view))
    }

    /// Rides along at 8 m/s; the window at each second.
    fn along(road: &Loaded, to: f64) -> Vec<(f64, Part, Span)> {
        let mut graph = Graph::default();
        let seconds = (to / 8.0) as u64;
        (0..=seconds)
            .map(|second| {
                let here = second as f64 * 8.0;
                let near = road::near(road, here);
                let now = Duration::from_secs(second);
                let (part, window) = graph.on_road(road, near, here, now);
                (here, part, window)
            })
            .collect()
    }

    #[test]
    fn the_graph_moves_in_on_a_climb_and_through_the_seam() -> Result<(), CourseError> {
        // A climb of 2 km in the middle of the lap, and one of 1 km through its end.
        let hills = [
            (500.0, 6.0),
            (750.0, -6.0),
            (2750.0, 0.0),
            (2000.0, 5.0),
            (2000.0, -5.0),
            (1500.0, 0.0),
            (250.0, 6.0),
        ];
        let road = loaded(&hills, true)?;
        let length = road.course.length().0;
        assert!(road.view.is_loop, "{:?}", road.view.ascent_m);
        let ride = along(&road, 2.0 * length);
        let shown = |at: f64| {
            let place = ride.iter().find(|(here, ..)| *here >= at);
            place.map(|(_, _, window)| (window.from.round(), window.to.round()))
        };
        // The lap, the climb with a kilometre before it, and the lap again.
        assert_eq!(shown(2500.0), Some((0.0, length)));
        let (from, to) = shown(3200.0).unwrap_or_default();
        assert!(
            (from - 3000.0).abs() < 15.0 && (to - 6200.0).abs() < 15.0,
            "{from} {to}"
        );
        assert_eq!(shown(6300.0), Some((0.0, length)));
        // Through the end of the lap, counted on.
        let (from, to) = shown(length).unwrap_or_default();
        assert!((from - (length - 1000.0)).abs() < 15.0, "{from}");
        assert!((to - (length + 700.0)).abs() < 15.0, "{to}");
        assert_eq!(shown(length + 800.0), Some((length, 2.0 * length)));
        // The rider is in it, and the window glides, but for the next lap.
        for pair in ride.windows(2) {
            let ((_, was, before), (here, part, window)) = (pair[0], pair[1]);
            assert!(
                window.from <= here && here <= window.to,
                "{here}: {window:?}"
            );
            let is_next_lap = matches!((was, part), (Part::Lap(a), Part::Lap(b)) if a != b);
            let step = (window.from - before.from)
                .abs()
                .max((window.to - before.to).abs());
            assert!(
                is_next_lap || step < length / 6.0,
                "{here}: {before:?} to {window:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn the_next_lap_is_there_at_once() -> Result<(), CourseError> {
        let hills = [(2000.0, 0.0), (1000.0, 5.0), (1000.0, -5.0), (2000.0, 0.0)];
        let road = loaded(&hills, true)?;
        let ride = along(&road, 6100.0);
        let next = ride.iter().find(|(here, ..)| *here > 6001.0);
        let window = next.map(|(_, _, window)| (window.from.round(), window.to.round()));
        assert_eq!(window, Some((6000.0, 12_000.0)));
        Ok(())
    }

    #[test]
    fn of_a_long_route_the_part_around_the_rider_is_shown() -> Result<(), CourseError> {
        let road = loaded(&[(60_000.0, 0.5)], false)?;
        let shown = |here: f64| {
            let (part, window) = of_road(&road, road::near(&road, here), here);
            assert_eq!(part, Part::Around);
            (window.from, window.to)
        };
        assert_eq!(shown(0.0), (0.0, 10_000.0));
        assert_eq!(shown(30_000.0), (29_000.0, 39_000.0));
        assert_eq!(shown(60_000.0), (50_000.0, 60_000.0));
        Ok(())
    }

    #[test]
    fn a_flat_road_looks_flat() -> Result<(), CourseError> {
        let road = loaded(&[(1000.0, 1.0), (1000.0, -1.0)], false)?;
        let window = Span {
            from: 0.0,
            to: 2000.0,
        };
        let (low, high) = scale(&road, window);
        assert_eq!((low.round(), high.round()), (0.0, 80.0));
        Ok(())
    }
}
