//! Telling on which side a planned session has changed.
//!
//! When both sides agree, a hash of our content and hashes of theirs are kept
//! ([`SyncState::content_hash`](coach_core::model::SyncState)). Later each side is
//! compared with its own: the two cannot be compared with each other, because a
//! platform writes things in its own way. Theirs is two, one for day and name and one
//! for the text, to tell what can be taken over from what cannot.
//!
//! What is being sent to a known entry is kept beside that until the platform has
//! answered: if only the answer is lost, what is there is ours and no change of the
//! rider's.
//!
//! Day and name are kept with a length of its own and a kind of entry that is not a
//! workout, where theirs has them: all of that is what can be taken over. A length counts
//! only for a session without a workout or a test. What was agreed says which it was
//! ([`AS_ITS_COURSE`] before its hash of day and name), and theirs is read the same way
//! for as long as that agreement stands, also when the session here is gone.

use coach_core::model::PlannedSession;
use jiff::civil::Date;
use serde_json::json;

use crate::hash::{content_mark, hex_hash};
use crate::platform::{RemoteSession, is_as_long_as_its_course};

/// What both sides had when they last agreed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Agreed {
    pub(super) ours: String,
    head: String,
    text: String,
    /// The kind of entry there is one the rider has taken over, by a hash of it: it is no
    /// difference, and is not set back.
    kept: Option<String>,
    /// The platform refused for good to have ours there in place of what is there: a hash
    /// of the text that was to be there.
    refused: Option<String>,
    /// The rider has left the text there as it is, which is not ours: it is not replaced
    /// by the next change here without asking him again.
    is_text_theirs: bool,
    /// What may have got there since without an answer, the latest last.
    sent: Vec<Sent>,
}

/// What both sides have if a sending has arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    ours: String,
    head: String,
    text: String,
}

/// So many of them are kept: a state has room for one line.
const MOST_SENT: usize = 2;

/// Marks a text that is theirs, in what is stored.
const THEIRS: &str = "~";
/// Stands before the text that was refused.
const REFUSED: char = '!';
/// Stands before the kind of entry that is left as it is.
const KEPT: char = '^';

/// Stands before the hash of day and name of a session that is as long as its course.
const AS_ITS_COURSE: char = '=';

/// Of day and name; with a kind of entry and a length of its own only where there is one,
/// so that a workout with steps, which has neither, is told by the two alone.
fn head_of(
    date: Date,
    title: &str,
    kind: Option<String>,
    length: Option<u32>,
    is_as_long_as_course: bool,
) -> String {
    let length = length.filter(|_| !is_as_long_as_course);
    let head = if kind.is_none() && length.is_none() {
        json!([date, title])
    } else {
        json!([date, title, kind, length])
    };
    let mut hash = shortened(content_mark(&head));
    if is_as_long_as_course {
        hash.insert(0, AS_ITS_COURSE);
    }
    hash
}

fn kind_mark(category: &str) -> String {
    let mut mark = short(category.as_bytes());
    mark.truncate(8);
    mark
}

impl Agreed {
    pub(super) fn new(ours: &PlannedSession, theirs: &RemoteSession) -> Self {
        Self {
            ours: hash_of(ours),
            ..Self::of_theirs(theirs, ours).keeping_their_kind(theirs)
        }
    }

    /// Only theirs is known of an entry for this session; ours is still to be sent.
    pub(super) fn of_theirs(theirs: &RemoteSession, ours: &PlannedSession) -> Self {
        Self::read(theirs, is_as_long_as_its_course(ours))
    }

    /// Theirs of an entry of which nothing is known here any more.
    pub(super) fn of_unknown(theirs: &RemoteSession) -> Self {
        Self::read(theirs, false)
    }

    /// What is there, read as it was when this was agreed: to hold the one against the
    /// other.
    pub(super) fn reading(&self, theirs: &RemoteSession) -> Self {
        Self::read(theirs, self.head.starts_with(AS_ITS_COURSE))
    }

    fn read(theirs: &RemoteSession, is_as_long_as_course: bool) -> Self {
        let kind = theirs.category.as_deref().map(kind_mark);
        let length = theirs.duration_s;
        Self {
            ours: "unsent".to_owned(),
            head: head_of(
                theirs.date,
                &theirs.title,
                kind,
                length,
                is_as_long_as_course,
            ),
            text: short(theirs.description.trim().as_bytes()),
            kept: None,
            refused: None,
            is_text_theirs: false,
            sent: Vec::new(),
        }
    }

    /// The same after the platform refused to have ours, with this text, there instead.
    pub(super) fn refusing(self, ours: String, text: &str) -> Self {
        Self {
            refused: Some(short(text.trim().as_bytes())),
            ..self.with_ours(ours)
        }
    }

    /// Of ours with this hash, if replacing what is there with it was refused: whether the
    /// text there is another than was to be.
    pub(super) fn refused_text(&self, ours: &str, now: &Self) -> Option<bool> {
        let refused = self.refused.as_ref().filter(|_| self.ours == ours)?;
        Some(*refused != now.text)
    }

    /// The same, after theirs was taken over of a replacement that was refused, which made
    /// ours this: the text there is not replaced, and is asked about if it is another.
    pub(super) fn having_taken(&self, theirs: &RemoteSession, ours: String) -> Self {
        let now = self.reading(theirs);
        Self {
            ours,
            head: now.head,
            text: self.refused.clone().unwrap_or(now.text),
            refused: None,
            is_text_theirs: false,
            sent: Vec::new(),
            ..self.clone()
        }
    }

    /// The same, with the kind of entry there taken over.
    pub(super) fn keeping_their_kind(self, theirs: &RemoteSession) -> Self {
        Self {
            kept: theirs.category.as_deref().map(kind_mark),
            ..self
        }
    }

    /// Whether this is the kind of entry that was taken over.
    pub(super) fn is_kept_kind(&self, category: Option<&str>) -> bool {
        category.is_some_and(|category| self.kept == Some(kind_mark(category)))
    }

    /// Whether the kind of entry there is left as it is.
    pub(super) fn keeps_kind(&self) -> bool {
        self.kept.is_some()
    }

    /// What there will be once ours is sent, with this text.
    pub(super) fn to_be_sent(ours: &PlannedSession, text: &str) -> Self {
        Self::sent_as(ours, text, None)
    }

    /// The same for an entry whose kind is left as it is.
    fn sent_as(ours: &PlannedSession, text: &str, kept: Option<String>) -> Self {
        let is_course = is_as_long_as_its_course(ours);
        let head = head_of(
            ours.date,
            &ours.title,
            kept.clone(),
            ours.duration_s,
            is_course,
        );
        Self {
            ours: hash_of(ours),
            head,
            text: short(text.trim().as_bytes()),
            kept,
            refused: None,
            is_text_theirs: false,
            sent: Vec::new(),
        }
    }

    /// The same while ours is under way with this text.
    pub(super) fn sending(mut self, ours: &PlannedSession, text: &str) -> Self {
        let Self {
            ours, head, text, ..
        } = Self::sent_as(ours, text, self.kept.clone());
        let sent = Sent { ours, head, text };
        self.sent.retain(|earlier| *earlier != sent);
        self.sent.push(sent);
        let over = self.sent.len().saturating_sub(MOST_SENT);
        self.sent.drain(..over);
        self
    }

    /// What both sides had, seeing what is there now: if that is what was sent without an
    /// answer, it has arrived.
    pub(super) fn seeing(&self, theirs: &RemoteSession) -> Self {
        // Each is read as it would have been agreed on.
        let is_there = |head: &str, text: &str| {
            let now = Self::read(theirs, head.starts_with(AS_ITS_COURSE));
            head == now.head && text == now.text
        };
        let arrived = self.sent.iter().rev();
        let arrived = arrived
            .filter(|_| !is_there(&self.head, &self.text))
            .find(|sent| is_there(&sent.head, &sent.text));
        match arrived {
            Some(sent) => Self {
                ours: sent.ours.clone(),
                head: sent.head.clone(),
                text: sent.text.clone(),
                kept: self.kept.clone(),
                refused: None,
                is_text_theirs: false,
                sent: Vec::new(),
            },
            None => self.clone(),
        }
    }

    /// Whether there is nothing to send of ours with this hash.
    pub(super) fn is_current(&self, ours: &str) -> bool {
        self.ours == ours && self.sent.iter().all(|sent| sent.ours == ours)
    }

    /// The same with the day and the name of theirs, whose text is not agreed on.
    pub(super) fn with_head_of(self, theirs: &RemoteSession, ours: &PlannedSession) -> Self {
        let Self { head, .. } = Self::of_theirs(theirs, ours);
        Self {
            head,
            sent: Vec::new(),
            ..self.keeping_their_kind(theirs)
        }
    }

    /// The same, with the text there left to the rider.
    pub(super) fn with_text_theirs(self) -> Self {
        Self {
            is_text_theirs: true,
            ..self
        }
    }

    /// The same with this hash of ours.
    pub(super) fn with_ours(self, ours: String) -> Self {
        Self {
            ours,
            refused: None,
            sent: Vec::new(),
            ..self
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(str::to_owned);
        let (ours, head, text) = (parts.next()?, parts.next()?, parts.next()?);
        let hash = text.strip_prefix(THEIRS);
        let (head, kept) = match head.split_once(KEPT) {
            Some((head, kept)) => (head.to_owned(), Some(kept.to_owned())),
            None => (head, None),
        };
        let (ours, refused) = match ours.split_once(REFUSED) {
            Some((ours, text)) => (ours.to_owned(), Some(text.to_owned())),
            None => (ours, None),
        };
        let mut agreed = Self {
            ours,
            head,
            kept,
            refused,
            is_text_theirs: hash.is_some(),
            text: hash.map_or_else(|| text.clone(), str::to_owned),
            sent: Vec::new(),
        };
        while let Some(ours) = parts.next() {
            let (head, text) = (parts.next()?, parts.next()?);
            agreed.sent.push(Sent { ours, head, text });
        }
        Some(agreed)
    }

    /// Whether theirs is no longer what it was.
    pub(super) fn is_changed_there(&self, now: &Self) -> bool {
        self.is_head_changed(now) || self.is_text_changed(now)
    }

    /// Whether it has another day or name there.
    pub(super) fn is_head_changed(&self, now: &Self) -> bool {
        self.head != now.head
    }

    pub(super) fn is_text_changed(&self, now: &Self) -> bool {
        self.text != now.text
    }

    /// Whether the rider has left the text there as it is.
    pub(super) fn is_text_theirs(&self) -> bool {
        self.is_text_theirs
    }
}

impl std::fmt::Display for Agreed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mark = if self.is_text_theirs { THEIRS } else { "" };
        write!(f, "{}", self.ours)?;
        if let Some(refused) = &self.refused {
            write!(f, "{REFUSED}{refused}")?;
        }
        write!(f, ".{}", self.head)?;
        if let Some(kept) = &self.kept {
            write!(f, "{KEPT}{kept}")?;
        }
        write!(f, ".{mark}{}", self.text)?;
        for sent in &self.sent {
            write!(f, ".{}.{}.{}", sent.ours, sent.head, sent.text)?;
        }
        Ok(())
    }
}

/// A hash of what a platform is told of a session. What became of it, and which plan
/// it belongs to, is not.
pub(super) fn hash_of(session: &PlannedSession) -> String {
    shortened(content_mark(&json!([
        session.date,
        session.title,
        session.notes,
        session.duration_s,
        session.workout.as_ref().map(|planned| &planned.workout),
    ])))
}

fn short(bytes: &[u8]) -> String {
    shortened(hex_hash(bytes))
}

fn shortened(mut hash: String) -> String {
    hash.truncate(16);
    hash
}

#[cfg(test)]
mod tests {
    use coach_core::model::PlannedWorkout;
    use coach_core::workout::Workout;
    use jiff::civil::{Time, date};

    use super::*;

    fn there(has_steps: bool, duration_s: Option<u32>) -> RemoteSession {
        RemoteSession {
            id: "1".to_owned(),
            external_id: None,
            date: date(2027, 2, 10),
            starts_at: Time::midnight(),
            title: "Sweet spot".to_owned(),
            description: "text".to_owned(),
            category: None,
            has_steps,
            duration_s,
            is_kind_kept: false,
            is_replacement_refused: false,
        }
    }

    /// However an agreement about a session with a workout came about, an answer that says a
    /// length and no steps and a reading that has the steps are the same to it.
    #[test]
    fn the_length_of_what_has_a_workout_is_part_of_no_agreement() {
        let mut ours = PlannedSession::new(date(2027, 2, 10), "Sweet spot");
        ours.workout = Some(PlannedWorkout::from(Workout::new("w")));
        let (lean, read) = (there(false, Some(600)), there(true, None));
        let answered = Agreed::new(&ours, &lean);
        let agreements = [
            answered.clone(),
            Agreed::of_theirs(&lean, &ours),
            answered.clone().with_head_of(&lean, &ours),
            answered.clone().having_taken(&lean, hash_of(&ours)),
            Agreed::to_be_sent(&ours, "text"),
        ];
        for agreed in agreements {
            let kept = Agreed::parse(&agreed.to_string()).unwrap_or_else(|| agreed.clone());
            assert_eq!(kept, agreed);
            for theirs in [&lean, &read] {
                assert!(!kept.is_head_changed(&kept.reading(theirs)), "{kept}");
            }
        }
    }

    #[test]
    fn the_length_of_what_has_none_is_part_of_it() {
        let mut ours = PlannedSession::new(date(2027, 2, 10), "Sweet spot");
        ours.duration_s = Some(600);
        let agreed = Agreed::new(&ours, &there(false, Some(600)));
        let longer = agreed.reading(&there(false, Some(900)));
        assert!(agreed.is_head_changed(&longer));
    }

    /// What is stored of an agreement is compared with what a later version of the app makes
    /// of the same session. If this fails, every session that was sent before counts as
    /// changed here, and is sent again or asked about.
    #[test]
    fn what_was_agreed_is_recognised_by_every_later_version() {
        let workout = r#"{"name": "Sweet spot", "description": "Steady.", "tags": ["indoor"],
            "steps": [
                {"duration_s": 600, "cue": "Warm up",
                 "target": {"type": "ramp", "from": 45, "to": 72.5, "unit": "percent_ftp"}},
                {"repeat": 3, "steps": [
                    {"duration_s": 300.5, "cadence_rpm": {"low": 85, "high": 95},
                     "target": {"type": "steady", "value": 171, "unit": "watts"}},
                    {"duration_s": 120, "target": {"type": "free_ride"}}]}]}"#;
        let mut ours = PlannedSession::new(date(2027, 2, 10), "Sweet spot");
        ours.notes = "Indoors.".to_owned();
        let agreed = Agreed::new(&ours, &there(false, Some(600))).to_string();
        assert_eq!(agreed, "ec6e128c3693e165.9d67b2e3693f923e.982d9e3eb996f559");
        let workout = Workout::from_json(workout).unwrap_or_else(|e| unreachable!("{e}"));
        ours.workout = Some(PlannedWorkout::from(workout));
        let agreed = Agreed::new(&ours, &there(true, None)).to_string();
        assert_eq!(
            agreed,
            "399b164b8888267b.=27b9e052c03c27b6.982d9e3eb996f559"
        );
    }
}
