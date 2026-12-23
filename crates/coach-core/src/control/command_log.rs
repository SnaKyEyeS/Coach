//! What the trainer was told, and when.

use core::time::Duration;
use std::collections::VecDeque;

use crate::units::Instant;

/// How far back anyone asks. Older commands are dropped, but for the one still
/// in force then.
const KEPT: Duration = Duration::from_secs(60);

/// The commands of the last minute, oldest first.
#[derive(Debug, Clone, Default)]
pub(super) struct CommandLog(VecDeque<(Instant, f64)>);

impl CommandLog {
    pub(super) fn push(&mut self, watts: f64, at: Instant) {
        self.0.push_back((at, watts));
        while self
            .0
            .get(1)
            .is_some_and(|&(next, _)| Duration::from_millis(at.millis_since(next)) > KEPT)
        {
            self.0.pop_front();
        }
    }

    /// Average of the command in force between two moments, weighted by time.
    /// `None` if nothing was in force at the first.
    pub(super) fn average(&self, from: Instant, to: Instant) -> Option<f64> {
        let first = self
            .0
            .partition_point(|&(at, _)| at <= from)
            .checked_sub(1)?;
        if to <= from {
            return self.0.get(first).map(|&(_, watts)| watts);
        }
        let commands = self.0.iter().skip(first);
        let ends = commands.clone().skip(1).map(|&(at, _)| at.min(to));
        let sum: f64 = commands
            .zip(ends.chain([to]))
            .map(|(&(at, watts), end)| watts * end.millis_since(at.max(from)) as f64)
            .sum();
        Some(sum / to.millis_since(from) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_over_time_not_over_commands() {
        let mut log = CommandLog::default();
        assert_eq!(log.average(Instant(0), Instant(1000)), None);
        log.push(100.0, Instant(1000));
        log.push(200.0, Instant(4000));
        log.push(300.0, Instant(9000));
        // 100 W for 3 s, 200 W for 1 s.
        assert_eq!(log.average(Instant(1000), Instant(5000)), Some(125.0));
        assert_eq!(log.average(Instant(2000), Instant(3000)), Some(100.0));
        assert_eq!(log.average(Instant(9500), Instant(20_000)), Some(300.0));
        assert_eq!(log.average(Instant(5000), Instant(5000)), Some(200.0));
        // Before the first command.
        assert_eq!(log.average(Instant(500), Instant(5000)), None);
    }

    #[test]
    fn forgets_what_is_long_past_but_not_what_is_in_force() {
        let mut log = CommandLog::default();
        log.push(100.0, Instant(0));
        log.push(200.0, Instant(100_000));
        assert_eq!(log.average(Instant(50_000), Instant(60_000)), Some(100.0));
        log.push(300.0, Instant(200_000));
        assert_eq!(log.average(Instant(50_000), Instant(60_000)), None);
        assert_eq!(log.0.len(), 2);
    }
}
