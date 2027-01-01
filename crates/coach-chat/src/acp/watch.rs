//! What is kept of an agent from turn to turn beside its session, and what is read in the
//! notifications that are not of the protocol's sessions: its start check, its allowance and
//! whether it is signed in. The shapes of `_claude/sdkMessage` are not verified
//! (`tests/golden/acp/`).

use agent_client_protocol::v1::schema::{
    QuotaMeter, QuotaMeterStatus, QuotaPool, QuotaPoolState, QuotaStatusUpdateNotification,
    SessionConfigKind, SessionConfigOptionCategory, SessionUpdate,
};
use jiff::Timestamp;
use serde_json::Value;

use super::profile::StartCheck;
use crate::backend::{Failure, FailureKind, Quota, TurnEvent};
use crate::claude_check;

/// What one child has shown of itself.
#[derive(Debug, Default)]
pub(super) struct Watch {
    check: Option<StartCheck>,
    /// The mode every turn is to run in, if the profile names one.
    mode: Option<String>,
    /// Whether it has passed its start check, or needs none. It stays so for as long as the
    /// child lives, and every further start message is checked again.
    pub(super) is_checked: bool,
    /// The limit of the account that was last told.
    pub(super) quota: Option<Quota>,
    /// When the limit that is reached starts afresh, by what was last told; none if none is
    /// reached.
    reached_resets: Option<i64>,
    /// Why it last said that it tries again, where that names a failure: what follows may not
    /// say it.
    pub(super) retried: Option<(FailureKind, bool)>,
}

/// What came of a notification.
pub(super) enum Seen {
    /// It has shown that it can be trusted.
    Checked,
    /// It has shown that it cannot, and why.
    Refused(Failure),
    /// It tries again, or gives up a wait that is too long.
    Retry(TurnEvent),
    /// Nothing that is acted on.
    Nothing,
}

impl Watch {
    pub(super) fn new(check: Option<StartCheck>, mode: Option<String>) -> Self {
        Self {
            check,
            mode,
            is_checked: check.is_none(),
            quota: None,
            reached_resets: None,
            retried: None,
        }
    }

    /// Reads a notification. `session` is the one that is talked in; none before it is open, and
    /// then no message of Claude Code's counts: it could be another session's.
    pub(super) fn notice(&mut self, method: &str, params: &Value, session: Option<&str>) -> Seen {
        if method == "quota/status_update" {
            if let Ok(update) =
                serde_json::from_value::<QuotaStatusUpdateNotification>(params.clone())
            {
                self.account(&update.pools);
            }
            return Seen::Nothing;
        }
        if method != "_claude/sdkMessage" || self.check != Some(StartCheck::Claude) {
            return Seen::Nothing;
        }
        if session.is_none_or(|session| params["sessionId"] != session) {
            return Seen::Nothing;
        }
        let message = &params["message"];
        match (message["type"].as_str(), message["subtype"].as_str()) {
            (Some("system"), Some("init")) => match claude_check::check_start(message, self.mode())
            {
                Ok(()) => {
                    self.is_checked = true;
                    Seen::Checked
                }
                Err(failure) => {
                    self.is_checked = false;
                    Seen::Refused(failure)
                }
            },
            (Some("system"), Some("api_retry")) => {
                let category = message["error"].as_str().unwrap_or_default();
                let status = message["error_status"].as_u64();
                self.retried = claude_check::sort(category, status, "");
                let mut event = claude_check::retry(message);
                if let TurnEvent::Failed(failure) = &mut event {
                    self.resets_in(failure);
                }
                Seen::Retry(event)
            }
            _ => Seen::Nothing,
        }
    }

    fn mode(&self) -> Option<&str> {
        self.mode.as_deref()
    }

    /// Whether an update says that the session has left the mode it is to run in.
    pub(super) fn leaves_mode(&self, update: &SessionUpdate) -> bool {
        let Some(mode) = self.mode() else {
            return false;
        };
        match update {
            SessionUpdate::CurrentModeUpdate(now) => &*now.current_mode_id.0 != mode,
            SessionUpdate::ConfigOptionUpdate(now) => now.config_options.iter().any(|option| {
                let is_mode = option.category == Some(SessionConfigOptionCategory::Mode)
                    || &*option.id.0 == "mode";
                match &option.kind {
                    SessionConfigKind::Select(select) => {
                        is_mode && &*select.current_value.0 != mode
                    }
                    _ => false,
                }
            }),
            _ => false,
        }
    }

    /// Takes a snapshot of the allowance: the limit that is closest counts. One without pools
    /// says nothing.
    pub(super) fn account(&mut self, pools: &[QuotaPool]) {
        if let Some((quota, is_reached)) = closest(pools) {
            self.reached_resets = quota.resets_at_unix_ms.filter(|_| is_reached);
            self.quota = Some(quota);
        }
    }

    /// A limit that is reached starts afresh when the account's reached one does.
    pub(super) fn resets_in(&self, failure: &mut Failure) {
        if failure.kind == FailureKind::UsageLimit && failure.retry_at_unix_ms.is_none() {
            failure.retry_at_unix_ms = self.reached_resets;
        }
    }
}

/// The limit closest to being reached: one that is reached before any that is not, then the
/// one with the largest share used. With whether it is reached.
fn closest(pools: &[QuotaPool]) -> Option<(Quota, bool)> {
    let is_reached = |pool: &QuotaPool, meter: &QuotaMeter| {
        meter.status == Some(QuotaMeterStatus::Exceeded)
            || pool.state == Some(QuotaPoolState::Exhausted)
    };
    let ((reached, _), meter) = pools
        .iter()
        .flat_map(|pool| pool.meters.iter().map(move |meter| (pool, meter)))
        .map(|(pool, meter)| {
            let rank = (is_reached(pool, meter), meter.used_percent.unwrap_or(-1.0));
            (rank, meter)
        })
        .max_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
    let quota = Quota {
        window: meter.meter_id.0.to_string(),
        used_share: meter.used_percent.map(|percent| percent / 100.0),
        resets_at_unix_ms: meter
            .resets_at
            .as_deref()
            .and_then(|at| at.parse::<Timestamp>().ok())
            .map(Timestamp::as_millisecond),
    };
    let is_reached = reached || meter.used_percent.is_some_and(|percent| percent >= 100.0);
    Some((quota, is_reached))
}

/// Whether an update is something the model did: said, thought or called. Nothing of it is
/// taken before the start check.
pub(super) fn is_deed(update: &SessionUpdate) -> bool {
    matches!(
        update,
        SessionUpdate::AgentMessageChunk(_)
            | SessionUpdate::AgentThoughtChunk(_)
            | SessionUpdate::ToolCall(_)
            | SessionUpdate::ToolCallUpdate(_)
            | SessionUpdate::Plan(_)
    )
}

/// What a notification says of the account: whether nobody is signed in; none if it says
/// nothing of it. The shapes of "signed out" are those that the real adapter sends right after
/// `initialize` (trial T1); those of "signed in" are guessed.
pub(super) fn says_signed_out(method: &str, params: &Value) -> Option<bool> {
    match method {
        "auth/status_update" => match params["state"].as_str()? {
            "unauthenticated" => Some(true),
            "authenticated" => Some(false),
            _ => None,
        },
        "_auth/status_update" => {
            let kind = params["authStatus"]["kind"].as_str()?;
            Some(kind == "none")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn pools(value: Value) -> Vec<QuotaPool> {
        let update = serde_json::from_value::<QuotaStatusUpdateNotification>(value);
        update.unwrap_or_else(|error| unreachable!("{error}")).pools
    }

    #[test]
    fn the_limit_closest_to_being_reached_counts() {
        let meter = |id: &str, percent: f64, status: &str, at: &str| json!({"meterId": id, "usedPercent": percent, "status": status, "resetsAt": at});
        let mut watch = Watch::new(None, None);
        watch.account(&pools(json!({"pools": [{"poolId": "plan", "meters": [
            meter("five_hour", 20.0, "ok", "2027-01-15T08:00:00Z"),
            meter("seven_day", 55.0, "warning", "2027-01-20T08:00:00Z"),
        ]}]})));
        let quota = watch.quota.clone().unwrap_or_default();
        assert_eq!(
            (quota.window.as_str(), quota.used_share),
            ("seven_day", Some(0.55))
        );
        // One that is reached comes first, whatever its share.
        watch.account(&pools(json!({"pools": [{"poolId": "plan", "meters": [
            meter("five_hour", 20.0, "exceeded", "2027-01-15T08:00:00Z"),
            meter("seven_day", 99.0, "ok", "2027-01-20T08:00:00Z"),
        ]}]})));
        let quota = watch.quota.clone().unwrap_or_default();
        assert_eq!(quota.window, "five_hour");
        assert_eq!(quota.resets_at_unix_ms, Some(1_800_000_000_000));
        // A snapshot with nothing in it says nothing.
        watch.account(&[]);
        assert_eq!(watch.quota.map(|q| q.window), Some("five_hour".to_owned()));
    }

    #[test]
    fn only_what_says_so_says_that_nobody_is_signed_in() {
        for (method, params, said) in [
            (
                "auth/status_update",
                json!({"state": "unauthenticated"}),
                Some(true),
            ),
            (
                "_auth/status_update",
                json!({"authStatus": {"kind": "none"}}),
                Some(true),
            ),
            (
                "auth/status_update",
                json!({"state": "authenticated"}),
                Some(false),
            ),
            (
                "_auth/status_update",
                json!({"authStatus": {"kind": "x"}}),
                Some(false),
            ),
            ("auth/status_update", json!({"state": "busy"}), None),
            ("session/update", json!({"state": "unauthenticated"}), None),
        ] {
            assert_eq!(says_signed_out(method, &params), said, "{method}");
        }
    }
}
