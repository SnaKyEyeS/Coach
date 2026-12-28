//! What the store must know of each type to keep it.

use coach_core::model::{
    Bike, Conversation, CourseInfo, Device, EntityLink, Id, LibraryWorkout, LogEntry, Message,
    Plan, PlanSession, PlannedSession, ProfileEntry, Proposal, Record, Ride, SessionStatus,
    Standing, SyncState,
};
use coach_core::problem::{Report, Validate};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Area, Error, Reader, Writer, stored};

/// A type that is stored, each value in a [`Record`].
pub trait Entity: Validate + Serialize + DeserializeOwned + Clone + PartialEq {
    /// Its table.
    const TABLE: &'static str;
    /// What it is called in a message.
    const NAME: &'static str;
    /// Whether one that is stored is checked as it is read, and left out if it does not
    /// hold: for those whose figures are counted with.
    const IS_CHECKED_AS_READ: bool = false;
    /// The area it belongs to.
    const AREA: Area;

    /// What no two of them share, if there is such a thing.
    fn key(&self) -> Option<String> {
        None
    }

    /// What to tell the rider of one that cannot be read, of which only its key and its
    /// content as text are there. Unless it says something else, it stays in the data.
    fn unreadable(key: Option<&str>, data: &str) -> String {
        stored::describe(Self::NAME, key, data)
    }

    /// The other things it names, with the place where it does. They must exist
    /// when they are first named; most may go later (see the schema).
    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        Vec::new()
    }

    /// What has to hold of it together with other things that are stored.
    ///
    /// # Errors
    /// [`Error`].
    fn check_against(
        &self,
        _id: Id<Self>,
        _reader: &Reader<'_>,
        _report: &mut Report,
    ) -> Result<(), Error> {
        Ok(())
    }

    /// Puts right what saving `record` means for others of its kind.
    ///
    /// # Errors
    /// [`Error`].
    fn settle(_record: &Record<Self>, _writer: &mut Writer<'_>) -> Result<(), Error> {
        Ok(())
    }

    /// Lets go of whatever holds on to it, before it is deleted.
    ///
    /// # Errors
    /// [`Error`].
    fn release(_id: Id<Self>, _writer: &mut Writer<'_>) -> Result<(), Error> {
        Ok(())
    }
}

/// A type that may be created, changed and deleted freely, by
/// [`Writer::insert`], [`Writer::update`] and [`Writer::delete`]. Rides and
/// proposals may not: a ride's numbers come from its journal, and a proposal is
/// decided on, not edited.
pub trait Editable: Entity {
    /// What of it is not to be written by hand: it is another part of the store's to say.
    /// `old` is what is there; none for something new.
    fn allows(_old: Option<&Self>, _new: &Self, _report: &mut Report) {}

    /// A change of something that is there that is refused altogether, and why.
    fn forbids(_old: &Self, _new: &Self) -> Option<Error> {
        None
    }
}

impl Editable for ProfileEntry {}
impl Editable for Bike {}
impl Editable for Device {}
impl Editable for LibraryWorkout {}
impl Editable for Plan {
    fn allows(old: Option<&Self>, new: &Self, report: &mut Report) {
        let standing = old.map_or(Standing::NotFollowed, |old| old.standing);
        report.ensure(
            new.standing == standing,
            "standing",
            "is changed by following and stopping",
        );
    }
}
impl Editable for PlannedSession {
    /// What was done keeps its day.
    fn forbids(old: &Self, new: &Self) -> Option<Error> {
        let is_done = |session: &Self| session.status == SessionStatus::Done;
        (is_done(old) && is_done(new) && new.date != old.date).then_some(Error::DoneStays)
    }

    fn allows(old: Option<&Self>, new: &Self, report: &mut Report) {
        report.ensure(
            new.slot == old.and_then(|old| old.slot),
            "slot",
            "is given by following",
        );
    }
}
impl Editable for CourseInfo {}
impl Editable for LogEntry {}
impl Editable for Conversation {}
impl Editable for Message {}
impl Editable for SyncState {}

impl Entity for ProfileEntry {
    const TABLE: &'static str = "profile_entry";
    const NAME: &'static str = "profile value";
    const AREA: Area = Area::Profile;

    fn key(&self) -> Option<String> {
        Some(format!("{} from {}", self.value.field().name(), self.from))
    }
}

impl Entity for Bike {
    const TABLE: &'static str = "bike";
    const NAME: &'static str = "bike";
    const AREA: Area = Area::Bikes;

    /// The new default bike is the only one.
    fn settle(record: &Record<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        if !record.data.is_default {
            return Ok(());
        }
        for other in writer.all::<Self>()? {
            if other.id != record.id && other.data.is_default {
                let bike = Self {
                    is_default: false,
                    ..other.data
                };
                writer.replace(other.id, bike, None)?;
            }
        }
        Ok(())
    }
}

impl Entity for Device {
    const TABLE: &'static str = "device";
    const NAME: &'static str = "device";
    const AREA: Area = Area::Devices;

    fn key(&self) -> Option<String> {
        Some(self.address.clone())
    }

    /// Whoever gets a role takes it from the one who had it.
    fn settle(record: &Record<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        for other in writer.all::<Self>()? {
            let mut device = other.data;
            let had = device.roles.len();
            device
                .roles
                .retain(|role| !record.data.roles.contains(role));
            if other.id != record.id && device.roles.len() != had {
                writer.replace(other.id, device, None)?;
            }
        }
        Ok(())
    }
}

impl Entity for LibraryWorkout {
    const TABLE: &'static str = "workout";
    const NAME: &'static str = "workout";
    const AREA: Area = Area::Library;

    fn key(&self) -> Option<String> {
        let code = self.code.as_deref()?.to_ascii_uppercase();
        Some(match self.plan {
            Some(plan) => format!("{code} of plan {plan}"),
            None => code,
        })
    }

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        self.plan
            .map(|plan| ("plan", EntityLink::Plan(plan)))
            .into_iter()
            .collect()
    }
}

impl Entity for Plan {
    const TABLE: &'static str = "plan";
    const NAME: &'static str = "plan";
    const AREA: Area = Area::Calendar;
    const IS_CHECKED_AS_READ: bool = true;

    /// It is not made shorter than its sessions reach.
    fn check_against(
        &self,
        id: Id<Self>,
        reader: &Reader<'_>,
        report: &mut Report,
    ) -> Result<(), Error> {
        let last = reader.plan_sessions_of(id)?;
        let last = last.iter().map(|session| session.data.week).max();
        report.ensure(
            last.is_none_or(|week| week <= self.weeks),
            "weeks",
            format!(
                "must reach week {}, which has a session",
                last.unwrap_or_default()
            ),
        );
        Ok(())
    }

    fn release(id: Id<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        writer.release_plan(id)
    }
}

/// Written by `following.rs` alone, which keeps the calendar with it: so it is not
/// [`Editable`].
impl Entity for PlanSession {
    const TABLE: &'static str = "plan_session";
    const NAME: &'static str = "plan session";
    const AREA: Area = Area::Calendar;
    const IS_CHECKED_AS_READ: bool = true;

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        let origin = self.workout.as_ref().and_then(|workout| workout.origin);
        [
            Some(("plan", EntityLink::Plan(self.plan))),
            origin.map(|origin| ("workout.origin", EntityLink::Workout(origin.id))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn check_against(
        &self,
        _id: Id<Self>,
        reader: &Reader<'_>,
        report: &mut Report,
    ) -> Result<(), Error> {
        // A plan that is not there is told by the link.
        if let Some(plan) = reader.find(self.plan)? {
            report.ensure(
                self.week <= plan.data.weeks,
                "week",
                format!("is after the plan's {} weeks", plan.data.weeks),
            );
        }
        Ok(())
    }

    fn release(id: Id<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        writer.release_plan_session(id)
    }
}

impl Entity for PlannedSession {
    const TABLE: &'static str = "planned_session";
    const NAME: &'static str = "planned session";
    const AREA: Area = Area::Calendar;

    /// A ride fulfils one session.
    fn key(&self) -> Option<String> {
        self.ride.map(|ride| format!("ride {ride}"))
    }

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        let origin = self.workout.as_ref().and_then(|workout| workout.origin);
        [
            self.plan.map(|plan| ("plan", EntityLink::Plan(plan))),
            self.slot
                .map(|slot| ("slot", EntityLink::PlanSession(slot))),
            self.ride.map(|ride| ("ride", EntityLink::Ride(ride))),
            origin.map(|origin| ("workout.origin", EntityLink::Workout(origin.id))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn check_against(
        &self,
        _id: Id<Self>,
        reader: &Reader<'_>,
        report: &mut Report,
    ) -> Result<(), Error> {
        if let Some(slot) = self.slot
            && let Some(slot) = reader.find(slot)?
        {
            report.ensure(
                self.plan == Some(slot.data.plan),
                "slot",
                "is of another plan",
            );
        }
        Ok(())
    }
}

impl Entity for Ride {
    const TABLE: &'static str = "ride";
    const NAME: &'static str = "ride";
    const AREA: Area = Area::Rides;

    fn key(&self) -> Option<String> {
        Some(self.directory.clone())
    }

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        self.annotations
            .course
            .map(|course| ("annotations.course", EntityLink::Course(course)))
            .into_iter()
            .collect()
    }

    fn release(id: Id<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        writer.release_ride(id)
    }
}

impl Entity for CourseInfo {
    const TABLE: &'static str = "course";
    const NAME: &'static str = "course";
    const AREA: Area = Area::Courses;

    fn key(&self) -> Option<String> {
        Some(self.file.clone())
    }
}

impl Entity for Proposal {
    const TABLE: &'static str = "proposal";
    const NAME: &'static str = "proposal";
    const AREA: Area = Area::Proposals;
}

impl Entity for LogEntry {
    const TABLE: &'static str = "log_entry";
    const NAME: &'static str = "log entry";
    const AREA: Area = Area::CoachingLog;

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        self.links.iter().map(|link| ("links", *link)).collect()
    }
}

impl Entity for Conversation {
    const TABLE: &'static str = "conversation";
    const NAME: &'static str = "conversation";
    const AREA: Area = Area::Chat;

    fn release(id: Id<Self>, writer: &mut Writer<'_>) -> Result<(), Error> {
        writer.release_conversation(id)
    }
}

impl Entity for Message {
    const TABLE: &'static str = "message";
    const NAME: &'static str = "message";
    const AREA: Area = Area::Chat;

    fn links(&self) -> Vec<(&'static str, EntityLink)> {
        let proposals = self.proposals.iter();
        core::iter::once(("conversation", EntityLink::Conversation(self.conversation)))
            .chain(proposals.map(|id| ("proposals", EntityLink::Proposal(*id))))
            .collect()
    }
}

impl Entity for SyncState {
    const TABLE: &'static str = "sync_state";
    const NAME: &'static str = "sync state";
    const AREA: Area = Area::Sync;

    fn key(&self) -> Option<String> {
        let (kind, id) = target(&self.entity);
        Some(format!("{kind} {id} on {}", self.target))
    }
}

/// The table and identifier a link points to.
pub(crate) fn target(link: &EntityLink) -> (&'static str, String) {
    match link {
        EntityLink::Workout(id) => (LibraryWorkout::TABLE, id.to_string()),
        EntityLink::Plan(id) => (Plan::TABLE, id.to_string()),
        EntityLink::Session(id) => (PlannedSession::TABLE, id.to_string()),
        EntityLink::PlanSession(id) => (PlanSession::TABLE, id.to_string()),
        EntityLink::Ride(id) => (Ride::TABLE, id.to_string()),
        EntityLink::Course(id) => (CourseInfo::TABLE, id.to_string()),
        EntityLink::Proposal(id) => (Proposal::TABLE, id.to_string()),
        EntityLink::Conversation(id) => (Conversation::TABLE, id.to_string()),
    }
}
