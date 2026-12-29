//! Proposals: made by the coach, decided on by the rider.

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::AppError;
use coach_app_core::proposals::{ProposalCard, ProposalsState};
use coach_core::model::settings::COACH_ANSWER_WAIT;
use coach_core::model::{
    Change, Draft, EntityLink, Id, Plan, PlanFile, Proposal, ProposalStatus, Ride,
};
use coach_core::problem::Validate as _;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Done, ToolError, object, plan_names, without_nulls};
use crate::changes::{self, ChangeInput, FollowInput};

/// Most pending proposals in one answer.
const MOST_PENDING: usize = 30;
const MOST_RECENT: usize = 10;

pub(super) fn propose_schema() -> Value {
    object(
        json!({
            "reason": {"type": "string", "description": "Why, in a sentence or two."},
            "changes": {
                "type": "array",
                "minItems": 1,
                "items": {"type": "object", "minProperties": 1, "maxProperties": 1},
            },
            "evidence": {"type": "array", "items": {"type": "string"}},
            "ride_id": {"type": "string", "description": "The ride that gave rise to it."},
        }),
        &["reason", "changes"],
    )
}

pub(super) fn propose_plan_schema() -> Value {
    object(
        json!({
            "reason": {"type": "string", "description": "Why, in a sentence or two."},
            "plan": {"type": "object", "description": "See get_format with kind plan."},
            "replaces_plan_id": {
                "type": "string",
                "description": "A plan whose content this one replaces: its workouts and \
                                sessions give way, what was ridden stays. It stays the same \
                                plan, followed or not.",
            },
            "follow": {
                "type": "object",
                "description": "Put the plan on the calendar as well; the rider is always asked. \
                                Give `starts` or `ends_on_goal`. Leave out if the plan it \
                                replaces is followed: it stays so.",
                "properties": {
                    "starts": {"type": "string", "format": "date",
                               "description": "The Monday of the first week placed."},
                    "ends_on_goal": {"type": "boolean",
                                     "description": "The last week is the goal's."},
                    "from_week": {"type": "integer", "minimum": 1,
                                  "description": "First week of the plan that is ridden."},
                },
                "additionalProperties": false,
            },
            "evidence": {"type": "array", "items": {"type": "string"}},
        }),
        &["reason", "plan"],
    )
}

/// Where a proposal stands, as the coach is told it: by the tools here and by the
/// chat's note on what became of earlier ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// In a word: `pending`, `applied`, `accepted`, `declined`, `closed`,
    /// `expired` or `undone`.
    pub outcome: &'static str,
    /// In a few words, to follow the change: "declined by the rider".
    pub short: String,
    /// What it means for the coach, in sentences.
    pub meaning: String,
}

impl Standing {
    fn new(outcome: &'static str, short: impl Into<String>, meaning: impl Into<String>) -> Self {
        Self {
            outcome,
            short: short.into(),
            meaning: meaning.into(),
        }
    }

    /// Of a proposal as it is now.
    #[must_use]
    pub fn of(card: &ProposalCard) -> Self {
        let mut standing = Self::of_the_rest(card);
        let is_open_or_done = matches!(
            card.status,
            ProposalStatus::Pending | ProposalStatus::Accepted
        );
        if is_open_or_done && !card.fallen.is_empty() {
            standing.meaning.push_str(
                " That is so of what is in `changes`: a newer proposal has taken the others \
                 over, and what is in `taken_over` was not done by this one.",
            );
        }
        standing
    }

    /// The same, whatever has fallen out of it.
    fn of_the_rest(card: &ProposalCard) -> Self {
        if card.undone_at_unix_ms.is_some() {
            return Self::new(
                "undone",
                "carried out, then taken back by the rider: nothing of it stands",
                "It was carried out, then the rider took it back: what it changed is as \
                 before. Do not propose it again unasked.",
            );
        }
        match card.status {
            ProposalStatus::Pending => Self::new(
                "pending",
                "still waits for the rider",
                "The rider has not answered yet: nothing is changed so far. The proposal \
                 stays open; list_proposals tells later what became of it.",
            ),
            ProposalStatus::Accepted if card.applied_without_asking => Self::new(
                "applied",
                "carried out without asking",
                "The rider lets you make this kind of change without asking: it is done. The \
                 app tells the rider, who can undo it. Say what you changed.",
            ),
            ProposalStatus::Accepted => {
                Self::new("accepted", "carried out", "The rider accepted: it is done.")
            }
            ProposalStatus::Declined => {
                let comment = match card.answer.as_str() {
                    "" => String::new(),
                    answer => format!(": {answer}"),
                };
                let next = if card.answer.is_empty() {
                    "Do not propose it again unasked."
                } else {
                    "If what the rider said asks for something else, propose that; do not propose \
                     the same again unasked."
                };
                Self::new(
                    "declined",
                    format!("declined by the rider{comment}"),
                    format!("The rider said no: nothing was changed. {next}"),
                )
            }
            ProposalStatus::Expired => match &card.closed_because {
                Some(why) => Self::new(
                    "closed",
                    format!("closed before the rider answered, {why}: nothing was changed"),
                    format!(
                        "It was closed before the rider answered, {why}: nothing was changed. \
                         The rider has not said no."
                    ),
                ),
                None => Self::new(
                    "expired",
                    "expired: nothing was changed",
                    "Nobody decided in time: nothing was changed.",
                ),
            },
        }
    }
}

/// What has fallen out of a proposal, with why; none if nothing has.
fn taken_over(card: &ProposalCard) -> Option<Vec<String>> {
    let told = card.fallen.iter().map(|fallen| {
        let because = fallen.because_text.to_lowercase();
        format!("{}: {because}", fallen.line.whole())
    });
    (!card.fallen.is_empty()).then(|| told.collect())
}

fn card(card: &ProposalCard) -> Value {
    let standing = Standing::of(card);
    without_nulls(json!({
        "id": card.id,
        "by": card.source,
        "outcome": standing.outcome,
        // For one that still waits there is nothing to add.
        "meaning": (card.status != ProposalStatus::Pending).then_some(&standing.meaning),
        "changes": card.changes,
        "taken_over": taken_over(card),
        "reason": card.reason,
        "rider_comment": (!card.answer.is_empty()).then_some(&card.answer),
        "closed_because": card.closed_because,
    }))
}

pub(super) async fn list_proposals(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct None {}
    let None {} = call.arguments()?;
    let state = call.app.proposals().latest();
    let pending: Vec<Value> = state.pending.iter().take(MOST_PENDING).map(card).collect();
    let recent: Vec<Value> = state.recent.iter().take(MOST_RECENT).map(card).collect();
    Ok(json!({"pending": pending, "recent": recent}).into())
}

pub(super) async fn propose(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        reason: String,
        changes: Vec<ChangeInput>,
        #[serde(default)]
        evidence: Vec<String>,
        ride_id: Option<Id<Ride>>,
    }
    let arguments: Arguments = call.arguments()?;
    let changes = changes::convert(&call.app, call.today(), arguments.changes).await?;
    let draft = Draft {
        changes,
        reason: arguments.reason,
        evidence: arguments.evidence,
        about: arguments.ride_id.map(EntityLink::Ride),
        expires_at: None,
    };
    put(call, draft).await
}

pub(super) async fn propose_plan(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        reason: String,
        plan: Value,
        replaces_plan_id: Option<Id<Plan>>,
        follow: Option<FollowInput>,
        #[serde(default)]
        evidence: Vec<String>,
    }
    let arguments: Arguments = call.arguments()?;
    let plan: PlanFile = serde_path_to_error::deserialize(&arguments.plan).map_err(|error| {
        let path = error.path().to_string();
        let path = if path == "." {
            String::new()
        } else {
            format!(".{path}")
        };
        ToolError::new(format!("plan{path}: {}", error.into_inner()))
    })?;
    plan.validate()
        .map_err(|problems| ToolError::new(format!("plan: {problems}")))?;
    let follow = arguments.follow.map(FollowInput::follow);
    let change = match arguments.replaces_plan_id {
        Some(id) => {
            if !plan_names(&call.app).contains_key(&id) {
                return Err(ToolError::new(format!(
                    "replaces_plan_id: there is no plan {id}"
                )));
            }
            Change::RewritePlan {
                id,
                revision: None,
                plan,
                follow,
            }
        }
        None => Change::CreatePlan { plan, follow },
    };
    let draft = Draft {
        changes: vec![change],
        reason: arguments.reason,
        evidence: arguments.evidence,
        about: None,
        expires_at: None,
    };
    put(call, draft).await
}

/// How long to wait for the rider.
fn answer_wait(call: &Call) -> Duration {
    call.options.answer_wait.unwrap_or_else(|| {
        let minutes = call.app.settings().latest().get(&COACH_ANSWER_WAIT);
        Duration::from_secs(u64::try_from(minutes.unwrap_or(5)).unwrap_or(5) * 60)
    })
}

/// Waits until the rider has decided, the time is up or nobody waits any more.
async fn decided(call: &Call, id: Id<Proposal>) -> Option<ProposalCard> {
    // Nobody is looking: it stays where pending proposals are shown.
    if call.app.coach_is_unattended() {
        return None;
    }
    let is_open = |state: &ProposalsState| {
        state
            .find(id)
            .is_some_and(|card| card.status == ProposalStatus::Pending)
    };
    let mut proposals = call.app.proposals();
    tokio::select! {
        state = proposals.until(|state| !is_open(state)) => state?.find(id).cloned(),
        () = tokio::time::sleep(answer_wait(call)) => None,
        () = call.cancelled.cancelled() => None,
        () = call.stopped.cancelled() => None,
    }
}

/// Days after which a proposal of the coach is no longer worth deciding on.
const WORTH_DAYS: i64 = 14;

/// When a proposal runs out: after [`WORTH_DAYS`], and for one that puts a session
/// on a day, at the end of that day, so that accepting it late cannot put it into
/// the past.
fn expiry(today: Date, changes: &[Change]) -> Result<Timestamp, ToolError> {
    let days = changes.iter().filter_map(|change| match change {
        Change::CreateSession(session) | Change::ReplaceSession { session, .. } => {
            Some(session.date)
        }
        Change::MoveSession { to, .. } => Some(*to),
        _ => None,
    });
    let last = today.saturating_add(WORTH_DAYS.days());
    let day = days
        .filter(|day| *day >= today)
        .min()
        .map_or(last, |day| day.min(last));
    let end = day
        .tomorrow()
        .and_then(|day| day.to_zoned(TimeZone::system()));
    end.map(|end| end.timestamp())
        .map_err(|error| ToolError::new(format!("the day is out of range: {error}")))
}

/// Whether the change adds something that was not there: carried out twice, it is
/// there twice.
fn is_creation(change: &Change) -> bool {
    matches!(
        change,
        Change::CreateSession(_)
            | Change::CreateWorkout(_)
            | Change::CreatePlan { .. }
            | Change::DuplicatePlan { .. }
            | Change::AddPlanSession(_)
    )
}

/// Refuses a draft whose every creation already waits for the rider.
fn check_not_waiting(app: &App, draft: &Draft) -> Result<(), ToolError> {
    if !draft.changes.iter().all(is_creation) {
        return Ok(());
    }
    let waiting = app
        .store()
        .read(|reader| reader.all::<Proposal>())
        .map_err(AppError::from)?;
    let same = waiting.iter().find(|one| {
        one.data.status == ProposalStatus::Pending && one.data.draft.changes == draft.changes
    });
    match same {
        Some(one) => Err(ToolError::new(format!(
            "the same proposal already waits for the rider ({}): do not make it again",
            one.id
        ))),
        None => Ok(()),
    }
}

/// Puts a draft to the rider and says what became of it.
async fn put(call: Call, mut draft: Draft) -> Result<Done, ToolError> {
    draft.expires_at = Some(expiry(call.today(), &draft.changes)?);
    check_not_waiting(&call.app, &draft)?;
    let proposed = call.app.propose_as_coach(draft).await?;
    let id = proposed.id;
    let waited = if proposed.status == ProposalStatus::Pending {
        decided(&call, id).await
    } else {
        None
    };
    // What he said to it reaches the coach with this answer.
    if let Some(card) = &waited
        && !card.answer.is_empty()
    {
        call.app.answers_were_told(vec![id]).await?;
    }
    // As it is now, also when nobody waited to the end.
    let card = waited.or_else(|| call.app.proposals().latest().find(id).cloned());
    let card = card.ok_or_else(|| {
        ToolError::new("the proposal was made and is no longer listed: see list_proposals")
    })?;
    let standing = Standing::of(&card);
    let result = without_nulls(json!({
        "outcome": standing.outcome,
        "meaning": standing.meaning,
        "proposal_id": id,
        "changes": card.changes,
        "taken_over": taken_over(&card),
        "rider_comment": (!card.answer.is_empty()).then_some(&card.answer),
    }));
    Ok(Done {
        result,
        outcome: standing.outcome.to_owned(),
    })
}
