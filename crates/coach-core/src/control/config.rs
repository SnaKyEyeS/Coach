//! Constants of the controller.

use core::time::Duration;

use super::calibration::Uncertainty;
use crate::units::{Rpm, Watts};

/// Longest time accepted for any duration, so that no arithmetic on session
/// times can overflow.
const MAX_DURATION: Duration = Duration::from_secs(24 * 3600);

/// Constants of [`PowerMatch`](super::PowerMatch). The defaults come from the
/// simulated plant and from the first recordings of a KICKR CORE 2 in ERG mode.
/// The first ride with power matching showed that the flywheel must be allowed
/// for; no constant has been tuned on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerMatchConfig {
    /// Length of the averages in which the reference is compared with the
    /// command. Pedals report about once per second with several percent of
    /// noise; five samples bring that to 2 or 3 W and still give a first result
    /// soon in a short interval. Default 5 s.
    pub window: Duration,
    /// Fewest samples of the reference for such an average. Default 3.
    pub min_samples: u32,
    /// Most that cadence may move during a comparison, in rpm. What speeding the
    /// flywheel up takes is allowed for, but not exactly. Default 6.
    pub cadence_range: f32,
    /// The reference is compared with the command in force this long before:
    /// the trainer's reaction and the reports take that time. Default 2 s.
    pub response_lag: Duration,
    /// How far the speed of the trainer's wheel is ahead of the reference's power: pedals
    /// report the average of a turn, later. Default 1.5 s, as measured on two rides with
    /// a KICKR CORE 2 and Assioma pedals; 1 s more or less costs a third of the gain.
    pub wheel_lead: Duration,
    /// How much healthy devices differ in proportion, as a standard deviation.
    /// Default 0.05: pedals 1 to 2 %, a trainer 2 %, more while it is cold.
    pub gain_spread: f64,
    /// How much they differ by a constant, as a standard deviation in watts.
    /// Default 3.
    pub offset_spread: f64,
    /// Inertia of the flywheel as felt at the cranks, in kg·m², until the ride has
    /// shown it. It depends on the trainer and on the gear. Default 20.
    pub inertia: f64,
    /// How far from that it may be, as a standard deviation. Default 20: from
    /// next to nothing to a heavy flywheel in a high gear.
    pub inertia_spread: f64,
    /// Least standard deviation of one average of the reference, in watts; a
    /// larger one is measured during the ride. Default 3.
    pub measurement_noise: f64,
    /// A comparison further than this many standard deviations from what was
    /// learned so far is a surprise, and counts the less the further it is.
    /// Default 2.5: one in a hundred of those that only scatter.
    pub surprise_limit: f64,
    /// If comparisons stay on one side of what was learned for this long,
    /// interruptions not counted, something has really changed (the pedals were
    /// zeroed, say) and it is learned anew. Default 60 s.
    pub relearn_time: Duration,
    /// Time over which old comparisons fade; it sets the bandwidth of the loop.
    /// Default 2 min: slow enough to leave 0.4 W of the pedals' noise in the
    /// command, fast enough to trail a trainer warming up by less than 1.5 W.
    pub memory: Duration,
    /// Fastest change of the correction within a segment, in W/s. Keeps the
    /// rider from feeling it. A new segment starts with the full correction for
    /// its power at once. Default 1.
    pub max_correction_rate: f64,
    /// Largest correction either way, in watts. Default 40.
    pub max_correction: f64,
    /// Largest correction either way as a share of the target; the smaller of
    /// the two limits holds. Default 0.2.
    pub max_correction_share: f64,
    /// Difference between reference and command that healthy devices can have,
    /// in watts, on top of `plausible_share`. A reference further below is taken
    /// to be broken (one pedal lost, reading zero); one further above shows a
    /// trainer that cannot go that low. Default 12.
    pub plausible_difference: f64,
    /// The part of that limit that grows with the command. Default 0.12.
    pub plausible_share: f64,
    /// How long nothing is compared after a target change, until the response
    /// of this trainer has been measured. Default 8 s, what a KICKR CORE 2 took
    /// to its first target.
    pub settle_time: Duration,
    /// Shortest such time once the response is known. Default 4 s.
    pub min_settle_time: Duration,
    /// Longest such time. Default 12 s.
    pub max_settle_time: Duration,
    /// Target change between two updates that counts as a change, in watts.
    /// Ramps move by less and do not interrupt the learning. Default 5.
    pub settle_threshold: f64,
    /// A stream without a sample for this long is lost. Default 4 s.
    pub sample_timeout: Duration,
    /// Below this cadence the target is eased. Default 50 rpm. Lower for a step
    /// planned at low cadence, see `low_cadence_share`.
    pub low_cadence: Rpm,
    /// Easing never starts above this share of the lowest cadence planned for
    /// the step. Default 0.8: a step at 45 rpm is eased below 36.
    pub low_cadence_share: f64,
    /// What is asked for at most when ERG is taken up again (after a pause, a
    /// free ride, at the start), for as long as nothing shows that the cranks
    /// turn. Default 50 W: light enough for legs at rest, heavy enough for a
    /// meter to notice that they move.
    pub start_power: f64,
    /// How long the load then takes from there to the target. Default 5 s.
    pub start_ramp: Duration,
    /// A meter reading this much shows that the cranks turn, where no cadence is
    /// known. Default 20 W.
    pub pedalling_power: Watts,
    /// Lowest command. Default 0 W; set it from the trainer's supported range.
    pub min_command: Watts,
    /// Highest command, whatever the target. Default 600 W.
    pub max_command: Watts,
    /// Largest difference between two commands within a segment, in watts.
    /// Does not limit giving way to a slow cadence. Default 20.
    pub max_command_step: f64,
    /// Shortest time between two commands within a segment, giving way
    /// excepted. Default 900 ms: one command per second, with room for an early
    /// tick.
    pub command_interval: Duration,
    /// Smallest difference worth a new command within a segment, in watts,
    /// unless the target itself moved. Default 1, the resolution of trainers:
    /// what is left out here stays as an error.
    pub min_command_change: f64,
}

impl Default for PowerMatchConfig {
    fn default() -> Self {
        Self {
            window: Duration::from_secs(5),
            min_samples: 3,
            cadence_range: 6.0,
            response_lag: Duration::from_secs(2),
            wheel_lead: Duration::from_millis(1500),
            gain_spread: 0.05,
            offset_spread: 3.0,
            inertia: 20.0,
            inertia_spread: 20.0,
            measurement_noise: 3.0,
            surprise_limit: 2.5,
            relearn_time: Duration::from_secs(60),
            memory: Duration::from_secs(120),
            max_correction_rate: 1.0,
            max_correction: 40.0,
            max_correction_share: 0.2,
            plausible_difference: 12.0,
            plausible_share: 0.12,
            settle_time: Duration::from_secs(8),
            min_settle_time: Duration::from_secs(4),
            max_settle_time: Duration::from_secs(12),
            settle_threshold: 5.0,
            sample_timeout: Duration::from_secs(4),
            low_cadence: Rpm(50.0),
            low_cadence_share: 0.8,
            start_power: 50.0,
            start_ramp: Duration::from_secs(5),
            pedalling_power: Watts(20),
            min_command: Watts(0),
            max_command: Watts(600),
            max_command_step: 20.0,
            command_interval: Duration::from_millis(900),
            min_command_change: 1.0,
        }
    }
}

/// A constant that the controller cannot work with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{field} must be {requirement}")]
pub struct ConfigError {
    /// The field of [`PowerMatchConfig`].
    pub field: &'static str,
    /// What it must be.
    pub requirement: &'static str,
}

impl PowerMatchConfig {
    /// Checks every constant.
    ///
    /// # Errors
    /// The first [`ConfigError`] found.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let check = |is_valid: bool, field, requirement| {
            if is_valid {
                Ok(())
            } else {
                Err(ConfigError { field, requirement })
            }
        };
        for (value, field) in [
            (self.gain_spread, "gain_spread"),
            (self.offset_spread, "offset_spread"),
            (self.inertia_spread, "inertia_spread"),
            (self.measurement_noise, "measurement_noise"),
            (self.surprise_limit, "surprise_limit"),
            (self.max_command_step, "max_command_step"),
            (f64::from(self.low_cadence.0), "low_cadence"),
            (f64::from(self.cadence_range), "cadence_range"),
        ] {
            check(value > 0.0 && value.is_finite(), field, "a positive number")?;
        }
        for (value, field) in [
            (self.inertia, "inertia"),
            (self.max_correction_rate, "max_correction_rate"),
            (self.max_correction, "max_correction"),
            (self.max_correction_share, "max_correction_share"),
            (self.plausible_difference, "plausible_difference"),
            (self.plausible_share, "plausible_share"),
            (self.settle_threshold, "settle_threshold"),
            (self.min_command_change, "min_command_change"),
            (self.start_power, "start_power"),
        ] {
            check(
                value >= 0.0 && value.is_finite(),
                field,
                "zero or a positive number",
            )?;
        }
        check(
            self.low_cadence_share > 0.0 && self.low_cadence_share <= 1.0,
            "low_cadence_share",
            "above 0 and at most 1",
        )?;
        for (value, field) in [(self.window, "window"), (self.memory, "memory")] {
            check(
                !value.is_zero() && value <= MAX_DURATION,
                field,
                "above zero and at most a day",
            )?;
        }
        for (value, field) in [
            (self.relearn_time, "relearn_time"),
            (self.settle_time, "settle_time"),
            (self.sample_timeout, "sample_timeout"),
            (self.max_settle_time, "max_settle_time"),
            (self.response_lag, "response_lag"),
            (self.wheel_lead, "wheel_lead"),
            (self.command_interval, "command_interval"),
            (self.start_ramp, "start_ramp"),
        ] {
            check(value <= MAX_DURATION, field, "at most a day")?;
        }
        check(
            self.min_settle_time <= self.max_settle_time,
            "min_settle_time",
            "at most max_settle_time",
        )?;
        check(self.min_command.0 >= 0, "min_command", "zero or more")?;
        check(
            self.max_command >= self.min_command,
            "max_command",
            "at least min_command",
        )
    }

    /// Comparisons in [`relearn_time`](Self::relearn_time).
    pub(super) fn persistence(&self) -> usize {
        let count = self.relearn_time.div_duration_f64(self.window).ceil();
        // A window may be very short; an hour of 5 s is enough to look back on.
        count.clamp(1.0, 720.0) as usize
    }

    pub(super) fn uncertainty(&self) -> Uncertainty {
        Uncertainty {
            gain: self.gain_spread,
            offset: self.offset_spread,
            inertia: (self.inertia, self.inertia_spread),
            measurement: self.measurement_noise,
            surprise: self.surprise_limit,
            memory: (-self.window.div_duration_f64(self.memory)).exp(),
            persistence: self.persistence(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_valid() {
        assert_eq!(PowerMatchConfig::default().validate(), Ok(()));
    }

    #[test]
    fn constants_that_would_break_the_controller_are_refused() {
        type Change = fn(&mut PowerMatchConfig);
        let cases: [(&str, Change); 10] = [
            ("max_correction", |c| c.max_correction = -1.0),
            ("cadence_range", |c| c.cadence_range = -0.5),
            ("max_correction_rate", |c| c.max_correction_rate = f64::NAN),
            ("settle_time", |c| c.settle_time = Duration::MAX),
            ("window", |c| c.window = Duration::ZERO),
            ("max_command", |c| c.max_command = Watts(-1)),
            ("min_command", |c| c.min_command = Watts(-1)),
            ("low_cadence", |c| c.low_cadence = Rpm(0.0)),
            ("low_cadence_share", |c| c.low_cadence_share = 1.5),
            ("min_settle_time", |c| {
                c.min_settle_time = Duration::from_secs(13);
            }),
        ];
        for (field, change) in cases {
            let mut config = PowerMatchConfig::default();
            change(&mut config);
            assert_eq!(config.validate().map_err(|e| e.field), Err(field));
        }
    }
}
