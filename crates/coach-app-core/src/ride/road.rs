//! The road of a ride: its whole profile and its climbs, told once, and where on it the
//! ride is, told with everything else that is live.

use coach_core::course::{AfterTheEnd, Climb, Course};
use coach_core::units::Metres;
use coach_session::{CourseProgress, RideSnapshot};
use serde::{Deserialize, Serialize};

use crate::course::{Ahead, Landmark, Loaded, Steepness, ahead, altitude_until_end};
use crate::view::format::{distance, height, place_line};

/// Metres between two points of the profile, ...
const SPACING: f64 = 10.0;
/// ... or more, so that there are not more points than this: 20 m on 160 km. At 10 km on
/// the width of the graph a point is two pixels then.
const MOST_POINTS: f64 = 8000.0;
/// A climb is announced this far before its foot, in metres (mock-up B3), ...
const ANNOUNCED: f64 = 1000.0;
/// ... but not further than it is long itself: before a short berg the way to it would be
/// most of what is shown. And from here at the latest.
const ANNOUNCED_AT_LEAST: f64 = 200.0;
/// So far past its top it is still the climb that was ridden, and the graph shows that much
/// more than the climb (mock-up B3, confirmed by the main session).
pub(super) const BEYOND: f64 = 200.0;
/// If the next climb would be announced this soon after that, it is announced at once: the
/// graph would only open and close again.
const SOON: f64 = 500.0;

/// The road a ride goes along, a world's or a route's. It does not change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideRoad {
    /// Its name.
    pub name: String,
    /// The world it is in, by its identifier; none on a route of its own.
    pub world_id: Option<String>,
    /// How long it is, or one lap of it.
    pub length_m: f64,
    /// That in words: "11 km".
    pub length_text: String,
    /// What it climbs.
    pub ascent_m: f64,
    /// That in words: "166 m".
    pub ascent_text: String,
    /// Its lowest altitude.
    pub lowest_m: f64,
    /// Its highest altitude.
    pub highest_m: f64,
    /// Whether it begins again when it is over.
    pub is_repeating: bool,
    /// Whether its end is its start.
    pub is_loop: bool,
    /// The road seen from above: x to the east and y to the north, both from 0 to 1 in the
    /// same scale. Empty if it has no places.
    pub map: Vec<(f32, f32)>,
    /// Its whole profile.
    pub profile: Profile,
    /// Its climbs, in order.
    pub climbs: Vec<RoadClimb>,
    /// What along it has a name.
    pub landmarks: Vec<Landmark>,
}

/// Altitudes along a road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Metres from one to the next.
    pub spacing_m: f64,
    /// The altitudes, from the start to the end. The last one is at the end, even if that
    /// is less than a whole space away.
    pub altitudes_m: Vec<f32>,
}

/// A climb of the road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadClimb {
    /// Its foot, in metres from the start of the lap.
    pub start_m: f64,
    /// Its top. Past the length of the road if it goes on in the next lap.
    pub end_m: f64,
    /// What it gains.
    pub gain_m: f64,
    /// Its mean gradient.
    pub average_percent: f32,
    /// The steepest 100 m of it.
    pub steepest_percent: f32,
    /// It in words: "2.7 km at 8 % · 213 m".
    pub text: String,
    /// "14 % at its steepest".
    pub steepest_text: String,
    /// Both in a line: "2.7 km at 8 % · 213 m · 14 % at its steepest".
    pub facts_text: String,
    /// It in pieces, counted like the climb.
    pub stretches: Vec<ClimbStretch>,
}

/// A piece of a climb.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClimbStretch {
    /// Where it begins, in metres from the start of the lap.
    pub from_m: f64,
    /// Where it ends.
    pub to_m: f64,
    /// Its mean gradient.
    pub gradient_percent: f32,
    /// That in words: "8 %".
    pub text: String,
    /// How steep that is.
    pub steepness: Steepness,
}

/// Where on the road the ride is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRoad {
    /// Laps completed; none on a road that does not begin again.
    pub lap: Option<u32>,
    /// The lap ridden now: "lap 2".
    pub lap_text: Option<String>,
    /// Distance in this lap, or on the road.
    pub lap_distance_m: f64,
    /// That in words.
    pub lap_distance_text: String,
    /// What stands beside it: "of lap 2", or "ridden" on a road without laps.
    pub lap_distance_word_text: String,
    /// Distance to the end of it.
    pub to_go_m: f64,
    /// That in words.
    pub to_go_text: String,
    /// What stands beside it: "to the lap's end", or "to go" on a road without laps.
    pub to_go_word_text: String,
    /// How far along it is, 0 to 1.
    pub position: f32,
    /// Altitude.
    pub altitude_m: f64,
    /// Gradient.
    pub gradient_percent: f32,
    /// That in words: "7.4 %".
    pub gradient_text: String,
    /// How steep that is.
    pub steepness: Steepness,
    /// Metres climbed, every lap included.
    pub climbed_m: f64,
    /// That in words: "213 m".
    pub climbed_text: String,
    /// The next kilometre.
    pub ahead: Vec<Ahead>,
    /// Where the rider is, in one line: "The Round Hill · lap 2 · 470 m · 28.3 km/h · 40 m
    /// climbed".
    pub line_text: String,
    /// The climb that comes, is ridden or was just ridden; none if none is near.
    pub climb: Option<LiveClimb>,
}

/// A climb that is near.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveClimb {
    /// Which of the climbs of the road, from 0.
    pub index: usize,
    /// Where the ride is with it.
    pub stage: ClimbStage,
    /// Metres to its foot; 0 once that is behind.
    pub to_foot_m: f64,
    /// Metres to its top; 0 once that is behind.
    pub to_top_m: f64,
    /// That in words: "1.2 km to the top".
    pub to_top_text: String,
    /// Metres of height still to climb on it.
    pub height_left_m: f64,
    /// Metres of it that were ridden.
    pub done_m: f64,
    /// Where the ride is with it: "Climb in 670 m", "1.5 km into the climb", "At the top".
    pub text: String,
    /// What it is, or what is left of it: "2.7 km at 8 % · 213 m", "1.2 km · 104 m to the
    /// top".
    pub facts_text: String,
}

/// Where a ride is with a climb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClimbStage {
    /// Its foot comes.
    Announced,
    /// Between foot and top.
    Climbing,
    /// Its top is just behind.
    Over,
}

fn percent_text(percent: f32) -> String {
    format!("{percent:.0} %")
}

/// "2.7 km at 8 % · 213 m".
fn climb_text(climb: &Climb) -> String {
    format!(
        "{} at {} · {:.0} m",
        distance(climb.length().0),
        percent_text(climb.average.0),
        climb.gain.0
    )
}

impl From<&Climb> for RoadClimb {
    fn from(climb: &Climb) -> Self {
        let steepest_text = format!("{} at its steepest", percent_text(climb.steepest.0));
        Self {
            start_m: climb.start.0,
            end_m: climb.end.0,
            gain_m: climb.gain.0,
            average_percent: climb.average.0,
            steepest_percent: climb.steepest.0,
            text: climb_text(climb),
            steepest_text: steepest_text.clone(),
            facts_text: format!("{} · {steepest_text}", climb_text(climb)),
            stretches: climb
                .stretches
                .iter()
                .map(|stretch| ClimbStretch {
                    from_m: stretch.start.0,
                    to_m: stretch.end.0,
                    gradient_percent: stretch.gradient.0,
                    text: percent_text(stretch.gradient.0),
                    steepness: Steepness::of(stretch.gradient.0),
                })
                .collect(),
        }
    }
}

fn profile(course: &Course) -> Profile {
    let length = course.length().0;
    let spacing_m = SPACING.max((length / MOST_POINTS).ceil());
    let count = (length / spacing_m).ceil() as usize;
    let at = |point: usize| (point as f64 * spacing_m).min(length);
    // Centimetres are more than enough, and half as long to write.
    let rounded = |metres: f64| ((metres * 100.0).round() / 100.0) as f32;
    Profile {
        spacing_m,
        altitudes_m: (0..=count)
            .map(|point| rounded(altitude_until_end(course, at(point))))
            .collect(),
    }
}

pub(super) fn road(loaded: &Loaded, world_id: Option<String>) -> RideRoad {
    let view = &loaded.view;
    RideRoad {
        name: view.name.clone(),
        world_id,
        length_m: view.length_m,
        length_text: distance(view.length_m),
        ascent_m: view.ascent_m,
        ascent_text: height(view.ascent_m),
        lowest_m: f64::from(view.lowest_m),
        highest_m: f64::from(view.highest_m),
        is_repeating: view.is_repeating,
        is_loop: view.is_loop,
        map: view.map.clone(),
        profile: profile(&loaded.course),
        landmarks: loaded.landmarks.to_vec(),
        climbs: loaded.climbs.iter().map(RoadClimb::from).collect(),
    }
}

/// A climb as it lies from here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Near {
    pub(super) index: usize,
    pub(super) stage: ClimbStage,
    /// Metres since the start of the ride: foot and top. The foot is before 0 if the ride
    /// began on the climb.
    pub(super) foot: f64,
    pub(super) top: f64,
}

/// How far before its foot a climb is announced.
pub(super) fn lead(climb: &Climb) -> f64 {
    climb.length().0.clamp(ANNOUNCED_AT_LEAST, ANNOUNCED)
}

/// The climb that matters at this distance: the one that is ridden, or else the next if it
/// is near enough, or else the one just ridden.
pub(super) fn near(loaded: &Loaded, here: f64) -> Option<Near> {
    let course = &loaded.course;
    let length = course.length().0;
    if course.is_over_at(Metres(here)) {
        return None;
    }
    let (lap, _) = course.lap_at(Metres(here));
    let is_repeating = course.after_the_end() != AfterTheEnd::Over;
    let climbs = || {
        // Those of this lap, of the one before, which may reach into it, and of the next.
        let laps: &[f64] = if is_repeating {
            &[-1.0, 0.0, 1.0]
        } else {
            &[0.0]
        };
        laps.iter().flat_map(move |offset| {
            let begin = (f64::from(lap) + offset) * length;
            loaded.climbs.iter().enumerate().map(move |(index, climb)| {
                let (foot, top) = (begin + climb.start.0, begin + climb.end.0);
                (index, climb, foot, top)
            })
        })
    };
    // Nobody was on a lap before the first, but its last climb may go on into it; and a race may
    // roll out on the end of that lap.
    let is_real = |top: f64| top > 0.0 || here < 0.0;
    let stage = |stage, (index, _, foot, top): (usize, &Climb, f64, f64)| Near {
        index,
        stage,
        foot,
        top,
    };
    climbs()
        .find(|&(_, _, foot, top)| is_real(top) && (foot..top).contains(&here))
        .map(|climb| stage(ClimbStage::Climbing, climb))
        .or_else(|| {
            let mut next = climbs().filter(|&(_, _, foot, _)| foot > here);
            let next = next.next()?;
            let announced = next.2 - lead(next.1);
            let behind = climbs().map(|(.., top)| top + BEYOND);
            let behind = behind.filter(|&end| is_real(end - BEYOND) && end <= here);
            let is_soon = behind.fold(f64::MIN, f64::max) > announced - SOON;
            (here >= announced || is_soon).then(|| stage(ClimbStage::Announced, next))
        })
        .or_else(|| {
            let just = |&(_, _, _, top): &(usize, &Climb, f64, f64)| {
                is_real(top) && here >= top && here - top < BEYOND
            };
            climbs()
                .find(just)
                .map(|climb| stage(ClimbStage::Over, climb))
        })
}

/// `began` is where he began, 0 or before it.
pub(super) fn live_climb(loaded: &Loaded, near: Near, here: f64, began: f64) -> LiveClimb {
    let climb = &loaded.climbs[near.index];
    let course = &loaded.course;
    let to_top_m = (near.top - here).max(0.0);
    // Heights within a lap: across the seam of a loop they fit.
    let altitude = |at: f64| course.altitude_at(Metres(at)).0;
    let height_left_m = match near.stage {
        ClimbStage::Announced => climb.gain.0,
        ClimbStage::Climbing => (altitude(near.top) - altitude(here)).max(0.0),
        ClimbStage::Over => 0.0,
    };
    let (to_foot_m, done_m) = (
        (near.foot - here).max(0.0),
        // Who began in the middle of it has not ridden what is below.
        (here.min(near.top) - near.foot.max(began)).max(0.0),
    );
    LiveClimb {
        index: near.index,
        stage: near.stage,
        to_foot_m,
        to_top_m,
        to_top_text: format!("{} to the top", distance(to_top_m)),
        height_left_m,
        done_m,
        text: match near.stage {
            ClimbStage::Announced => format!("Climb in {}", distance(to_foot_m)),
            ClimbStage::Climbing => format!("{} into the climb", distance(done_m)),
            ClimbStage::Over => "At the top".to_owned(),
        },
        facts_text: match near.stage {
            ClimbStage::Climbing => {
                format!("{} · {height_left_m:.0} m to the top", distance(to_top_m))
            }
            ClimbStage::Announced | ClimbStage::Over => climb_text(climb),
        },
    }
}

/// The lap that is ridden, in words: "lap 2". Before the line of a loop none has begun.
pub(super) fn lap_text(progress: CourseProgress) -> String {
    if progress.distance_in_lap.0 < 0.0 {
        "before the start".to_owned()
    } else {
        format!("lap {}", progress.lap + 1)
    }
}

/// Where on the road he began, in metres, if that was before its beginning; else 0.
pub(super) fn began(ride: &RideSnapshot) -> f64 {
    let ridden = ride.distance.unwrap_or_default().0;
    (super::on_the_road(ride) - ridden).min(0.0)
}

/// Where on the road the ride is; none if there is none.
pub(super) fn live(loaded: &Loaded, ride: &RideSnapshot) -> Option<LiveRoad> {
    let progress = ride.course?;
    let here = super::on_the_road(ride);
    let view = &loaded.view;
    let done = progress.distance_in_lap.0.min(view.length_m);
    let lap = view.is_repeating.then_some(progress.lap);
    let lap_text = lap.map(|_| lap_text(progress));
    // Before the line of a loop the lap has not begun: he is told how far it is to there.
    let is_before = done < 0.0;
    let on_the_lap = loaded.course.on_the_lap(Metres(done)).0;
    let to_go_m = (view.length_m - done).max(0.0);
    let climbed_text = height(progress.climbed.0);
    Some(LiveRoad {
        lap,
        lap_distance_m: done,
        lap_distance_text: distance(done.abs()),
        lap_distance_word_text: match &lap_text {
            Some(before) if is_before => before.clone(),
            Some(lap) => format!("of {lap}"),
            None => "ridden".to_owned(),
        },
        to_go_m,
        to_go_text: distance(to_go_m),
        to_go_word_text: match lap {
            Some(_) => "to the lap's end",
            None => "to go",
        }
        .to_owned(),
        position: (on_the_lap / view.length_m) as f32,
        altitude_m: progress.altitude.0,
        gradient_percent: progress.gradient.0,
        gradient_text: format!("{:.1} %", progress.gradient.0),
        steepness: Steepness::of(progress.gradient.0),
        climbed_m: progress.climbed.0,
        climbed_text,
        ahead: ahead(&loaded.course, on_the_lap),
        line_text: place_line(
            &view.name,
            lap_text.as_deref(),
            Some(if lap.is_some() { done.abs() } else { here }),
            ride.speed.map(|speed| speed.0 * 3.6),
            Some(progress.climbed.0),
        ),
        lap_text,
        climb: near(loaded, here).map(|near| live_climb(loaded, near, here, began(ride))),
    })
}

#[cfg(test)]
mod tests {
    use coach_core::course::CourseError;
    use coach_core::units::GradePercent;

    use super::*;
    use crate::course::view;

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

    fn stage(loaded: &Loaded, here: f64) -> Option<(ClimbStage, usize)> {
        near(loaded, here).map(|near| (near.stage, near.index))
    }

    #[test]
    fn a_climb_is_announced_as_far_ahead_as_it_is_long() -> Result<(), CourseError> {
        use ClimbStage::{Announced, Climbing, Over};
        // A long one, 3 km of flat, and a wall of 160 m.
        let hills = [
            (2000.0, 0.0),
            (2000.0, 6.0),
            (3000.0, 0.0),
            (160.0, 14.0),
            (900.0, 0.0),
        ];
        let road = loaded(&hills, false)?;
        assert_eq!(road.climbs.len(), 2);
        for (here, expected) in [
            (990.0, None),
            (1010.0, Some((Announced, 0))),
            (2010.0, Some((Climbing, 0))),
            (3990.0, Some((Climbing, 0))),
            (4050.0, Some((Over, 0))),
            (4190.0, Some((Over, 0))),
            (4210.0, None),
            // Not a kilometre before the wall, and not 160 m either.
            (6700.0, None),
            (6790.0, None),
            (6810.0, Some((Announced, 1))),
            (7100.0, Some((Climbing, 1))),
            (7300.0, Some((Over, 1))),
            (7370.0, None),
            (9000.0, None),
        ] {
            assert_eq!(stage(&road, here), expected, "at {here}");
        }
        let at = |here: f64| near(&road, here).map(|near| live_climb(&road, near, here, 0.0));
        let told = |here| at(here).map(|climb| (climb.text, climb.facts_text));
        let tell = |text: &str, facts: &str| Some((text.to_owned(), facts.to_owned()));
        assert_eq!(
            told(1330.0),
            tell("Climb in 670 m", "2.0 km at 6 % · 120 m")
        );
        assert_eq!(
            told(3000.0),
            tell("1.0 km into the climb", "1.0 km · 60 m to the top")
        );
        assert_eq!(told(4020.0), tell("At the top", "2.0 km at 6 % · 120 m"));
        Ok(())
    }

    #[test]
    fn the_next_climb_takes_over_at_once_when_it_is_near() -> Result<(), CourseError> {
        use ClimbStage::{Announced, Climbing};
        let hills = [
            (500.0, 0.0),
            (800.0, 7.0),
            (400.0, -5.0),
            (800.0, 7.0),
            (900.0, 0.0),
        ];
        let road = loaded(&hills, false)?;
        assert_eq!(stage(&road, 1290.0), Some((Climbing, 0)));
        assert_eq!(stage(&road, 1310.0), Some((Announced, 1)));
        Ok(())
    }

    #[test]
    fn between_two_climbs_the_graph_does_not_open_for_a_moment() -> Result<(), CourseError> {
        use ClimbStage::{Announced, Climbing, Over};
        // The second climb is 1 km long: announced a kilometre before its foot.
        let hills = |flat| [(1000.0, 6.0), (flat, 0.0), (1000.0, 6.0), (900.0, -6.0)];
        let near_by = loaded(&hills(1600.0), false)?;
        for (here, expected) in [
            (990.0, (Climbing, 0)),
            (1190.0, (Over, 0)),
            (1210.0, (Announced, 1)),
            (1700.0, (Announced, 1)),
        ] {
            assert_eq!(stage(&near_by, here), Some(expected), "at {here}");
        }
        // Further apart there is time to see the whole.
        let apart = loaded(&hills(1800.0), false)?;
        assert_eq!(stage(&apart, 1210.0), None);
        assert_eq!(stage(&apart, 1810.0), Some((Announced, 1)));
        Ok(())
    }

    #[test]
    fn a_ride_that_begins_on_a_climb_is_on_it_from_the_first_metre() -> Result<(), CourseError> {
        use ClimbStage::Climbing;
        // Up, flat, down, flat, and up again: one climb across the seam, 1 km of it before.
        let hills = [
            (1000.0, 6.0),
            (500.0, 0.0),
            (2000.0, -6.0),
            (500.0, 0.0),
            (1000.0, 6.0),
        ];
        let road = loaded(&hills, true)?;
        assert!(road.view.is_loop && road.climbs.len() == 1);
        assert!((road.climbs[0].start.0 - 4000.0).abs() < 15.0);
        let at = |here: f64| {
            let near = near(&road, here).map(|near| live_climb(&road, near, here, 0.0));
            near.map(|climb| (climb.stage, climb.to_top_m.round(), climb.done_m.round()))
        };
        // Nobody has ridden the part before the start.
        assert_eq!(at(0.0), Some((Climbing, 1000.0, 0.0)));
        assert_eq!(at(400.0), Some((Climbing, 600.0, 400.0)));
        // At the end of the lap it goes on into the next, without a jump.
        assert_eq!(at(4900.0).map(|climb| climb.1), Some(1100.0));
        assert_eq!(
            at(5100.0).map(|climb| (climb.1, climb.2)),
            Some((900.0, 1100.0))
        );
        Ok(())
    }

    #[test]
    fn the_first_climb_is_announced_in_the_lap_before() -> Result<(), CourseError> {
        use ClimbStage::Announced;
        // 300 m to the foot, and 2 km down and flat before the end.
        let hills = [
            (300.0, 0.0),
            (1000.0, 6.0),
            (500.0, 0.0),
            (1000.0, -6.0),
            (700.0, 0.0),
        ];
        let road = loaded(&hills, true)?;
        let lap = 3500.0;
        assert_eq!(stage(&road, lap - 710.0), None);
        assert_eq!(stage(&road, lap - 690.0), Some((Announced, 0)));
        // In a course that ends there is no next lap.
        assert_eq!(stage(&loaded(&hills, false)?, lap - 690.0), None);
        Ok(())
    }

    #[test]
    fn a_long_road_has_no_more_points_than_are_drawn() -> Result<(), CourseError> {
        let short = profile(&loaded(&[(105.0, 5.0)], false)?.course);
        assert_eq!((short.spacing_m, short.altitudes_m.len()), (10.0, 12));
        assert_eq!(short.altitudes_m[11], 5.24);
        let long = profile(&loaded(&[(160_000.0, 1.0)], false)?.course);
        assert_eq!((long.spacing_m, long.altitudes_m.len()), (20.0, 8001));
        Ok(())
    }
}
