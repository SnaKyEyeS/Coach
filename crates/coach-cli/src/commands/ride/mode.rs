//! Which kind of ride: the options, and what they mean together.

use std::sync::Arc;

use clap::Args;
use coach_core::course::Course;
use coach_core::units::{GradePercent, Metres, Watts};
use coach_devices::control::ResistanceLevel;
use coach_session::{PositionSource, ResistanceSource, RideMode};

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
    course: Option<Arc<Course>>,
}

fn parse_course(text: &str) -> std::result::Result<Arc<Course>, String> {
    let stretches = text
        .split(',')
        .map(|stretch| {
            let (length, gradient) = stretch.split_once(':')?;
            Some((
                Metres(length.trim().parse().ok()?),
                GradePercent(gradient.trim().parse().ok()?),
            ))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("not of the form LENGTH:GRADIENT,LENGTH:GRADIENT")?;
    let course = Course::from_gradients(&stretches).map_err(|error| error.to_string())?;
    Ok(Arc::new(course))
}

impl ModeArgs {
    /// The ride these options ask for, and whether it takes a trainer that can
    /// be controlled.
    pub(super) fn mode(&self, ftp: Option<Watts>) -> Result<(RideMode, bool)> {
        let (mode, needs_trainer) = if let Some(workout) = &self.workout {
            let workout = plan::load(workout, ftp)?;
            let needs_trainer = plan::needs_trainer(&workout);
            (RideMode::workout(workout), needs_trainer)
        } else {
            let mode = if let Some(slope) = self.slope {
                RideMode::slope(GradePercent(slope))
            } else if let Some(level) = self.level {
                RideMode::level(ResistanceLevel::percent(level))
            } else if self.free {
                RideMode::free()
            } else if let Some(course) = &self.course {
                RideMode::route(Arc::clone(course))
            } else {
                return Err(
                    "say what to ride: a workout, --free, --slope, --level or --course".into(),
                );
            };
            if ftp.is_none() {
                return Err("a ride without a workout needs your FTP: give it with --ftp".into());
            }
            (mode, true)
        };
        let mode = match &self.course {
            Some(course) => mode.along(Arc::clone(course)),
            None => mode,
        };
        Ok((mode, needs_trainer))
    }
}

/// The ride in a few words.
pub(super) fn describe(mode: &RideMode, ftp: Option<Watts>) -> String {
    let what = match &mode.resistance {
        ResistanceSource::Workout(workout) => format!(
            "{}, {} min at an FTP of {} W",
            workout.name(),
            workout.duration().as_secs() / 60,
            workout.ftp().0
        ),
        ResistanceSource::Slope(slope) => format!("free ride, slope {} %", slope.0),
        ResistanceSource::Course => "the course, as steep as it is".to_owned(),
        ResistanceSource::Level(level) => format!("free ride, brake at {} %", level.as_percent()),
        ResistanceSource::None => "free ride".to_owned(),
    };
    let ftp = match (&mode.resistance, ftp) {
        (ResistanceSource::Workout(_), _) | (_, None) => String::new(),
        (_, Some(ftp)) => format!(", FTP {} W", ftp.0),
    };
    let course = match &mode.position {
        PositionSource::Course(course) => format!(
            ", along {:.1} km with {:.0} m of climbing",
            course.length().0 / 1000.0,
            course.ascent().0
        ),
        PositionSource::Road | PositionSource::None => String::new(),
    };
    format!("{what}{ftp}{course}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_is_a_list_of_stretches() -> std::result::Result<(), String> {
        let course = parse_course("500:0, 800:6,400:-4")?;
        assert_eq!(course.length(), Metres(1700.0));
        for wrong in ["", "500", "a:b", "0:5", "100:NaN"] {
            assert!(parse_course(wrong).is_err(), "{wrong}");
        }
        Ok(())
    }
}
