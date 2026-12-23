//! Which quantities of a device have stopped arriving.

use std::collections::HashMap;
use std::time::Duration;

use coach_core::sample::Capability;
use coach_core::units::Instant;

struct Watched {
    /// Last reading, or the start of the watch.
    since: Instant,
    limit: Duration,
    stale: bool,
}

/// Tracks the quantities of one connection.
#[derive(Default)]
pub(crate) struct Staleness {
    limits: HashMap<Capability, Duration>,
    watched: HashMap<Capability, Watched>,
}

impl Staleness {
    /// Declares a quantity; `expected` ones are watched from `now`.
    pub(crate) fn declare(
        &mut self,
        capability: Capability,
        limit: Duration,
        expected: bool,
        now: Instant,
    ) {
        let entry = self.limits.entry(capability).or_insert(limit);
        *entry = limit.max(*entry);
        let limit = *entry;
        if expected {
            self.watched.entry(capability).or_insert(Watched {
                since: now,
                limit,
                stale: false,
            });
        }
    }

    /// Notes a reading. Returns `true` if the quantity was stale.
    pub(crate) fn seen(&mut self, capability: Capability, now: Instant) -> bool {
        let Some(&limit) = self.limits.get(&capability) else {
            return false;
        };
        let watched = self.watched.entry(capability).or_insert(Watched {
            since: now,
            limit,
            stale: false,
        });
        watched.since = now;
        watched.limit = limit;
        std::mem::take(&mut watched.stale)
    }

    /// The quantities that have just become stale.
    pub(crate) fn expire(&mut self, now: Instant) -> Vec<Capability> {
        self.watched
            .iter_mut()
            .filter_map(|(&capability, watched)| {
                let silent = Duration::from_millis(now.millis_since(watched.since));
                (!watched.stale && silent > watched.limit).then(|| {
                    watched.stale = true;
                    capability
                })
            })
            .collect()
    }
}
