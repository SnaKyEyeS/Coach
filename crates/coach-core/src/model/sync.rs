//! Where a stored thing stands on a platform it is synchronised with.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{EntityLink, LINE};
use crate::problem::{Report, Validate};

/// What remains to be done on the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOperation {
    /// Create it there, or bring it up to date.
    Push,
    /// Delete it there.
    Remove,
}

/// An operation waiting to be carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingOperation {
    /// Which.
    pub operation: SyncOperation,
    /// Since when it waits.
    pub since: Timestamp,
    /// How often it was tried.
    #[serde(default)]
    pub attempts: u32,
    /// When to try again, if it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_before: Option<Timestamp>,
}

/// One stored thing on one platform. There is at most one of these for each such
/// pair. It outlives the thing itself until the platform has let go of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncState {
    /// The platform's name, such as "intervals.icu".
    pub target: String,
    /// The stored thing.
    pub entity: EntityLink,
    /// What the platform calls it, once it is there. A ride with a name and no `last_sync`
    /// was found there: the app has not sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// A hash of the content last agreed on, to see on which side it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    /// When both sides last agreed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync: Option<Timestamp>,
    /// What waits to be done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingOperation>,
    /// Why the last attempt failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Validate for SyncState {
    fn check(&self, report: &mut Report) {
        report.title("target", &self.target, LINE);
        for (name, text) in [
            ("remote_id", &self.remote_id),
            ("content_hash", &self.content_hash),
        ] {
            if let Some(text) = text {
                report.title(name, text, LINE);
            }
        }
    }
}
