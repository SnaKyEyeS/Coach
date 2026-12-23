//! Command-line options.

use std::time::Duration;

use crate::format::parse_clock;
use crate::theme::Mode;

/// Help text.
pub const USAGE: &str = "\
Usage: coach-app [--speed N] [--at MM:SS] [--theme dark|light] [--course]

  --speed N    run the simulated ride N times faster than real time (0.1 to 600)
  --at MM:SS   start the simulated ride at this point of the workout
  --theme T    dark or light; without it, the system preference
  --course     simulate a rolling road, which adds climbing

Keys: space pause/resume, up/right and down/left intensity +/-1 %,
      n skip step, f full screen, t dark/light, q or esc quit.";

/// Parsed options.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    /// Simulated seconds per real second.
    pub speed: f64,
    /// Where the ride starts.
    pub at: Duration,
    /// Theme asked for; `None` follows the system.
    pub theme: Option<Mode>,
    /// Whether the simulated ride goes over a course.
    pub course: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            speed: 1.0,
            at: Duration::ZERO,
            theme: None,
            course: false,
        }
    }
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Invocation {
    /// Show the ride screen.
    Run(Args),
    /// Print the usage and stop.
    Help,
}

/// Parses the arguments that follow the program name.
pub fn parse<I: IntoIterator<Item = String>>(arguments: I) -> Result<Invocation, String> {
    let mut args = Args::default();
    let mut arguments = arguments.into_iter();
    while let Some(flag) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "--speed" => {
                let text = value()?;
                args.speed = text
                    .parse()
                    .ok()
                    .filter(|speed| (0.1..=600.0).contains(speed))
                    .ok_or(format!("--speed: not a number from 0.1 to 600: {text}"))?;
            }
            "--at" => {
                let text = value()?;
                args.at = parse_clock(&text).ok_or(format!("--at: not a time: {text}"))?;
            }
            "--theme" => {
                args.theme = Some(match value()?.as_str() {
                    "dark" => Mode::Dark,
                    "light" => Mode::Light,
                    other => return Err(format!("--theme: not dark or light: {other}")),
                });
            }
            "--course" => args.course = true,
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(Invocation::Run(args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(arguments: &[&str]) -> Result<Invocation, String> {
        parse(arguments.iter().map(|&a| a.to_owned()))
    }

    #[test]
    fn defaults_to_real_time_from_the_start() {
        assert_eq!(run(&[]), Ok(Invocation::Run(Args::default())));
    }

    #[test]
    fn reads_speed_and_start() {
        let expected = Args {
            speed: 20.0,
            at: Duration::from_secs(754),
            theme: Some(Mode::Light),
            course: true,
        };
        assert_eq!(
            run(&[
                "--speed", "20", "--at", "12:34", "--theme", "light", "--course"
            ]),
            Ok(Invocation::Run(expected))
        );
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            &["--speed"][..],
            &["--speed", "0"],
            &["--speed", "NaN"],
            &["--at", "x"],
            &["--theme", "blue"],
            &["--fast"],
        ] {
            assert!(run(bad).is_err(), "{bad:?}");
        }
    }
}
