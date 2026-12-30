//! What the rider chooses to do about the differences, and the doing of it.
//!
//! A value of a difference is chosen, or the choice taken back. That is kept in memory,
//! under the mark of the question it was made of, and writes nothing. Settling is one
//! command with the answers as they were shown; each counts only for the question that is
//! asked by then, and is done or refused on its own. What is taken over is applied at
//! once: settling is the rider's consent.
//!
//! Locks: the choices are a leaf. Nothing else is taken while they are held.

use std::collections::BTreeMap;

use coach_core::model::{
    Change, Draft, Id, PlannedSession, ProfileEntry, ProfileValue, Record, Source,
};
use coach_store::{Area, Writer};
use coach_sync::intervals_icu::NAME;
use coach_sync::platform::ActivitySource as _;
use coach_sync::queue::{Difference, is_one_ride};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::differences::{
    ALL_DELETED, DifferenceAction, DifferenceEffect, Seen, SyncDifference, figure_key, figures, list, ride_key, session_key,
};
use super::{Client, NO_ACCOUNT, ask};
use crate::app::{App, Core, lock};
use crate::command::{Command, Failure};
use crate::error::{AppError, Result};
use crate::library::take_in_ride;
use crate::offer::{Action, Offer};
use crate::proposals::{Proposed, put};
use crate::reply::Reply;
use crate::ride::would_touch;

/// One answer of the rider's, as it was shown to him.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferenceAnswer {
    /// The difference's `id`.
    pub id: String,
    /// Its `mark` as it was shown.
    pub mark: String,
    /// What was chosen.
    pub action: DifferenceAction,
}

/// What came of one answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferenceResult {
    /// The difference's `id`.
    pub id: String,
    /// Why it was not done; none if it was.
    pub refused_text: Option<String>,
}

/// The foot of the list: what settling would do, and the button that does it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DifferencesFoot {
    /// What the choices come to, or what was settled last, or that nothing is written yet.
    pub line: String,
    /// Settles what is chosen; refused while nothing is. None without any difference.
    pub settle: Option<Offer>,
}

/// What the rider has chosen, and what is said of it. Held in memory only.
#[derive(Default)]
pub(super) struct Choices {
    /// By difference: the mark it was chosen of, and what.
    chosen: BTreeMap<String, (String, DifferenceAction)>,
    /// Why a difference is not chosen any more.
    noted: BTreeMap<String, String>,
    /// How many were settled by the last press, while nothing has been chosen since.
    settled: usize,
    /// How often all of it was forgotten: what was begun before says nothing after.
    forgotten: u64,
}

impl Choices {
    pub(super) fn forget(&mut self) {
        *self = Self {
            forgotten: self.forgotten + 1,
            ..Self::default()
        };
    }
}

const SETTLED: AppError = AppError::NotNow("This difference is not there any more.");
/// Said of an answer to what is asked no more, also of a choice that was made of it.
pub(super) const CHANGED_TEXT: &str = "This changed meanwhile. Look again.";
/// Said of a difference that is gone without an answer.
/// It is not said that it differs no more: several told in one may be told one by one now.
pub(super) const GONE_TEXT: &str = "Not asked any more.";
const CHANGED: AppError = AppError::NotNow(CHANGED_TEXT);
const NO_CHOICE: AppError = AppError::NotNow("That cannot be done about this difference.");

// ---- What is shown ---------------------------------------------------------------

/// Marks what is chosen in the rows as they are now, and words the foot. A choice whose
/// question has changed is dropped, and the row says so.
pub(super) fn show(
    core: &Core,
    differences: &mut [SyncDifference],
    all_deleted: usize,
) -> DifferencesFoot {
    let mut choices = lock(&core.sync.choices);
    let Choices { chosen, noted, .. } = &mut *choices;
    chosen.retain(|id, (mark, _)| {
        let Some(shown) = differences.iter().find(|shown| shown.id == *id) else {
            return false;
        };
        let is_same = shown.mark == *mark;
        if !is_same {
            noted.insert(id.clone(), CHANGED_TEXT.to_owned());
        }
        is_same
    });
    noted.retain(|id, _| differences.iter().any(|shown| shown.id == *id));
    let mut answers = Vec::new();
    let mut tally = Tally::default();
    for difference in differences.iter_mut() {
        difference.note_text = noted.get(&difference.id).cloned();
        let Some((_, action)) = chosen.get(&difference.id) else {
            continue;
        };
        let how_many = if difference.id == ALL_DELETED {
            all_deleted
        } else {
            1
        };
        for side in [&mut difference.here, &mut difference.there] {
            if side.offer.action != action.offered_as() {
                continue;
            }
            side.chosen = true;
            tally.add(side.effect, how_many);
            let take_back = Command::ChooseDifference {
                id: difference.id.clone(),
                mark: difference.mark.clone(),
                action: None,
            };
            side.offer = Offer::new(side.offer.action, side.offer.label.clone(), take_back);
            answers.push(DifferenceAnswer {
                id: difference.id.clone(),
                mark: difference.mark.clone(),
                action: *action,
            });
        }
    }
    let line = if differences.is_empty() {
        "Nothing left to settle.".to_owned()
    } else if !answers.is_empty() {
        tally.words()
    } else if choices.settled > 0 {
        format!("{} settled. The rest waits for later.", choices.settled)
    } else {
        "Nothing is written until you press Settle.".to_owned()
    };
    let settle = (!differences.is_empty()).then(|| {
        if answers.is_empty() {
            let nothing = Some("Choose a value first.");
            Offer::to_ask(Action::Settle, "Settle").unless(nothing)
        } else {
            let label = format!("Settle {}", answers.len());
            Offer::new(
                Action::Settle,
                label,
                Command::SettleDifferences { answers },
            )
        }
    });
    DifferencesFoot { line, settle }
}

/// How many things each effect of the choices is of.
#[derive(Default)]
struct Tally {
    replaced: usize,
    sent: usize,
    deleted_there: usize,
    taken: usize,
    deleted_here: usize,
    left: usize,
}

impl Tally {
    fn add(&mut self, effect: DifferenceEffect, how_many: usize) {
        let count = match effect {
            DifferenceEffect::ReplacesThere => &mut self.replaced,
            DifferenceEffect::SendsAgain => &mut self.sent,
            DifferenceEffect::DeletesThere => &mut self.deleted_there,
            DifferenceEffect::TakesOver => &mut self.taken,
            DifferenceEffect::DeletesHere => &mut self.deleted_here,
            DifferenceEffect::Leaves => &mut self.left,
        };
        *count += how_many;
    }

    /// "Replaces 1 and deletes 4 on intervals.icu. Takes 2 over here."
    fn words(&self) -> String {
        let phrase = |parts: &[(usize, &str, &str)], end: &str| {
            let said: Vec<String> = parts
                .iter()
                .filter(|(count, ..)| *count > 0)
                .map(|(count, verb, after)| format!("{verb} {count}{after}"))
                .collect();
            let (last, rest) = said.split_last()?;
            let joined = if rest.is_empty() {
                last.clone()
            } else {
                format!("{} and {last}", rest.join(", "))
            };
            let mut letters = joined.chars();
            let first = letters.next()?.to_uppercase();
            Some(format!("{first}{}{end}", letters.as_str()))
        };
        let there = phrase(
            &[
                (self.replaced, "replaces", ""),
                (self.sent, "sends", " again"),
                (self.deleted_there, "deletes", ""),
            ],
            &format!(" on {NAME}."),
        );
        let here = phrase(
            &[
                (self.taken, "takes", " over"),
                (self.deleted_here, "deletes", ""),
            ],
            " here.",
        );
        let left = (self.left > 0).then(|| {
            let they = if self.left == 1 { "it is" } else { "they are" };
            format!("Leaves {} as {they}.", self.left)
        });
        let parts: Vec<String> = [there, here, left].into_iter().flatten().collect();
        parts.join(" ")
    }
}

// ---- Choosing and settling -------------------------------------------------------

/// The difference with this name, if it is still shown, is the question that was answered
/// and this can be done about it.
fn answerable(
    shown: &[SyncDifference],
    id: &str,
    mark: &str,
    action: DifferenceAction,
) -> Result<()> {
    let shown = shown.iter().find(|shown| shown.id == id).ok_or(SETTLED)?;
    if shown.mark != mark {
        return Err(CHANGED);
    }
    let is_offered = [&shown.here, &shown.there]
        .iter()
        .any(|side| side.offer.action == action.offered_as());
    if !is_offered {
        return Err(NO_CHOICE);
    }
    Ok(())
}

/// What is shown now.
fn shown(core: &Core) -> Result<Vec<SyncDifference>> {
    let seen = lock(&core.sync.seen).clone();
    core.store.read(|reader| Ok(list(core, reader, &seen)))?
}

impl App {
    /// Chooses what to do about one of the
    /// [`SyncOverview::differences`](super::SyncOverview), or with no `action` takes the
    /// choice back. Nothing is written by it, here or there. `mark` is that of the
    /// difference as it was shown: if another is asked of it by now, it is not chosen.
    pub fn choose_difference(
        &self,
        id: impl Into<String>,
        mark: impl Into<String>,
        action: Option<DifferenceAction>,
    ) -> Reply<()> {
        let (id, mark) = (id.into(), mark.into());
        self.submit(move |core| {
            let checked = match action {
                Some(action) => answerable(&shown(core)?, &id, &mark, action),
                None => Ok(()),
            };
            let seen = lock(&core.sync.seen).clone();
            let mut choices = lock(&core.sync.choices);
            choices.settled = 0;
            choices.noted.remove(&id);
            match (action, &checked) {
                (Some(action), Ok(())) => {
                    // Of one ride that is listed twice only one is taken in.
                    choices.chosen.retain(|other, (_, chosen)| {
                        let takes = DifferenceAction::TakeTheirs;
                        let is_one_taken = action == takes || *chosen == takes;
                        !(is_one_taken && *other != id && is_listed_twice(&seen, &id, other))
                    });
                    choices.chosen.insert(id, (mark, action));
                }
                (Some(_), Err(_)) => {
                    choices.chosen.remove(&id);
                    choices.noted.insert(id, CHANGED_TEXT.to_owned());
                }
                (None, _) => {
                    choices.chosen.remove(&id);
                }
            }
            drop(choices);
            // Also after a refusal: what is asked by now may have been learnt since the
            // page was made.
            core.touch(&[Area::Sync]);
            checked
        })
    }

    /// Forgets what was chosen, and what was said of it: the list is closed.
    pub fn forget_difference_choices(&self) -> Reply<()> {
        self.submit(|core| {
            lock(&core.sync.choices).forget();
            core.touch(&[Area::Sync]);
            Ok(())
        })
    }

    /// Settles these differences: does what was chosen about each, where it is still the
    /// question that was shown. One that cannot be done is refused with why, and the
    /// others are done all the same. What is taken over changes here at once.
    pub fn settle_differences(
        &self,
        answers: Vec<DifferenceAnswer>,
    ) -> Reply<Vec<DifferenceResult>> {
        let app = self.clone();
        self.spawn(async move {
            let client = app.core().sync.client().ok_or(NO_ACCOUNT)?;
            // The files of the rides that are taken in are read first: no command waits
            // for the network.
            let (answers, rides, forgotten) = app
                .submit(move |core| {
                    let rides = rides_to_read(core, &answers)?;
                    let forgotten = lock(&core.sync.choices).forgotten;
                    Ok((answers, rides, forgotten))
                })
                .await?;
            let mut files = BTreeMap::new();
            for (id, remote) in rides {
                let platform = client.platform.clone();
                let file = ask(move || platform.original_file(&remote)).await;
                files.insert(id, file);
            }
            app.submit(move |core| Ok(settle_all(core, &client, &answers, files, forgotten)))
                .await
        })
    }
}

/// Whether these two differences are of one ride there.
fn is_listed_twice(seen: &Seen, one: &str, other: &str) -> bool {
    let ride = |id: &str| seen.rides.iter().find(|ride| ride_key(&ride.id) == id);
    ride(one)
        .zip(ride(other))
        .is_some_and(|(one, other)| is_one_ride(one, other))
}

/// Of the answers, the rides that are to be taken in: the difference, and what it is
/// called there.
fn rides_to_read(core: &Core, answers: &[DifferenceAnswer]) -> Result<Vec<(String, String)>> {
    let seen = lock(&core.sync.seen).clone();
    let shown = shown(core)?;
    let mut rides = Vec::new();
    for answer in answers {
        let is_taken = answer.action == DifferenceAction::TakeTheirs
            && answerable(&shown, &answer.id, &answer.mark, answer.action).is_ok();
        let ride = seen
            .rides
            .iter()
            .find(|ride| ride_key(&ride.id) == answer.id);
        if let Some(ride) = ride.filter(|_| is_taken) {
            rides.push((answer.id.clone(), ride.id.clone()));
        }
    }
    Ok(rides)
}

fn settle_all(
    core: &Core,
    client: &Client,
    answers: &[DifferenceAnswer],
    mut files: BTreeMap<String, Result<Vec<u8>>>,
    forgotten: u64,
) -> Vec<DifferenceResult> {
    let results: Vec<DifferenceResult> = answers
        .iter()
        .map(|answer| {
            let file = files.remove(&answer.id);
            let done = settle_one(core, client, answer, file);
            DifferenceResult {
                id: answer.id.clone(),
                refused_text: done.err().map(|error| Failure::from(&error).message),
            }
        })
        .collect();
    let mut choices = lock(&core.sync.choices);
    // Unless the list was closed meanwhile.
    if choices.forgotten == forgotten {
        choices.settled = 0;
        for (answer, result) in answers.iter().zip(&results) {
            // One that was made anew meanwhile is not what was settled here.
            let answered = (answer.mark.clone(), answer.action);
            let is_newer = choices
                .chosen
                .get(&answer.id)
                .is_some_and(|chosen| *chosen != answered);
            if !is_newer {
                choices.chosen.remove(&result.id);
            }
            match &result.refused_text {
                Some(why) if !is_newer => {
                    choices.noted.insert(result.id.clone(), why.clone());
                }
                Some(_) => {}
                None => choices.settled += 1,
            }
        }
    }
    drop(choices);
    core.touch(&[Area::Sync]);
    results
}

/// Does one answer. `file` is that of a ride that is taken in.
fn settle_one(
    core: &Core,
    client: &Client,
    answer: &DifferenceAnswer,
    file: Option<Result<Vec<u8>>>,
) -> Result<()> {
    if !core.sync.is_current(client) {
        return Err(NO_ACCOUNT);
    }
    let DifferenceAnswer { id, mark, action } = answer;
    let seen = lock(&core.sync.seen).clone();
    if id == ALL_DELETED
        || seen
            .sessions
            .iter()
            .any(|d| session_key(d.session()) == *id)
    {
        // Judged where it is noted.
        return settle_sessions(core, client, id, mark, *action);
    }
    answerable(&shown(core)?, id, mark, *action)?;
    if *action == DifferenceAction::Leave {
        return leave(core, client, id, mark);
    }
    if let Some(ride) = seen.rides.iter().find(|ride| ride_key(&ride.id) == *id) {
        // None if it was not to be answered when the files were read.
        let file = file.ok_or(CHANGED)??;
        let name = format!("{NAME} {}.fit", ride.id);
        let taken = take_in_ride(core, &file, &name, Some(NAME))?;
        if let crate::library::FileImport::Ride { ride: ours, .. } = &taken {
            client.queue.came_from_there(*ours, &ride.id)?;
        }
        return Ok(());
    }
    take_figure(core, id, mark)
}

/// Takes a figure over, as it is there.
fn take_figure(core: &Core, id: &str, mark: &str) -> Result<()> {
    let today = core.today();
    core.store.write(|writer| {
        let seen = lock(&core.sync.seen).clone();
        let checked = list(core, writer, &seen)
            .and_then(|shown| answerable(&shown, id, mark, DifferenceAction::TakeTheirs));
        if let Err(refused) = checked {
            return Ok(Err(refused));
        }
        let own = writer.profile()?.on(today);
        let values = seen.rider.map(|rider| figures(&rider, &own));
        let mut values = values.unwrap_or_default().into_iter();
        let Some(value) = values.find(|value| figure_key(value.field()) == id) else {
            return Ok(Err(SETTLED));
        };
        apply(core, writer, &figures_draft(vec![value], today))
    })?
}

fn draft(changes: Vec<Change>, reason: String) -> Draft {
    Draft {
        changes,
        reason,
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

pub(super) fn proposed(made: &Record<coach_core::model::Proposal>) -> Proposed {
    Proposed {
        id: made.id,
        status: made.data.status,
    }
}

fn figures_draft(values: Vec<ProfileValue>, from: Date) -> Draft {
    let change = |value| {
        Change::SetProfile(ProfileEntry {
            from,
            value,
            note: format!("from {NAME}"),
        })
    };
    let changes = values.into_iter().map(change).collect();
    let reason = format!("Your profile at {NAME} has other figures.");
    draft(changes, reason)
}

/// Proposes figures from there; `None` if there are none.
pub(super) fn propose_figures(
    writer: &mut Writer<'_>,
    values: Vec<ProfileValue>,
    from: Date,
) -> std::result::Result<Option<Record<coach_core::model::Proposal>>, coach_store::Error> {
    if values.is_empty() {
        return Ok(None);
    }
    put(writer, Source::Sync, figures_draft(values, from)).map(Some)
}

/// Carries a change from there out at once, as a proposal that the rider has accepted: it
/// can be undone like any other. Not while it would touch a session that is ridden.
fn apply(
    core: &Core,
    writer: &mut Writer<'_>,
    change: &Draft,
) -> std::result::Result<Result<()>, coach_store::Error> {
    let carry_out = |writer: &mut Writer<'_>| {
        let made = put(writer, Source::Sync, change.clone())?;
        writer.accept(made.id, "")
    };
    if let Some(why) = would_touch(core, writer, carry_out)? {
        return Ok(Err(AppError::NotNow(why)));
    }
    carry_out(writer)?;
    Ok(Ok(()))
}

/// What takes a session over as it is there.
fn take_over(difference: &Difference, ours: &Record<PlannedSession>) -> Option<Draft> {
    let (id, revision) = (ours.id, Some(ours.revision));
    let theirs = match difference {
        Difference::DeletedThere { .. } => {
            let change = Change::RemoveSession { id, revision };
            return Some(draft(vec![change], format!("You deleted it at {NAME}.")));
        }
        Difference::ChangedThere { theirs, .. } | Difference::ChangedBoth { theirs, .. } => theirs,
        // Nothing changes here by it.
        Difference::DeletedHere { .. } | Difference::Over { .. } | Difference::MovedBack { .. } => {
            return None;
        }
    };
    let title = theirs.title.trim();
    let is_renamed = !title.is_empty() && title != ours.data.title.trim();
    // A test has no length of its own, as `is_other_length` knows.
    let is_relong = theirs.is_other_length(&ours.data);
    let is_moved = theirs.date != ours.data.date;
    // The kind of entry there is not a thing of ours: noted, and nothing changes here.
    if !is_moved && !is_renamed && !is_relong {
        return None;
    }
    let change = if !is_renamed && !is_relong {
        Change::MoveSession {
            id,
            revision,
            to: theirs.date,
        }
    } else {
        let mut session = ours.data.clone();
        session.move_to(theirs.date);
        if is_renamed {
            session.title = title.chars().take(200).collect();
        }
        if is_relong {
            session.duration_s = theirs.duration_s;
        }
        Change::ReplaceSession {
            id,
            revision,
            session,
        }
    };
    Some(draft(vec![change], format!("It was changed at {NAME}.")))
}

/// Leaves a figure or a ride as it is. A proposal to take over that figure and nothing
/// else is answered by it.
fn leave(core: &Core, client: &Client, id: &str, mark: &str) -> Result<()> {
    core.store.write(|writer| {
        writer.leave_alone(client.queue.key(), id, mark)?;
        for proposal in writer.proposals(coach_core::model::ProposalStatus::Pending)? {
            let changes = &proposal.data.draft.changes;
            let is_it = changes.iter().all(|change| {
                matches!(change, Change::SetProfile(entry) if figure_key(entry.value.field()) == id)
            });
            if proposal.source == Source::Sync && is_it {
                writer.decline(proposal.id, "You left it as it is.")?;
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// Does an answer about one session, or about all that were deleted here. Whether it is
/// about what is asked now is judged in the write of the store that notes it, in which a
/// comparison also gives the page what it found: so a comparison ends before, and an
/// answer to what it replaced is refused, or after, and knows the answer.
///
/// What was answered is taken off the page only when that write has succeeded, so that
/// the page never says less than there is to decide by what the store holds; and only
/// that very question, so that one asked anew since stays.
fn settle_sessions(
    core: &Core,
    client: &Client,
    id: &str,
    mark: &str,
    action: DifferenceAction,
) -> Result<()> {
    let is_kept = action == DifferenceAction::KeepMine;
    let mut answered = Vec::new();
    let mut taken = Vec::new();
    let settled = core.store.write(|writer| {
        let seen = lock(&core.sync.seen).clone();
        let checked =
            list(core, writer, &seen).and_then(|shown| answerable(&shown, id, mark, action));
        if let Err(refused) = checked {
            return Ok(Err(refused));
        }
        let is_asked = |difference: &&Difference| {
            if id == ALL_DELETED {
                matches!(difference, Difference::DeletedHere { .. })
            } else {
                session_key(difference.session()) == id
            }
        };
        let mut settled = Err(SETTLED);
        for difference in seen.sessions.iter().filter(is_asked) {
            let session: Id<PlannedSession> = difference.session();
            // Without one there is nothing to take over: the steps there are left alone.
            let taking = match writer.find(session)? {
                Some(ours) if !is_kept => take_over(difference, &ours),
                _ => None,
            };
            if let Some(taking) = taking {
                if !client.queue.is_open(writer, difference)? {
                    return Ok(Err(SETTLED));
                }
                // It stays among what was found: its steps may still differ.
                if let Err(refused) = apply(core, writer, &taking)? {
                    return Ok(Err(refused));
                }
                client.queue.keep_their_kind_in(writer, difference)?;
                taken.push(difference.clone());
                return Ok(Ok(()));
            }
            let is_done = if is_kept {
                client.queue.keep_ours_in(writer, difference)?
            } else {
                client.queue.take_theirs_in(writer, difference)?
            };
            if is_done {
                settled = Ok(());
            }
            // Answered now, or before: either way it is not asked any more.
            answered.push(difference.clone());
        }
        Ok(settled)
    })?;
    {
        let mut seen = lock(&core.sync.seen);
        seen.sessions.retain(|known| !answered.contains(known));
        // What stays of it is no question of the kind of entry any more.
        for known in &mut seen.sessions {
            if taken.contains(known) {
                known.keep_their_kind();
            }
        }
    }
    if is_kept && settled.is_ok() {
        core.sync.calendar_has_changed();
    }
    settled
}
