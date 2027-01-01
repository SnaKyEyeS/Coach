//! What an agent may do: call the app's tools, once each time it asks, and nothing else.

use std::sync::Arc;

use agent_client_protocol::v1;
use agent_client_protocol::v1::schema::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionResponse,
    SelectedPermissionOutcome,
};

use crate::backend::Pending;

/// A call of one of the app's tools that an agent asks leave for. For anything else it is
/// refused, and nobody is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionAsked {
    /// The tool's name.
    pub tool: String,
}

/// The answer. There is no "always": it would hold for what is not known yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// This one call.
    Allow,
    /// Not this one.
    Reject,
}

/// Who decides about a call of the app's tools. It may take its time, but not block: nothing
/// else waits for it, and it is dropped if the turn ends first.
pub type DecidePermission = Arc<dyn Fn(PermissionAsked) -> Pending<Permission> + Send + Sync>;

/// Allows each at once: what a tool changes is asked of the rider by the tool itself.
pub(super) fn allow_our_tools() -> DecidePermission {
    Arc::new(|_| Box::pin(std::future::ready(Permission::Allow)))
}

pub(super) type Responder = v1::Responder<RequestPermissionResponse>;

/// Answers a request; with none, that the turn is over.
pub(super) fn answer(
    responder: Responder,
    options: &[PermissionOption],
    permission: Option<Permission>,
) {
    let outcome = permission
        .and_then(|permission| choose(options, permission))
        .map_or(RequestPermissionOutcome::Cancelled, |option| {
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                option.option_id.clone(),
            ))
        });
    // It fails only if the agent is gone, and then nobody waits.
    let _ = responder.respond(RequestPermissionResponse::new(outcome));
}

/// The option for it. Where an agent offers no "once" to allow by, it is refused.
fn choose(options: &[PermissionOption], permission: Permission) -> Option<&PermissionOption> {
    let of = |kind: PermissionOptionKind| options.iter().find(|option| option.kind == kind);
    match permission {
        Permission::Allow => {
            of(PermissionOptionKind::AllowOnce).or_else(|| of(PermissionOptionKind::RejectOnce))
        }
        Permission::Reject => {
            of(PermissionOptionKind::RejectOnce).or_else(|| of(PermissionOptionKind::RejectAlways))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PermissionOptionKind::{AllowAlways, AllowOnce, RejectAlways, RejectOnce};

    #[test]
    fn what_is_allowed_is_allowed_once() {
        let chosen = |kinds: &[PermissionOptionKind], permission| {
            let options: Vec<_> = kinds
                .iter()
                .map(|kind| PermissionOption::new(format!("{kind:?}"), "", *kind))
                .collect();
            choose(&options, permission).map(|option| option.kind)
        };
        let all = [AllowAlways, AllowOnce, RejectAlways, RejectOnce];
        assert_eq!(chosen(&all, Permission::Allow), Some(AllowOnce));
        assert_eq!(chosen(&all, Permission::Reject), Some(RejectOnce));
        assert_eq!(
            chosen(&[AllowAlways, RejectOnce], Permission::Allow),
            Some(RejectOnce)
        );
        assert_eq!(chosen(&[AllowAlways], Permission::Allow), None);
        assert_eq!(
            chosen(&[AllowAlways, RejectAlways], Permission::Reject),
            Some(RejectAlways)
        );
        assert_eq!(chosen(&[AllowAlways, AllowOnce], Permission::Reject), None);
    }
}
