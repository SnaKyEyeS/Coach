//! Finding peripherals by what a person types: a part of the name, or the id.
//!
//! One product may be several peripherals of which only one is of use (a pair of
//! power pedals: one carries the power of both, the other only a maintenance
//! service). So among several matches, those advertising a service that Coach
//! can use win over the others.

use std::collections::BTreeMap;
use std::time::Duration;

use coach_core::gatt::service as svc;
use tokio::time::{Instant, timeout_at};

use crate::profile::is_usable;
use crate::transport::{DeviceId, Discovery, Scan};

/// How long to keep listening once every selector matches, to notice that a
/// name is ambiguous.
const SETTLE: Duration = Duration::from_millis(1500);
/// The same while a selector only matches peripherals of no evident use: the one
/// that is meant may advertise less often.
const SETTLE_UNUSABLE: Duration = Duration::from_secs(6);

/// Why a selection failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectError {
    /// Nothing matches.
    #[error(
        "no device matches \"{0}\" (is it awake, and not connected to a phone or another app?)"
    )]
    NotFound(String),
    /// Several peripherals match.
    #[error("\"{selector}\" matches several devices, use an id: {}", .matches.join(", "))]
    Ambiguous {
        /// What was typed.
        selector: String,
        /// Name and id of each match.
        matches: Vec<String>,
    },
    /// Several devices of one kind are around, and none was named.
    #[error("several {kind} found: {}", .found.join(", "))]
    SeveralOfAKind {
        /// The kind, in the plural.
        kind: &'static str,
        /// Name and id of each.
        found: Vec<String>,
    },
}

/// Name and id, for a message.
fn describe(discovery: &Discovery) -> String {
    format!(
        "{} [{}]",
        discovery.name.as_deref().unwrap_or("?"),
        discovery.id
    )
}

fn is_id(discovery: &Discovery, selector: &str) -> bool {
    discovery.id.0.eq_ignore_ascii_case(selector)
}

fn matches(discovery: &Discovery, selector: &str) -> bool {
    let name_matches = discovery
        .name
        .as_ref()
        .is_some_and(|name| name.to_lowercase().contains(&selector.to_lowercase()));
    is_id(discovery, selector) || name_matches
}

fn resolve(seen: &[&Discovery], selector: &str) -> Result<Discovery, SelectError> {
    if let Some(exact) = seen.iter().find(|d| is_id(d, selector)) {
        return Ok((*exact).clone());
    }
    let mut found: Vec<&Discovery> = seen
        .iter()
        .copied()
        .filter(|d| matches(d, selector))
        .collect();
    let mut prefer = |is_better: fn(&Discovery) -> bool| {
        if found.iter().any(|d| is_better(d)) {
            found.retain(|d| is_better(d));
        }
    };
    prefer(is_usable);
    // One heard just now wins over one the system only remembers.
    prefer(|d| d.rssi.is_some());
    match found.as_slice() {
        [] => Err(SelectError::NotFound(selector.to_owned())),
        [only] => Ok((*only).clone()),
        several => Err(SelectError::Ambiguous {
            selector: selector.to_owned(),
            matches: several.iter().map(|d| describe(d)).collect(),
        }),
    }
}

/// Listens to a scan for up to `limit` and returns the latest news of every
/// peripheral. Stops early if `done` says so, after the time it gives.
pub async fn scan_for(
    mut scan: Scan,
    limit: Duration,
    done: impl Fn(&BTreeMap<DeviceId, Discovery>) -> Option<Duration>,
) -> Vec<Discovery> {
    let mut seen = BTreeMap::new();
    let end = Instant::now() + limit;
    let mut stop = end;
    while let Ok(Some(discovery)) = timeout_at(stop, scan.recv()).await {
        seen.insert(discovery.id.clone(), discovery);
        if let Some(grace) = done(&seen) {
            stop = stop.min(Instant::now() + grace);
        }
    }
    seen.into_values().collect()
}

/// One peripheral per selector, in the order given.
///
/// # Errors
///
/// If a selector matches nothing or too much.
pub async fn find(
    scan: Scan,
    selectors: &[String],
    limit: Duration,
) -> Result<Vec<Discovery>, SelectError> {
    let seen = scan_for(scan, limit, |seen| {
        // An exact id needs no waiting; a name may match something not yet heard.
        if selectors.iter().all(|s| seen.values().any(|d| is_id(d, s))) {
            Some(Duration::ZERO)
        } else {
            let heard = |wanted: fn(&Discovery) -> bool| {
                selectors.iter().all(|s| {
                    seen.values()
                        .any(|d| matches(d, s) && d.rssi.is_some() && wanted(d))
                })
            };
            if heard(is_usable) {
                Some(SETTLE)
            } else {
                heard(|_| true).then_some(SETTLE_UNUSABLE)
            }
        }
    })
    .await;
    let seen: Vec<_> = seen.iter().collect();
    selectors.iter().map(|s| resolve(&seen, s)).collect()
}

/// One trainer, one other power meter and one heart-rate sensor among what was
/// just heard; as many of the three as there are. A choice between two of a kind
/// is not made: one may be the neighbour's.
///
/// # Errors
///
/// [`SelectError::SeveralOfAKind`].
pub fn one_of_each_kind(found: Vec<Discovery>) -> Result<Vec<Discovery>, SelectError> {
    type Kind = (&'static str, fn(&Discovery) -> bool);
    let kinds: [Kind; 3] = [
        ("trainers", |d| d.advertises(svc::FITNESS_MACHINE)),
        ("power meters", |d| {
            d.advertises(svc::CYCLING_POWER) && !d.advertises(svc::FITNESS_MACHINE)
        }),
        ("heart-rate sensors", |d| {
            d.advertises(svc::HEART_RATE)
                && !d.advertises(svc::FITNESS_MACHINE)
                && !d.advertises(svc::CYCLING_POWER)
        }),
    ];
    let mut found = found;
    found.retain(|d| d.rssi.is_some() && kinds.iter().any(|(_, is_one)| is_one(d)));
    for (kind, is_one) in kinds {
        let of_kind: Vec<String> = found.iter().filter(|d| is_one(d)).map(describe).collect();
        if of_kind.len() > 1 {
            return Err(SelectError::SeveralOfAKind {
                kind,
                found: of_kind,
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::transport::Transport;
    use crate::transport::sim::{self, SimTransport};
    use crate::transport::uuid16;

    fn seen(name: &str, services: &[u16], heard: bool) -> Discovery {
        Discovery {
            id: DeviceId(format!("id of {name}")),
            name: Some(name.to_owned()),
            rssi: heard.then_some(-60),
            services: services.iter().map(|&s| uuid16(s)).collect(),
            maker_data: BTreeMap::new(),
        }
    }

    /// As a real scan shows them: a pair of pedals is two peripherals. The names have the shape
    /// of real ones; their serial numbers are made up.
    #[test]
    fn the_match_that_offers_a_known_service_wins() {
        let left = seen("AssiomaPRO12345L", &[0x1818], true);
        let right = seen("AssiomaPRO12346R", &[], true);
        for order in [[&left, &right], [&right, &left]] {
            assert_eq!(resolve(&order, "assioma"), Ok(left.clone()));
        }
        // Named exactly, the other one can still be had.
        assert_eq!(resolve(&[&left, &right], "12346R"), Ok(right.clone()));
        assert_eq!(resolve(&[&right], "assioma"), Ok(right));
    }

    #[test]
    fn two_equally_good_matches_are_ambiguous() {
        let first = seen("Meter A", &[0x1818], true);
        let second = seen("Meter B", &[0x1818], true);
        assert!(matches!(
            resolve(&[&first, &second], "meter"),
            Err(SelectError::Ambiguous { matches, .. }) if matches.len() == 2
        ));
        // Unless only one of them is there now.
        let absent = seen("Meter B", &[0x1818], false);
        assert_eq!(resolve(&[&first, &absent], "meter"), Ok(first));
    }

    /// What a real scan shows, with made-up serial numbers.
    #[test]
    fn one_device_of_each_kind_is_chosen() {
        let found = vec![
            seen("KICKR CORE 0A1B", &[0x1818, 0x1826, 0xFC82], true),
            seen("Polar H10 0A1B2C3D", &[0x180D, 0xFEEE], true),
            seen("AssiomaPRO12345L", &[0x1818], true),
            seen("AssiomaPRO12346R", &[], true),
            seen("Television", &[0x180F], true),
            // Only remembered by the system: not a second strap.
            seen("Old strap", &[0x180D], false),
        ];
        let chosen = one_of_each_kind(found).unwrap();
        let names: Vec<&str> = chosen.iter().map(Discovery::label).collect();
        assert_eq!(
            names,
            ["KICKR CORE 0A1B", "Polar H10 0A1B2C3D", "AssiomaPRO12345L"]
        );
    }

    #[test]
    fn two_of_a_kind_are_not_chosen_between() {
        let straps = vec![
            seen("Strap A", &[0x180D], true),
            seen("Strap B", &[0x180D], true),
        ];
        assert!(matches!(
            one_of_each_kind(straps),
            Err(SelectError::SeveralOfAKind { found, .. }) if found.len() == 2
        ));
    }

    async fn find_one(selector: &str) -> Result<Vec<Discovery>, SelectError> {
        let transport = SimTransport::new(0);
        find(
            transport.scan().await.unwrap(),
            &[selector.to_owned()],
            Duration::from_secs(5),
        )
        .await
    }

    #[tokio::test(start_paused = true)]
    async fn by_name_part_or_id() {
        assert_eq!(
            find_one("trainer").await.unwrap()[0].name.as_deref(),
            Some(sim::TRAINER)
        );
        assert_eq!(
            find_one("sim:00:00:00:00:02").await.unwrap()[0]
                .name
                .as_deref(),
            Some(sim::PEDALS)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn unknown_and_ambiguous() {
        assert!(matches!(
            find_one("kickr").await,
            Err(SelectError::NotFound(_))
        ));
        assert!(matches!(
            find_one("sim").await,
            Err(SelectError::Ambiguous { matches, .. }) if matches.len() == 3
        ));
    }
}
