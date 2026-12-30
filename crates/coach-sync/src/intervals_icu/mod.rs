//! intervals.icu.
//!
//! Facts and their state: reading (rider, fitness, activities, calendar) was
//! checked against a real account. Of what writes, **creating, changing and deleting one
//! calendar entry was seen on the real service** (2026-12-24, `tests/real_service`): it is
//! taken without a `uid` (the service gives it one of its own), `external_id` comes back,
//! and a change that leaves the type out keeps it. Seen only for an entry at midnight of the
//! type "Ride", as the app makes them. **Everything else that writes follows the published
//! specification (`https://intervals.icu/api/v1/docs`) and was only tried against a server
//! of our own**: uploading rides, and what becomes of a time of day set there.
//!
//! **Unverified on the real service** as well: setting what the rider says of an
//! activity (`PUT /activity/{id}` with `feel`, `icu_rpe` and `description`), and above
//! all that such a change with only some fields leaves the others as they are. Only the
//! fields that are meant are sent.
//!
//! How each thing is sent:
//!
//! - **A ride**: the FIT file. The server knows a file again by its hash, so sending
//!   it twice makes one ride.
//! - **What the rider says of a ride**: `feel`, `icu_rpe` and `description` of the
//!   activity, each only if it is to be set. The activity is read first: see the queue.
//!   Here a 403 is about that one activity (one that came through another platform, say),
//!   not about the key.
//! - **A planned session**: an entry of the calendar. Its workout goes as text in the
//!   description, from which the server builds the steps. An entry that is known is
//!   changed in place; one that may be there from an attempt without an answer is
//!   looked for first, by our name for it (`external_id`); otherwise it is created. The
//!   server's own ways to keep an entry from being there twice (`uid`, `upsertOnUid`) are
//!   not relied on. The time of day and the type of an entry that is there are the
//!   rider's, and are kept.
//! - **What the text cannot hold**: a cue with digits or symbols would be read as part
//!   of the step, so it is left out there and stays in the app. Notes of a session
//!   with a workout are not sent, for the same reason. Lines of other notes that
//!   would read as a step are given a harmless first character.

mod wire;

use std::fmt;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use coach_core::model::PlannedSession;
use coach_core::workout::intervals_icu::{TextError, to_text};
use coach_core::workout::{Node, Workout};
use jiff::civil::Date;

use crate::http::{Http, Method, Payload, to_json};
use crate::platform::{
    ActivitySource, AnnotationTarget, Annotations, FitnessDay, PlatformError, Pushed,
    RemoteActivity, RemoteRider, RemoteSession, RideUpload, RiderSource, SentRide, SessionRef,
    SessionSource, SessionUpload, SyncTarget,
};

/// The name under which its sync states are stored.
pub const NAME: &str = "intervals.icu";
const SERVER: &str = "https://intervals.icu";

/// The page of a ride there, for the rider's browser. `id` is what the platform calls
/// the ride; `None` if it can be no such thing.
#[must_use]
pub fn activity_page(id: &str) -> Option<String> {
    let id = checked(id).ok()?;
    Some(format!("{SERVER}/activities/{id}"))
}

/// Days between which every entry of a calendar lies.
const ALWAYS: (&str, &str) = ("2000-01-01", "2100-01-01");

/// Who to be.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    athlete_id: String,
    api_key: String,
}

/// The identifier or key cannot be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the athlete id or API key is empty or has characters it cannot have")]
pub struct InvalidAccount;

impl Account {
    /// An athlete's id ("i123456") and API key, both from the settings page of
    /// intervals.icu.
    ///
    /// # Errors
    /// [`InvalidAccount`].
    pub fn new(athlete_id: &str, api_key: &str) -> Result<Self, InvalidAccount> {
        let (athlete_id, api_key) = (athlete_id.trim(), api_key.trim());
        let is_word =
            |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
        let is_key = !api_key.is_empty() && api_key.bytes().all(|b| b.is_ascii_graphic());
        if !is_word(athlete_id) || !is_key {
            return Err(InvalidAccount);
        }
        Ok(Self {
            athlete_id: athlete_id.to_owned(),
            api_key: api_key.to_owned(),
        })
    }
}

impl fmt::Debug for Account {
    /// Without the key: this ends up in logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account").finish_non_exhaustive()
    }
}

/// A client for one account. Cheap to clone.
#[derive(Clone)]
pub struct IntervalsIcu {
    http: Http,
    /// Whose account it is.
    athlete_id: String,
    /// His part of every address.
    athlete: String,
}

impl fmt::Debug for IntervalsIcu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IntervalsIcu").finish_non_exhaustive()
    }
}

impl IntervalsIcu {
    /// A client for `account`. Nothing is sent yet.
    #[must_use]
    pub fn new(account: &Account) -> Self {
        Self::at(SERVER, account)
    }

    /// As [`new`](Self::new), with another server. Without encryption only
    /// `http://127.0.0.1:port` is accepted.
    #[must_use]
    pub fn at(server: &str, account: &Account) -> Self {
        let login = BASE64_STANDARD.encode(format!("API_KEY:{}", account.api_key));
        Self {
            http: Http::new(&format!("{server}/api/v1"), format!("Basic {login}")),
            athlete: format!("/athlete/{}", account.athlete_id),
            athlete_id: account.athlete_id.clone(),
        }
    }

    fn path(&self, rest: &str) -> String {
        format!("{}{rest}", self.athlete)
    }

    /// The entry the app made under this identifier, wherever it is by now.
    fn find(&self, external_id: &str) -> Result<Option<String>, PlatformError> {
        let events: Vec<wire::Event> = self.http.get(
            &self.path("/events"),
            &[
                ("oldest", ALWAYS.0),
                ("newest", ALWAYS.1),
                ("category", "WORKOUT"),
            ],
        )?;
        let event = events.into_iter().find(|event| event.is(external_id));
        Ok(event.map(|event| RemoteSession::from(event).id))
    }

    fn write_session(
        &self,
        method: Method,
        path: &str,
        event: &wire::NewEvent<'_>,
    ) -> Result<RemoteSession, PlatformError> {
        let payload = Payload::Json(to_json(event));
        let event: wire::Event = self.http.send(method, path, &[], &payload)?.json()?;
        Ok(event.into())
    }
}

/// An identifier from an answer, before it becomes part of an address.
fn checked(id: &str) -> Result<&str, PlatformError> {
    let is_plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    is_plain
        .then_some(id)
        .ok_or_else(|| PlatformError::NotUnderstood("an identifier is not one".to_owned()))
}

impl SyncTarget for IntervalsIcu {
    fn name(&self) -> &'static str {
        NAME
    }

    fn account(&self) -> Option<&str> {
        Some(&self.athlete_id)
    }

    fn text_of(&self, session: &PlannedSession) -> Result<String, PlatformError> {
        description(session)
    }

    fn session_source(&self) -> Option<&dyn SessionSource> {
        Some(self)
    }

    fn activity_source(&self) -> Option<&dyn ActivitySource> {
        Some(self)
    }

    fn annotation_target(&self) -> Option<&dyn AnnotationTarget> {
        Some(self)
    }

    fn push_ride(&self, ride: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        let mut query = vec![("name", ride.name), ("external_id", ride.external_id)];
        if !ride.description.is_empty() {
            query.push(("description", ride.description));
        }
        query.extend(ride.session.map(|session| ("paired_event_id", session)));
        let answer = self.http.send(
            Method::Post,
            &self.path("/activities"),
            &query,
            &Payload::File {
                name: &format!("{}.fit", ride.external_id),
                bytes: ride.file,
            },
        )?;
        // 201 if it is new, 200 if the file was there.
        let was_known = answer.status == 200;
        Ok(Pushed::Arrived(SentRide {
            id: answer.json::<wire::Uploaded>()?.into_id(),
            was_known,
        }))
    }

    fn upsert_session(&self, upload: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        let session = upload.session;
        let new = wire::NewEvent {
            category: Some(wire::WORKOUT),
            sport: Some(wire::SPORT),
            start_date_local: session.date.at(0, 0, 0, 0).to_string(),
            name: &session.title,
            description: description(session)?,
            external_id: upload.external_id,
            moving_time: session.duration_s.map(Some),
        };
        if let Some(id) = upload.id {
            let path = self.path(&format!("/events/{}", checked(id)?));
            let at = session
                .date
                .to_datetime(upload.starts_at.unwrap_or_default());
            let changed = wire::NewEvent {
                sport: None,
                category: new.category.filter(|_| !upload.keeps_category),
                start_date_local: at.to_string(),
                moving_time: new
                    .moving_time
                    .or_else(|| upload.clears_duration.then_some(None)),
                ..new.clone()
            };
            match self.write_session(Method::Put, &path, &changed) {
                // Deleted there: it is wanted, so it is made anew.
                Err(PlatformError::NotFound) => {}
                result => return result,
            }
        }
        self.write_session(Method::Post, &self.path("/events"), &new)
    }

    fn delete_session(&self, session: &SessionRef<'_>) -> Result<(), PlatformError> {
        let found = match session.id {
            Some(id) => Some(id.to_owned()),
            None => self.find(session.external_id)?,
        };
        let Some(id) = found else {
            return Ok(());
        };
        let path = self.path(&format!("/events/{}", checked(&id)?));
        match self
            .http
            .send(Method::Delete, &path, &[], &Payload::Nothing)
        {
            Ok(_) | Err(PlatformError::NotFound) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// The text of an entry: the workout, or else the notes.
fn description(session: &PlannedSession) -> Result<String, PlatformError> {
    let Some(planned) = &session.workout else {
        return Ok(harmless(&session.notes));
    };
    let mut workout = planned.workout.clone();
    loop {
        match to_text(&workout) {
            Ok(text) => return Ok(text),
            // One less with every turn.
            Err(TextError::AmbiguousCue { cue, .. }) => remove_cue(&mut workout, &cue),
            Err(error) => {
                return Err(PlatformError::Refused(format!(
                    "the workout cannot be written for intervals.icu: {error}"
                )));
            }
        }
    }
}

fn remove_cue(workout: &mut Workout, cue: &str) {
    fn walk(nodes: &mut [Node], cue: &str) {
        for node in nodes {
            match node {
                Node::Step(step) if step.cue.as_deref() == Some(cue) => step.cue = None,
                Node::Step(_) => {}
                Node::Repeat(repeat) => walk(&mut repeat.steps, cue),
            }
        }
    }
    walk(&mut workout.steps, cue);
}

/// Notes in which no line begins as a step does or is the head of a repeat.
fn harmless(notes: &str) -> String {
    let line = |line: &str| {
        let is_step = line.trim_start().starts_with('-');
        let is_repeat = line.split_whitespace().next_back().is_some_and(|word| {
            let count = word.strip_suffix(['x', 'X']).unwrap_or_default();
            !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit())
        });
        if is_step {
            line.replacen('-', "•", 1)
        } else if is_repeat {
            format!("{line}.")
        } else {
            line.to_owned()
        }
    };
    notes.lines().map(line).collect::<Vec<_>>().join("\n")
}

impl SessionSource for IntervalsIcu {
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        let events: Vec<wire::Event> = self.http.get(
            &self.path("/events"),
            &[
                ("oldest", &first.to_string()),
                ("newest", &last.to_string()),
                ("category", "WORKOUT"),
            ],
        )?;
        Ok(events.into_iter().map(RemoteSession::from).collect())
    }

    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
        let path = self.path(&format!("/events/{}", checked(id)?));
        match self.http.get::<wire::Event>(&path, &[]) {
            Ok(event) => Ok(Some(event.into())),
            Err(PlatformError::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

impl ActivitySource for IntervalsIcu {
    fn activities(&self, first: Date, last: Date) -> Result<Vec<RemoteActivity>, PlatformError> {
        let activities: Vec<wire::Activity> = self.http.get(
            &self.path("/activities"),
            &[
                ("oldest", &first.to_string()),
                // A bare date is its first moment.
                ("newest", &format!("{last}T23:59:59")),
            ],
        )?;
        Ok(activities.into_iter().map(RemoteActivity::from).collect())
    }

    fn original_file(&self, id: &str) -> Result<Vec<u8>, PlatformError> {
        let path = format!("/activity/{}/file", checked(id)?);
        let answer = self.http.send(Method::Get, &path, &[], &Payload::Nothing)?;
        Ok(answer.into_body())
    }
}

impl AnnotationTarget for IntervalsIcu {
    fn annotations(&self, id: &str) -> Result<Annotations, PlatformError> {
        let path = format!("/activity/{}", checked(id)?);
        let answer = self
            .http
            .send_about_one(Method::Get, &path, &Payload::Nothing)?;
        answer
            .json::<wire::Said>()?
            .into_annotations()
            .ok_or_else(|| {
                PlatformError::Refused("what it has of this ride cannot be read".to_owned())
            })
    }

    fn annotate(&self, id: &str, annotations: &Annotations) -> Result<(), PlatformError> {
        let path = format!("/activity/{}", checked(id)?);
        let said = wire::NewSaid {
            feel: annotations.feel,
            icu_rpe: annotations.exertion,
            description: annotations.description.as_deref(),
        };
        let payload = Payload::Json(to_json(&said));
        self.http.send_about_one(Method::Put, &path, &payload)?;
        Ok(())
    }
}

impl RiderSource for IntervalsIcu {
    fn rider(&self) -> Result<RemoteRider, PlatformError> {
        Ok(self.http.get::<wire::Athlete>(&self.athlete, &[])?.into())
    }

    fn fitness(&self, first: Date, last: Date) -> Result<Vec<FitnessDay>, PlatformError> {
        let days: Vec<wire::Wellness> = self.http.get(
            &self.path("/wellness"),
            &[
                ("oldest", &first.to_string()),
                ("newest", &last.to_string()),
            ],
        )?;
        Ok(days
            .into_iter()
            .filter_map(wire::Wellness::into_day)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use coach_core::workout::{Step, Target};
    use jiff::civil::date;

    use super::*;

    #[test]
    fn an_account_does_not_show_its_key() {
        let account = Account::new("i1", "secret-key");
        assert!(account.as_ref().is_ok_and(|account| {
            let client = IntervalsIcu::new(account);
            !format!("{account:?}{client:?}").contains("secret")
        }));
        for (athlete, key) in [("", "k"), ("i1", ""), ("i1/../i2", "k"), ("i1", "a\nb")] {
            assert_eq!(Account::new(athlete, key), Err(InvalidAccount));
        }
    }

    #[test]
    fn a_cue_that_would_be_misread_stays_at_home() -> Result<(), PlatformError> {
        let step =
            |cue: &str| Step::new(Duration::from_secs(60), Target::percent(50.0)).with_cue(cue);
        let workout = Workout::new("w")
            .step(step("Easy"))
            .repeat(2, &[step("Block 2 of 3"), step("50% now")]);
        let session = PlannedSession::with_workout(date(2026, 12, 26), workout);
        assert_eq!(
            description(&session)?,
            "- Easy 1m 50%\n\n2x\n- 1m 50%\n- 1m 50%\n"
        );
        Ok(())
    }

    #[test]
    fn notes_do_not_turn_into_steps() {
        assert_eq!(
            harmless("Bring:\n- 2 gels\n -1 bottle\nMain set 3x\nx\nRelax"),
            "Bring:\n• 2 gels\n •1 bottle\nMain set 3x.\nx\nRelax"
        );
    }
}
