//! The adapters for what the standard profiles do not cover: the one place that lists
//! them. The rest of the crate knows capabilities only.

use crate::profile::DriverFactory;
use crate::transport::Discovery;
use crate::zwift;

/// Their drivers.
pub(crate) const DRIVERS: [DriverFactory; 1] = [zwift::click];

/// What to call a device that one of them recognises by what it advertises.
pub(crate) fn name(discovery: &Discovery) -> Option<&'static str> {
    zwift::model(discovery).map(zwift::Model::name)
}
