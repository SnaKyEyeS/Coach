//! What the rider reads when a turn on an API fails. The service's own words are never
//! shown: they are not the rider's language, and may quote what was sent.

use jiff::Timestamp;

use super::dialect::{Fault, Refusal};
use crate::backend::{Failure, FailureKind, Remedy};

pub(super) fn unreached() -> Failure {
    of(
        FailureKind::Service,
        "Cannot reach the coach. Check your connection.",
    )
}

pub(super) fn cut() -> Failure {
    of(
        FailureKind::Stopped,
        "The coach stopped without an answer. Try again.",
    )
}

pub(super) fn stalled() -> Failure {
    of(
        FailureKind::Stalled,
        "The coach did not finish in time. Try again.",
    )
}

pub(super) fn too_many_steps() -> Failure {
    of(
        FailureKind::TooMuch,
        "The coach did too much for one answer and was stopped. Ask for less.",
    )
}

pub(super) fn too_long() -> Failure {
    of(
        FailureKind::TooMuch,
        "The coach's answer grew too long and was stopped. Ask for less.",
    )
}

pub(super) fn full() -> Failure {
    let sentence = "This conversation has grown too long for the coach. Start a new one.";
    Failure {
        remedy: Remedy::NewConversation,
        ..of(FailureKind::TooMuch, sentence)
    }
}

/// What the rider reads where the model would not answer. It is kept in the conversation,
/// and marks there that what he said before it is not to be told again.
pub(crate) const DECLINED: &str = "The coach did not answer that. Ask in another way.";

pub(super) fn declined() -> Failure {
    of(FailureKind::Service, DECLINED)
}

/// The conversation is over what the app lets one request have.
pub(super) fn grown_long() -> Failure {
    let sentence = "This conversation has grown long. Start a new one.";
    Failure {
        remedy: Remedy::NewConversation,
        ..of(FailureKind::TooMuch, sentence)
    }
}

/// What a refusal of the service ends in.
pub(super) fn refused(refusal: Refusal) -> Failure {
    let (kind, sentence) = match refusal.fault {
        Fault::BadKey => (
            FailureKind::BadKey,
            "The coach's key was not accepted. Check it in the settings.",
        ),
        Fault::NoCredit => (
            FailureKind::NoCredit,
            "The account of the coach's key has no credit left. Check its billing.",
        ),
        Fault::Forbidden => (
            FailureKind::NoPlan,
            "The coach's key does not allow this. Check its account.",
        ),
        Fault::NoModel => (
            FailureKind::NoModel,
            "The coach's model is not available with your account. Choose another in the \
             settings.",
        ),
        Fault::RateLimit => (
            FailureKind::UsageLimit,
            "You have reached the limit of your key for now. Try again later.",
        ),
        Fault::Busy => (
            FailureKind::Service,
            "The coach is busy. Try again in a moment.",
        ),
        Fault::Server => (
            FailureKind::Service,
            "The coach's service failed. Try again.",
        ),
        Fault::TooLarge => return full(),
        Fault::Invalid => {
            let sentence = "The coach could not take this. Start a new conversation.";
            return Failure {
                remedy: Remedy::NewConversation,
                ..of(FailureKind::Service, sentence)
            };
        }
        Fault::Unreadable => return cut(),
        Fault::Other => return unreached(),
    };
    let mut failure = of(kind, sentence);
    if kind == FailureKind::UsageLimit {
        failure.retry_at_unix_ms = refusal.wait.and_then(|wait| {
            let wait = i64::try_from(wait.as_millis()).ok()?;
            Timestamp::now().as_millisecond().checked_add(wait)
        });
    }
    failure
}

fn of(kind: FailureKind, sentence: &str) -> Failure {
    Failure::new(kind, sentence)
}
