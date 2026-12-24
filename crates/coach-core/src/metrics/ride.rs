//! The numbers of a ride and of its laps.

use core::time::Duration;

use super::normalized::NormalizedPower;
use super::series::{Channel, Extremes, Mean, Rolling};
use super::zones::{PowerZones, ZONE_COUNT};
use crate::units::{Bpm, Instant, Rpm, Watts};

/// Default of [`MetricsConfig::hold_seconds`]. 3 bridges the usual Bluetooth
/// hiccup without inventing much.
pub const DEFAULT_HOLD_SECONDS: u32 = 3;

/// What the metrics depend on besides the samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricsConfig {
    /// The rider's FTP. For a workout, the one it was resolved with. Zero if it is
    /// not known: then there is no time in zones, no intensity and no load.
    pub ftp: Watts,
    /// Zone boundaries.
    pub zones: PowerZones,
    /// How many seconds without a sample repeat the last value before they
    /// count as a gap. Default [`DEFAULT_HOLD_SECONDS`].
    pub hold_seconds: u32,
}

impl MetricsConfig {
    /// Coggan's zones and the default hold.
    #[must_use]
    pub fn new(ftp: Watts) -> Self {
        Self {
            ftp,
            zones: PowerZones::default(),
            hold_seconds: DEFAULT_HOLD_SECONDS,
        }
    }
}

/// The numbers of a ride or a lap. Gaps count in `duration` only; coasting
/// counts everywhere as zero power. A quantity never measured is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Summary {
    /// Active time, in whole seconds.
    pub duration: Duration,
    /// Mean power in watts, zeros included.
    pub average_power: Option<f64>,
    /// Highest power of one second, in watts.
    pub max_power: Option<f64>,
    /// Normalized power in watts (Coggan). `None` before 30 s of power.
    pub normalized_power: Option<f64>,
    /// Normalized power divided by FTP.
    pub intensity_factor: Option<f64>,
    /// Training load, defined as Coggan's training stress score: hours with
    /// power × intensity factor² × 100. One hour at FTP is 100.
    pub load: Option<f64>,
    /// Mechanical work in kilojoules: the sum of the power of every second.
    pub work_kj: f64,
    /// Time in each power zone, zone 1 first.
    pub time_in_zones: [Duration; ZONE_COUNT],
    /// Mean cadence while pedalling, zeros left out, in rpm. The usual meaning
    /// of "average cadence".
    pub average_cadence: Option<f64>,
    /// Mean cadence with coasting counted as zero, in rpm.
    pub average_cadence_with_zeros: Option<f64>,
    /// Highest cadence of one second, in rpm.
    pub max_cadence: Option<f64>,
    /// Mean heart rate in beats per minute.
    pub average_heart_rate: Option<f64>,
    /// Lowest heart rate of one second.
    pub min_heart_rate: Option<f64>,
    /// Highest heart rate of one second.
    pub max_heart_rate: Option<f64>,
}

/// Mean power over the last seconds, for display: over what is available at
/// the start of the ride, `None` after a gap as long as the window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RollingPower {
    /// Over 3 s.
    pub over_3s: Option<f64>,
    /// Over 10 s.
    pub over_10s: Option<f64>,
    /// Over 30 s.
    pub over_30s: Option<f64>,
}

/// One second of the ride.
#[derive(Debug, Clone, Copy)]
struct Second {
    power: Option<f64>,
    cadence: Option<f64>,
    heart_rate: Option<f64>,
}

/// Sums over a ride or a lap.
#[derive(Debug, Clone)]
struct Totals {
    seconds: u64,
    power: Mean,
    power_range: Extremes,
    normalized: NormalizedPower,
    zone_seconds: [u64; ZONE_COUNT],
    cadence: Mean,
    pedalling_cadence: Mean,
    cadence_range: Extremes,
    heart_rate: Mean,
    heart_rate_range: Extremes,
}

impl Totals {
    fn new() -> Self {
        Self {
            seconds: 0,
            power: Mean::default(),
            power_range: Extremes::default(),
            normalized: NormalizedPower::new(),
            zone_seconds: [0; ZONE_COUNT],
            cadence: Mean::default(),
            pedalling_cadence: Mean::default(),
            cadence_range: Extremes::default(),
            heart_rate: Mean::default(),
            heart_rate_range: Extremes::default(),
        }
    }

    fn over(seconds: &[Second], config: &MetricsConfig) -> Self {
        let mut totals = Self::new();
        for &second in seconds {
            totals.add(second, config);
        }
        totals
    }

    fn add(&mut self, second: Second, config: &MetricsConfig) {
        self.seconds += 1;
        if let Some(watts) = second.power {
            self.power.push(watts);
            self.power_range.push(watts);
            self.normalized.push(watts);
            if config.ftp.0 > 0 {
                self.zone_seconds[config.zones.index_of(watts, config.ftp)] += 1;
            }
        }
        if let Some(rpm) = second.cadence {
            self.cadence.push(rpm);
            self.cadence_range.push(rpm);
            if rpm > 0.0 {
                self.pedalling_cadence.push(rpm);
            }
        }
        if let Some(bpm) = second.heart_rate {
            self.heart_rate.push(bpm);
            self.heart_rate_range.push(bpm);
        }
    }

    fn summary(&self, ftp: Watts) -> Summary {
        let normalized_power = self.normalized.value();
        let intensity_factor = normalized_power
            .filter(|_| ftp.0 > 0)
            .map(|watts| watts / ftp.as_f64());
        let hours = self.power.count() as f64 / 3600.0;
        Summary {
            duration: Duration::from_secs(self.seconds),
            average_power: self.power.value(),
            max_power: self.power_range.highest(),
            normalized_power,
            intensity_factor,
            load: intensity_factor.map(|factor| hours * factor * factor * 100.0),
            work_kj: self.power.sum() / 1000.0,
            time_in_zones: self.zone_seconds.map(Duration::from_secs),
            average_cadence: self.pedalling_cadence.value(),
            average_cadence_with_zeros: self.cadence.value(),
            max_cadence: self.cadence_range.highest(),
            average_heart_rate: self.heart_rate.value(),
            min_heart_rate: self.heart_rate_range.lowest(),
            max_heart_rate: self.heart_rate_range.highest(),
        }
    }
}

/// The numbers of a series of powers in watts, one for each second; `None` is a
/// gap. For a stretch of a finished ride, or for what a workout asks for.
#[must_use]
pub fn power_summary(
    powers: impl IntoIterator<Item = Option<f64>>,
    ftp: Watts,
    zones: PowerZones,
) -> Summary {
    let config = MetricsConfig {
        zones,
        ..MetricsConfig::new(ftp)
    };
    let mut totals = Totals::new();
    for power in powers {
        let second = Second {
            power,
            cadence: None,
            heart_rate: None,
        };
        totals.add(second, &config);
    }
    totals.summary(ftp)
}

/// A stretch of time during which the timer ran.
#[derive(Debug, Clone, Copy)]
struct Run {
    /// Session time at its start.
    from: Instant,
    /// Active time at its start.
    active: Duration,
}

/// Computes the metrics of a ride as it happens.
///
/// Times are session times and must not decrease; an earlier one counts as the
/// latest seen. The second in progress is not yet in the numbers.
#[derive(Debug, Clone)]
pub struct RideMetrics {
    config: MetricsConfig,
    /// Session time up to which active time is counted.
    now: Instant,
    active: Duration,
    is_paused: bool,
    /// Whole active seconds already added to the totals.
    closed_seconds: u64,
    power: Channel,
    cadence: Channel,
    heart_rate: Channel,
    rolling: [Rolling; 3],
    ride: Totals,
    lap: Totals,
    /// The seconds of the lap in progress, kept to split it at an earlier
    /// moment.
    lap_seconds: Vec<Second>,
    /// At least one, in order; the last one is in progress unless paused.
    runs: Vec<Run>,
}

impl RideMetrics {
    /// Metrics of a ride that starts now, timer running.
    #[must_use]
    pub fn new(config: MetricsConfig, started_at: Instant) -> Self {
        let channel = Channel::new(config.hold_seconds);
        Self {
            config,
            now: started_at,
            active: Duration::ZERO,
            is_paused: false,
            closed_seconds: 0,
            power: channel.clone(),
            cadence: channel.clone(),
            heart_rate: channel,
            rolling: [3, 10, 30].map(Rolling::new),
            ride: Totals::new(),
            lap: Totals::new(),
            lap_seconds: Vec::new(),
            runs: vec![Run {
                from: started_at,
                active: Duration::ZERO,
            }],
        }
    }

    /// Takes a power sample. Ignored during a pause, as every sample.
    pub fn power(&mut self, watts: Watts, at: Instant) {
        self.advance(at);
        if !self.is_paused {
            // A meter cannot do negative work; some report a little when the
            // pedals turn backwards.
            self.power.push(watts.as_f64().max(0.0));
        }
    }

    /// Takes a cadence sample.
    pub fn cadence(&mut self, rpm: Rpm, at: Instant) {
        self.advance(at);
        if !self.is_paused && rpm.0.is_finite() {
            self.cadence.push(f64::from(rpm.0));
        }
    }

    /// Takes a heart-rate sample.
    pub fn heart_rate(&mut self, bpm: Bpm, at: Instant) {
        self.advance(at);
        if !self.is_paused {
            self.heart_rate.push(f64::from(bpm.0));
        }
    }

    /// Accounts for the time up to `at`. Call it regularly, so that a silent
    /// sensor is noticed.
    pub fn advance(&mut self, at: Instant) {
        if !self.is_paused {
            self.active += Duration::from_millis(at.millis_since(self.now));
        }
        self.now = self.now.max(at);
        while self.closed_seconds < self.active.as_secs() {
            self.close_second();
        }
    }

    /// Stops the timer.
    pub fn pause(&mut self, at: Instant) {
        self.advance(at);
        self.is_paused = true;
    }

    /// Starts the timer again. Values from before the pause are not held after
    /// it.
    pub fn resume(&mut self, at: Instant) {
        self.advance(at);
        if self.is_paused {
            self.is_paused = false;
            for channel in [&mut self.power, &mut self.cadence, &mut self.heart_rate] {
                channel.forget();
            }
            self.runs.push(Run {
                from: self.now,
                active: self.active,
            });
        }
    }

    /// Ends the lap at `at` and returns its numbers. What came after `at`
    /// belongs to the next lap.
    ///
    /// `at` may be in the past, back to the start of the lap: the engine tells
    /// of a boundary at the first tick after it, when later samples may already
    /// have been taken. Several boundaries are to be given in their order.
    ///
    /// Laps are made of whole seconds of active time. A second that `at` cuts
    /// in two goes to the next lap, so laps add up to the ride.
    pub fn lap(&mut self, at: Instant) -> Summary {
        self.advance(at);
        let lap_start = self.closed_seconds - self.lap_seconds.len() as u64;
        let length = self.active_at(at).as_secs().saturating_sub(lap_start) as usize;
        let next = self
            .lap_seconds
            .split_off(length.min(self.lap_seconds.len()));
        let ended = Totals::over(&self.lap_seconds, &self.config);
        self.lap = Totals::over(&next, &self.config);
        self.lap_seconds = next;
        ended.summary(self.config.ftp)
    }

    /// Active time at a session time that is not in the future.
    fn active_at(&self, at: Instant) -> Duration {
        let next = self.runs.partition_point(|run| run.from <= at);
        let Some(run) = next.checked_sub(1).and_then(|index| self.runs.get(index)) else {
            return Duration::ZERO;
        };
        // A pause ends the run; the next one starts at the same active time.
        let end = self.runs.get(next).map_or(self.active, |run| run.active);
        (run.active + Duration::from_millis(at.millis_since(run.from))).min(end)
    }

    /// The numbers of the lap in progress.
    #[must_use]
    pub fn current_lap(&self) -> Summary {
        self.lap.summary(self.config.ftp)
    }

    /// The numbers of the ride so far.
    #[must_use]
    pub fn ride(&self) -> Summary {
        self.ride.summary(self.config.ftp)
    }

    /// Power averaged over the last seconds.
    #[must_use]
    pub fn rolling_power(&self) -> RollingPower {
        let [over_3s, over_10s, over_30s] = self.rolling.each_ref().map(Rolling::mean);
        RollingPower {
            over_3s,
            over_10s,
            over_30s,
        }
    }

    fn close_second(&mut self) {
        let second = Second {
            power: self.power.close_second(),
            cadence: self.cadence.close_second(),
            heart_rate: self.heart_rate.close_second(),
        };
        for rolling in &mut self.rolling {
            rolling.push(second.power);
        }
        self.ride.add(second, &self.config);
        self.lap.add(second, &self.config);
        self.lap_seconds.push(second);
        self.closed_seconds += 1;
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const FTP: Watts = Watts(200);

    fn metrics() -> RideMetrics {
        RideMetrics::new(MetricsConfig::new(FTP), Instant(0))
    }

    /// One power sample in the middle of each second.
    fn ride(metrics: &mut RideMetrics, from: u64, seconds: u64, watts: i16) {
        for second in from..from + seconds {
            metrics.power(Watts(watts), Instant(second * 1000 + 500));
        }
        metrics.advance(Instant((from + seconds) * 1000));
    }

    fn close(value: Option<f64>, expected: f64) -> bool {
        value.is_some_and(|value| (value - expected).abs() < 1e-6)
    }

    #[test]
    fn without_an_ftp_there_are_no_zones_no_intensity_and_no_load() {
        let powers = [Some(0.0), Some(150.0), Some(300.0)].repeat(100);
        let summary = power_summary(powers, Watts(0), PowerZones::default());
        assert_eq!(summary.average_power, Some(150.0));
        assert!(summary.normalized_power.is_some());
        assert_eq!((summary.intensity_factor, summary.load), (None, None));
        assert_eq!(summary.time_in_zones, [Duration::ZERO; ZONE_COUNT]);
    }

    #[test]
    fn an_hour_at_ftp_is_a_load_of_100() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 3600, 200);
        let summary = metrics.ride();
        assert_eq!(summary.duration, Duration::from_secs(3600));
        assert!(close(summary.average_power, 200.0));
        assert!(close(summary.normalized_power, 200.0));
        assert!(close(summary.intensity_factor, 1.0));
        assert!(close(summary.load, 100.0));
        assert!((summary.work_kj - 720.0).abs() < 1e-9);
        assert_eq!(summary.time_in_zones[3], Duration::from_secs(3600));
    }

    #[test]
    fn nothing_measured_is_none_not_zero() {
        let mut metrics = metrics();
        metrics.advance(Instant(60_000));
        assert_eq!(
            metrics.ride(),
            Summary {
                duration: Duration::from_secs(60),
                ..Summary::default()
            }
        );
    }

    #[test]
    fn nothing_is_held_across_a_pause() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 10, 200);
        metrics.pause(Instant(10_000));
        metrics.resume(Instant(20_000));
        // Two silent seconds: a gap, not a repetition of the last 200 W.
        metrics.advance(Instant(22_000));
        ride(&mut metrics, 22, 10, 100);
        let summary = metrics.ride();
        assert_eq!(summary.duration, Duration::from_secs(22));
        assert!(close(summary.average_power, 150.0), "{summary:?}");
    }

    #[test]
    fn the_sample_rate_does_not_matter() {
        let mut once = metrics();
        ride(&mut once, 0, 60, 150);
        let mut often = metrics();
        for quarter in 0..240 {
            // 150 W on average within each second.
            let watts = [100, 200, 120, 180][quarter as usize % 4];
            often.power(Watts(watts), Instant(quarter * 250));
        }
        often.advance(Instant(60_000));
        assert_eq!(once.ride(), often.ride());
    }

    #[test]
    fn a_gap_counts_as_time_but_not_as_power() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 60, 200);
        // 40 s of silence, of which 3 are held.
        ride(&mut metrics, 100, 60, 100);
        let summary = metrics.ride();
        assert_eq!(summary.duration, Duration::from_secs(160));
        assert!(close(
            summary.average_power,
            (63.0 * 200.0 + 60.0 * 100.0) / 123.0
        ));
        assert!((summary.work_kj - 18.6).abs() < 1e-9);
        let in_zones: Duration = summary.time_in_zones.iter().sum();
        assert_eq!(in_zones, Duration::from_secs(123));
    }

    #[test]
    fn a_pause_is_cut_out() {
        let mut paused = metrics();
        ride(&mut paused, 0, 60, 200);
        paused.pause(Instant(60_000));
        ride(&mut paused, 60, 300, 90);
        paused.resume(Instant(360_000));
        ride(&mut paused, 360, 60, 100);
        let mut straight = metrics();
        ride(&mut straight, 0, 60, 200);
        ride(&mut straight, 60, 60, 100);
        assert_eq!(paused.ride(), straight.ride());
    }

    #[test]
    fn coasting_counts_for_power_and_not_for_cadence() {
        let mut metrics = metrics();
        for second in 0..60 {
            let at = Instant(second * 1000);
            let pedalling = second < 30;
            metrics.power(Watts(if pedalling { 200 } else { 0 }), at);
            metrics.cadence(Rpm(if pedalling { 90.0 } else { 0.0 }), at);
        }
        metrics.advance(Instant(60_000));
        let summary = metrics.ride();
        assert!(close(summary.average_power, 100.0));
        assert!(close(summary.average_cadence, 90.0));
        assert!(close(summary.average_cadence_with_zeros, 45.0));
        assert!(close(summary.max_cadence, 90.0));
    }

    #[test]
    fn heart_rate_statistics() {
        let mut metrics = metrics();
        for (second, bpm) in [120, 130, 140, 150].into_iter().enumerate() {
            metrics.heart_rate(Bpm(bpm), Instant(second as u64 * 1000));
        }
        metrics.advance(Instant(4000));
        let summary = metrics.ride();
        assert!(close(summary.average_heart_rate, 135.0));
        assert!(close(summary.min_heart_rate, 120.0));
        assert!(close(summary.max_heart_rate, 150.0));
    }

    #[test]
    fn rolling_power_covers_the_last_seconds() {
        let mut metrics = metrics();
        assert_eq!(metrics.rolling_power(), RollingPower::default());
        ride(&mut metrics, 0, 30, 100);
        ride(&mut metrics, 30, 6, 200);
        let rolling = metrics.rolling_power();
        assert!(close(rolling.over_3s, 200.0));
        assert!(close(rolling.over_10s, 160.0));
        assert!(close(rolling.over_30s, 120.0));
        // The sensor is lost: held for 3 s, then the short window empties first.
        metrics.advance(Instant(42_000));
        assert_eq!(metrics.rolling_power().over_3s, None);
        assert!(close(metrics.rolling_power().over_10s, 200.0));
    }

    #[test]
    fn laps_have_their_own_numbers() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 60, 100);
        // Reported half a second late: whole seconds stay whole.
        let first = metrics.lap(Instant(60_500));
        ride(&mut metrics, 61, 59, 300);
        let second = metrics.lap(Instant(120_000));
        assert!(close(first.average_power, 100.0));
        assert!(close(first.normalized_power, 100.0));
        // Second 60 had no sample of its own and repeats the last one.
        assert_eq!(second.duration, Duration::from_secs(60));
        assert!(close(second.average_power, (100.0 + 59.0 * 300.0) / 60.0));
        assert_eq!(metrics.current_lap(), Summary::default());
    }

    #[test]
    fn a_late_boundary_splits_where_it_was() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 60, 100);
        ride(&mut metrics, 60, 60, 300);
        ride(&mut metrics, 120, 10, 150);
        // The tick came at 130 s and tells of both.
        let first = metrics.lap(Instant(60_000));
        let second = metrics.lap(Instant(120_000));
        assert_eq!(first.duration, Duration::from_secs(60));
        assert!(close(first.average_power, 100.0));
        assert!(close(first.normalized_power, 100.0));
        assert_eq!(second.duration, Duration::from_secs(60));
        assert!(close(second.average_power, 300.0));
        assert_eq!(metrics.current_lap().duration, Duration::from_secs(10));
        assert!(close(metrics.current_lap().average_power, 150.0));
        // Before the lap even started: nothing.
        assert_eq!(metrics.lap(Instant(5000)), Summary::default());
        assert_eq!(metrics.current_lap().duration, Duration::from_secs(10));
    }

    #[test]
    fn a_late_boundary_is_found_across_pauses() {
        let mut metrics = metrics();
        ride(&mut metrics, 0, 30, 100);
        metrics.pause(Instant(30_000));
        metrics.resume(Instant(100_000));
        ride(&mut metrics, 100, 30, 100);
        metrics.pause(Instant(130_000));
        metrics.resume(Instant(200_000));
        ride(&mut metrics, 200, 30, 300);
        // During the second pause, after 60 active seconds.
        let lap = metrics.lap(Instant(150_000));
        assert_eq!(lap.duration, Duration::from_secs(60));
        assert!(close(lap.average_power, 100.0));
        assert_eq!(metrics.current_lap().duration, Duration::from_secs(30));
    }

    proptest! {
        /// Boundaries told late give the same laps as boundaries told in time.
        #[test]
        fn late_boundaries_change_nothing(
            seconds in proptest::collection::vec((any::<i16>(), any::<bool>()), 1..200),
        ) {
            let (mut prompt, mut late) = (metrics(), metrics());
            let mut prompt_laps = Vec::new();
            for (second, &(watts, is_lap)) in seconds.iter().enumerate() {
                let start = Instant(second as u64 * 1000);
                if is_lap {
                    prompt_laps.push(prompt.lap(start));
                }
                for metrics in [&mut prompt, &mut late] {
                    metrics.power(Watts(watts), start);
                }
            }
            let late_laps: Vec<_> = seconds
                .iter()
                .enumerate()
                .filter(|(_, (_, is_lap))| *is_lap)
                .map(|(second, _)| late.lap(Instant(second as u64 * 1000)))
                .collect();
            prop_assert_eq!(prompt_laps, late_laps);
            prop_assert_eq!(prompt.current_lap(), late.current_lap());
        }

        #[test]
        fn laps_add_up_to_the_ride(
            samples in proptest::collection::vec((0_u64..6000, any::<i16>(), any::<bool>()), 1..200),
        ) {
            let mut metrics = metrics();
            let mut now = 0;
            let (mut duration, mut work) = (Duration::ZERO, 0.0);
            for (wait, watts, is_lap) in samples {
                now += wait;
                metrics.power(Watts(watts), Instant(now));
                if is_lap {
                    let lap = metrics.lap(Instant(now));
                    duration += lap.duration;
                    work += lap.work_kj;
                }
            }
            let last = metrics.current_lap();
            let ride = metrics.ride();
            prop_assert_eq!(duration + last.duration, ride.duration);
            prop_assert_eq!(ride.duration, Duration::from_secs(now / 1000));
            prop_assert!((work + last.work_kj - ride.work_kj).abs() < 1e-6);
            if let (Some(average), Some(max)) = (ride.average_power, ride.max_power) {
                prop_assert!(average <= max + 1e-9);
                prop_assert!(ride.normalized_power.is_none_or(|np| np <= max + 1e-6));
            }
        }
    }

    #[test]
    fn a_series_of_powers_has_the_same_numbers_as_a_ride() {
        // An hour at FTP is a load of 100, by definition.
        let hour = power_summary([Some(190.0); 3600], Watts(190), PowerZones::default());
        assert!(hour.load.is_some_and(|load| (load - 100.0).abs() < 1e-9));
        assert_eq!(hour.time_in_zones[3], Duration::from_secs(3600));
        // What is not known counts in the duration only.
        let half = power_summary(
            [Some(190.0), None].repeat(1800),
            Watts(190),
            PowerZones::default(),
        );
        assert_eq!(half.duration, hour.duration);
        assert!(half.load.is_some_and(|load| (load - 50.0).abs() < 1e-9));
    }
}
