//! Fitness, fatigue and form: what a series of daily loads adds up to.

/// Days over which fitness averages the load.
pub const FITNESS_DAYS: f64 = 42.0;
/// Days over which fatigue does.
pub const FATIGUE_DAYS: f64 = 7.0;

/// What a figure of form means. The one table of these, [`FORM_ZONES`], words form
/// wherever it is worded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormZone {
    /// Rested for so long that fitness falls.
    Transition,
    /// Rested.
    Fresh,
    /// Neither rested nor training much.
    Grey,
    /// The usual range for training.
    Optimal,
    /// Much more fatigue than the rider is used to.
    HighRisk,
}

/// One zone of form. A figure on a limit is in the zone nearer to zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FormBand {
    /// Which.
    pub zone: FormZone,
    /// Its name.
    pub name: &'static str,
    /// Its lower limit; none for the lowest.
    pub from: Option<f64>,
    /// Its upper limit; none for the highest.
    pub to: Option<f64>,
    /// The colour token of the interface that it is drawn in.
    pub colour: &'static str,
}

/// The zones of form, the highest first.
pub const FORM_ZONES: [FormBand; 5] = [
    band(
        FormZone::Transition,
        "Transition",
        Some(20.0),
        None,
        "form_transition",
    ),
    band(
        FormZone::Fresh,
        "Fresh",
        Some(5.0),
        Some(20.0),
        "form_fresh",
    ),
    band(
        FormZone::Grey,
        "Grey zone",
        Some(-10.0),
        Some(5.0),
        "form_grey",
    ),
    band(
        FormZone::Optimal,
        "Optimal",
        Some(-30.0),
        Some(-10.0),
        "form_optimal",
    ),
    band(
        FormZone::HighRisk,
        "High risk",
        None,
        Some(-30.0),
        "form_high_risk",
    ),
];

const fn band(
    zone: FormZone,
    name: &'static str,
    from: Option<f64>,
    to: Option<f64>,
    colour: &'static str,
) -> FormBand {
    FormBand {
        zone,
        name,
        from,
        to,
        colour,
    }
}

/// The zone of a figure of form.
#[must_use]
pub fn form_band(form: f64) -> &'static FormBand {
    let is_above = |limit: f64| {
        if limit > 0.0 {
            form > limit
        } else {
            form >= limit
        }
    };
    FORM_ZONES
        .iter()
        .find(|band| band.from.is_none_or(is_above))
        .unwrap_or(&FORM_ZONES[FORM_ZONES.len() - 1])
}

/// A stretch of a line of form that lies in one zone.
#[derive(Debug, Clone, PartialEq)]
pub struct FormRun {
    /// The zone it lies in.
    pub band: &'static FormBand,
    /// Its points: where along the line, and the form there.
    pub points: Vec<(f64, f64)>,
}

/// A line of form cut where it crosses a limit of a zone, so that each stretch can be
/// drawn in the colour of its zone. Between two points the line is straight; a stretch
/// ends and the next begins on the very limit.
#[must_use]
pub fn form_runs(line: &[(f64, f64)]) -> Vec<FormRun> {
    let limits: Vec<f64> = FORM_ZONES.iter().filter_map(|band| band.from).collect();
    let mut runs: Vec<FormRun> = Vec::new();
    for pair in line.windows(2) {
        let ((x, y), (to_x, to_y)) = (pair[0], pair[1]);
        let rises = to_y > y;
        let mut crossed: Vec<f64> = limits
            .iter()
            .copied()
            .filter(|&limit| limit > y.min(to_y) && limit < y.max(to_y))
            .collect();
        crossed.sort_by(|a, b| {
            if rises {
                a.total_cmp(b)
            } else {
                b.total_cmp(a)
            }
        });
        let mut from = (x, y);
        let cuts = crossed
            .into_iter()
            .map(|limit| (x + (to_x - x) * (limit - y) / (to_y - y), limit));
        for end in cuts.chain([(to_x, to_y)]) {
            let band = form_band(f64::midpoint(from.1, end.1));
            match runs.last_mut() {
                Some(run) if run.band.zone == band.zone => run.points.push(end),
                _ => runs.push(FormRun {
                    band,
                    points: vec![from, end],
                }),
            }
            from = end;
        }
    }
    runs
}

/// Where a rider stands at the end of a day.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fitness {
    /// Long-term average of the daily load ("CTL").
    pub fitness: f64,
    /// Short-term average of the daily load ("ATL").
    pub fatigue: f64,
}

impl Fitness {
    /// Fitness less fatigue ("TSB"), both of the same day.
    #[must_use]
    pub fn form(self) -> f64 {
        self.fitness - self.fatigue
    }

    /// Where the rider stands a day later, after a day of this load.
    ///
    /// The averages are exponentially weighted: each day keeps the share
    /// `exp(−1 / days)` of what was and takes the rest from its load. 42 and 7 days
    /// are the usual constants (`TrainingPeaks`, "A Coach's Guide to ATL, CTL & TSB").
    ///
    /// Two ways of writing it are about. This one, with the form of the same day, is
    /// that of intervals.icu according to a user of its forum, who found his own
    /// figures to agree with its API once he used it (thread 5788, posts of 2022,
    /// read on 2026-12-24; not a statement of its developer). The other blends in
    /// `1 / days` of the load, 1.2 % more for fitness and 7 % for fatigue, and
    /// `TrainingPeaks` subtracts the averages of the day before (its help page
    /// 204071764, "Form (TSB)").
    #[must_use]
    pub fn after(self, load: f64) -> Self {
        let blend = |average: f64, days: f64| {
            let kept = (-1.0 / days).exp();
            average * kept + load * (1.0 - kept)
        };
        Self {
            fitness: blend(self.fitness, FITNESS_DAYS),
            fatigue: blend(self.fatigue, FATIGUE_DAYS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_day_is_as_worked_out_by_hand() {
        // exp(−1/42) = 0.976472, exp(−1/7) = 0.866878.
        let first = Fitness::default().after(100.0);
        assert!(close(first.fitness, 2.3528), "{first:?}");
        assert!(close(first.fatigue, 13.3122), "{first:?}");
        assert!(close(first.form(), -10.9594));
        // A day of rest keeps the shares: 2.3528 × 0.976472, 13.3122 × 0.866878.
        let second = first.after(0.0);
        assert!(close(second.fitness, 2.2975), "{second:?}");
        assert!(close(second.fatigue, 11.5401), "{second:?}");
    }

    #[test]
    fn a_figure_on_a_limit_is_in_the_zone_nearer_to_zero() {
        use FormZone::{Fresh, Grey, HighRisk, Optimal, Transition};
        for (form, zone) in [
            (60.0, Transition),
            (20.1, Transition),
            (20.0, Fresh),
            (5.1, Fresh),
            (5.0, Grey),
            (0.0, Grey),
            (-10.0, Grey),
            (-10.1, Optimal),
            (-30.0, Optimal),
            (-30.1, HighRisk),
            (-90.0, HighRisk),
        ] {
            assert_eq!(form_band(form).zone, zone, "{form}");
        }
    }

    #[test]
    fn the_zones_cover_every_figure_and_meet_at_their_limits() {
        assert_eq!(FORM_ZONES[0].to, None);
        assert_eq!(FORM_ZONES[FORM_ZONES.len() - 1].from, None);
        for pair in FORM_ZONES.windows(2) {
            assert_eq!(pair[0].from, pair[1].to);
        }
    }

    #[test]
    fn a_line_is_cut_on_the_limits_it_crosses() {
        use FormZone::{Fresh, Grey, Optimal};
        // From 10 down to -20 in one step: 5 is crossed a sixth of the way, -10 two
        // thirds of it.
        let runs = form_runs(&[(0.0, 10.0), (1.0, -20.0), (2.0, -12.0)]);
        let zones: Vec<FormZone> = runs.iter().map(|run| run.band.zone).collect();
        assert_eq!(zones, [Fresh, Grey, Optimal]);
        assert_eq!(runs[0].points[0], (0.0, 10.0));
        assert!(close(runs[0].points[1].0, 1.0 / 6.0) && runs[0].points[1].1 == 5.0);
        assert!(close(runs[1].points[1].0, 2.0 / 3.0) && runs[1].points[1].1 == -10.0);
        // Each run begins where the one before it ends.
        assert_eq!(runs[0].points.last(), runs[1].points.first());
        assert_eq!(runs[2].points.len(), 3);
        assert!(form_runs(&[(0.0, 1.0)]).is_empty());
    }

    #[test]
    fn a_line_that_only_touches_a_limit_keeps_its_zone() {
        let runs = form_runs(&[(0.0, 2.0), (1.0, 5.0), (2.0, 2.0)]);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].band.zone, FormZone::Grey);
    }

    #[test]
    fn a_steady_load_is_where_both_end() {
        let state = (0..1000).fold(Fitness::default(), |state, _| state.after(50.0));
        assert!(close(state.fitness, 50.0) && close(state.form(), 0.0));
        // After its number of days an average has come 1 − 1/e of the way.
        let state = (0..42).fold(Fitness::default(), |state, _| state.after(100.0));
        assert!(close(state.fitness, 63.2121), "{state:?}");
    }
}
