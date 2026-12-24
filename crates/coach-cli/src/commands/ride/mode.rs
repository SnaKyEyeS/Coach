//! Which kind of ride: the options, and what they mean together.

use clap::Args;
use coach_app_core::CourseChoice;
use coach_app_core::prepare::{Place, RideChoice};
use coach_core::course::Course;
use coach_core::units::{GradePercent, Metres, Watts};

use super::plan;
use crate::Result;

/// What to ride. A workout, or one of the others.
#[derive(Args)]
pub(super) struct ModeArgs {
    /// A workout file; plan.json#CODE for a workout of a plan file; or a file
    /// with an intervals.icu workout_doc.
    #[arg(conflicts_with_all = ["free", "slope", "level"])]
    workout: Option<String>,
    /// Ride without a plan, on a flat road whose slope + and - change.
    #[arg(long, conflicts_with_all = ["slope", "level"])]
    free: bool,
    /// Ride up (or down) a road of this gradient in percent; + and - change it.
    #[arg(long, allow_negative_numbers = true, conflicts_with = "level")]
    slope: Option<f32>,
    /// Ride against a fixed brake, in percent of what it can do; + and - change
    /// it.
    #[arg(long)]
    level: Option<f32>,
    /// A made-up course, as LENGTH:GRADIENT in metres and percent, separated by
    /// commas: 500:0,800:6,400:-4. Alone, its gradient is felt; with a workout it
    /// only decides the speed.
    #[arg(long, value_parser = parse_course, allow_hyphen_values = true)]
    course: Option<MadeUp>,
}

/// A made-up course, checked.
#[derive(Debug, Clone)]
struct MadeUp {
    stretches: Vec<(f64, f32)>,
    course: Course,
}

impl MadeUp {
    fn choice(&self) -> CourseChoice {
        CourseChoice::MadeUp(self.stretches.clone())
    }
}

fn parse_course(text: &str) -> std::result::Result<MadeUp, String> {
    let stretches = text
        .split(',')
        .map(|stretch| {
            let (length, gradient) = stretch.split_once(':')?;
            Some((length.trim().parse().ok()?, gradient.trim().parse().ok()?))
        })
        .collect::<Option<Vec<(f64, f32)>>>()
        .ok_or("not of the form LENGTH:GRADIENT,LENGTH:GRADIENT")?;
    let road: Vec<_> = stretches
        .iter()
        .map(|&(length, gradient)| (Metres(length), GradePercent(gradient)))
        .collect();
    let course = Course::from_gradients(&road).map_err(|error| error.to_string())?;
    Ok(MadeUp { stretches, course })
}

/// What was asked for on the command line.
pub(super) struct Asked {
    pub(super) ride: RideChoice,
    pub(super) place: Place,
    /// Whether it takes a trainer that can be controlled.
    pub(super) needs_trainer: bool,
    pub(super) ftp: Option<Watts>,
    /// It in a few words.
    pub(super) description: String,
}

impl ModeArgs {
    /// The ride these options ask for.
    pub(super) fn asked(&self, ftp: Option<Watts>) -> Result<Asked> {
        let mut needs_trainer = true;
        let mut ridden_at = ftp;
        let (ride, what) = if let Some(workout) = &self.workout {
            let (workout, resolved) = plan::load(workout, ftp)?;
            needs_trainer = plan::needs_trainer(&resolved);
            ridden_at = Some(resolved.ftp());
            let what = format!(
                "{}, {} min at an FTP of {} W",
                resolved.name(),
                resolved.duration().as_secs() / 60,
                resolved.ftp().0
            );
            (RideChoice::Given(Box::new(workout)), what)
        } else if let Some(slope) = self.slope {
            let what = format!("free ride, slope {slope} %");
            (RideChoice::Slope(slope), what)
        } else if let Some(level) = self.level {
            let what = format!("free ride, brake at {level} %");
            (RideChoice::Level(level), what)
        } else if self.free {
            (RideChoice::Free, "free ride, slope 0 %".to_owned())
        } else if let Some(course) = &self.course {
            let what = "the course, as steep as it is".to_owned();
            (RideChoice::Course(course.choice()), what)
        } else {
            return Err("say what to ride: a workout, --free, --slope, --level or --course".into());
        };
        let with_ftp = match (&ride, ridden_at) {
            (RideChoice::Given(_), _) => String::new(),
            (_, Some(ftp)) => format!(", FTP {} W", ftp.0),
            (_, None) => ", no FTP: no zones and no load (--ftp gives one)".to_owned(),
        };
        let along = self.course.as_ref().map_or_else(String::new, |made_up| {
            format!(
                ", along {:.1} km with {:.0} m of climbing",
                made_up.course.length().0 / 1000.0,
                made_up.course.ascent().0
            )
        });
        Ok(Asked {
            ride,
            place: self
                .course
                .as_ref()
                .map_or(Place::Numbers, |course| Place::Course(course.choice())),
            needs_trainer,
            ftp: ridden_at,
            description: format!("{what}{with_ftp}{along}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_is_a_list_of_stretches() -> std::result::Result<(), String> {
        let course = parse_course("500:0, 800:6,400:-4")?;
        assert_eq!(course.course.length(), Metres(1700.0));
        for wrong in ["", "500", "a:b", "0:5", "100:NaN"] {
            assert!(parse_course(wrong).is_err(), "{wrong}");
        }
        Ok(())
    }
}
