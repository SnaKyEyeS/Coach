//! Where a ride stands with each service it goes to, as rows of one kind: a name, a word
//! on how it stands, and at most one thing to do about it, or a page to open.

use coach_core::model::Id;
use coach_core::model::Ride;
use coach_sync::platform::PlatformError;
use coach_sync::queue::UNFINISHED;
use serde::{Deserialize, Serialize};

use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::plain;
use crate::review::{FitFile, Publication, Transfer};
use crate::strava_post;

/// Which service a row is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceId {
    /// intervals.icu.
    IntervalsIcu,
    /// Strava.
    Strava,
    /// This computer.
    Local,
}

/// How the ride stands there, for the colour or the mark of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStatus {
    /// Nothing is under way.
    None,
    /// It is on its way.
    Working,
    /// It is there.
    Good,
    /// It is not going by itself.
    Trouble,
}

/// Where a ride stands with one service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceRow {
    /// Which.
    pub service: ServiceId,
    /// Its name on the screen.
    pub name: String,
    /// How it stands, in a word.
    pub status: RowStatus,
    /// That in words: "Sent".
    pub state_text: String,
    /// What can be done about it; none with nothing to do, or with a page to open.
    pub offer: Option<Offer>,
    /// The words of the link to a page; none if there is none.
    pub link_text: Option<String>,
    /// The page to open in the rider's browser.
    pub link_url: Option<String>,
}

fn row(service: ServiceId, status: RowStatus, state_text: impl Into<String>) -> ServiceRow {
    let name = match service {
        ServiceId::IntervalsIcu => "intervals.icu",
        ServiceId::Strava => "Strava",
        ServiceId::Local => "Local",
    };
    ServiceRow {
        service,
        name: name.to_owned(),
        status,
        state_text: state_text.into(),
        offer: None,
        link_text: None,
        link_url: None,
    }
}

impl ServiceRow {
    fn with(mut self, offer: Offer) -> Self {
        self.offer = Some(offer);
        self
    }

    fn linking(mut self, text: &str, url: Option<String>) -> Self {
        self.link_text = url.as_ref().map(|_| text.to_owned());
        self.link_url = url;
        self
    }
}

/// How a ride that waits stands, from what the last attempt met. `refused_link` is what to
/// say when the service no longer takes the rider's key or link.
fn waiting(service: ServiceId, problem: Option<&str>, refused_link: &str) -> ServiceRow {
    let Some(problem) = problem else {
        return row(service, RowStatus::Working, "Sending…");
    };
    let is = |error: PlatformError| problem == error.to_string();
    let offline = PlatformError::Offline(String::new()).to_string();
    let (status, text) = if problem.starts_with(&offline) {
        (RowStatus::None, "Offline: sent later")
    } else if is(PlatformError::Unauthorised) {
        (RowStatus::Trouble, refused_link)
    } else if is(PlatformError::Suspended) {
        (RowStatus::Trouble, "Subscription ended: not sent")
    } else if is(PlatformError::RateLimited { retry_after: None }) {
        (RowStatus::None, "Limit reached: sent later")
    } else {
        (RowStatus::None, "Sent later")
    };
    row(service, status, text)
}

/// Where a ride stands with intervals.icu, for its row.
pub(crate) struct OnIntervals<'a> {
    pub id: Id<Ride>,
    pub is_connected: bool,
    /// The rider has said that rides never go there.
    pub is_never: bool,
    /// It was taken in from there.
    pub came_from_there: bool,
    pub is_asked: bool,
    pub upload: &'a Transfer,
    pub page: Option<String>,
}

/// The row of intervals.icu; none if rides never go there and this one has nothing there.
pub(crate) fn intervals(ride: OnIntervals<'_>) -> Option<ServiceRow> {
    const OPEN: &str = "Open in intervals.icu";
    let service = ServiceId::IntervalsIcu;
    let send = |label| {
        let command = Command::AnswerUpload {
            id: ride.id,
            send: true,
        };
        Offer::new(Action::Upload, label, command)
    };
    if ride.came_from_there {
        let row = row(service, RowStatus::Good, "From intervals.icu");
        return Some(row.linking(OPEN, ride.page));
    }
    if !ride.is_connected {
        return Some(row(service, RowStatus::None, "Not connected"));
    }
    Some(match ride.upload {
        Transfer::NotSent if ride.is_asked => {
            row(service, RowStatus::None, "Not sent").with(send("Send"))
        }
        Transfer::NotSent if ride.is_never => return None,
        Transfer::NotSent => row(service, RowStatus::None, "Not sent"),
        Transfer::Sent { .. } => row(service, RowStatus::Good, "Sent").linking(OPEN, ride.page),
        Transfer::Waiting { problem, .. } => {
            waiting(service, problem.as_deref(), "Key no longer accepted")
        }
        Transfer::Refused(why) => row(
            service,
            RowStatus::Trouble,
            format!("Refused: {}", plain::attempt(why)),
        )
        .with(send("Try again")),
    })
}

/// The row of Strava; none if rides never go there and this one has nothing there. With a
/// link the ride is sent from the row; without one it is made ready.
pub(crate) fn strava(
    id: Id<Ride>,
    publication: &Publication,
    url: Option<String>,
    is_linked: bool,
    is_never: bool,
) -> Option<ServiceRow> {
    let service = ServiceId::Strava;
    let prepare = || Offer {
        label: "Prepare…".to_owned(),
        ..strava_post::prepare(id)
    };
    if let Publication::Wanted(Transfer::Sent { .. }) = publication {
        let row = row(service, RowStatus::Good, "Sent");
        // One that was marked by hand has no page; without a link it can be made ready
        // again, as it could.
        return Some(match url {
            None if !is_linked => row.with(prepare()),
            url => row.linking("View on Strava", url),
        });
    }
    if !is_linked {
        if matches!(publication, Publication::NotAvailable(_)) {
            return (!is_never).then(|| row(service, RowStatus::None, "Recorded elsewhere"));
        }
        return (!is_never).then(|| row(service, RowStatus::None, "Not linked").with(prepare()));
    }
    let not_sent = || {
        let row = row(service, RowStatus::None, "Not sent");
        row.with(strava_post::send(id, "Send"))
    };
    match publication {
        Publication::NotAvailable(_) => {
            (!is_never).then(|| row(service, RowStatus::None, "Recorded elsewhere"))
        }
        Publication::Open { .. }
        | Publication::Declined
        | Publication::Wanted(Transfer::NotSent) => (!is_never).then(not_sent),
        Publication::Wanted(Transfer::Waiting { problem, .. }) => Some(waiting(
            service,
            problem.as_deref(),
            "Link again in Settings",
        )),
        Publication::Wanted(Transfer::Refused(why)) => {
            let text = if why == UNFINISHED {
                "Strava has not finished it".to_owned()
            } else {
                format!("Refused: {}", plain::attempt(why))
            };
            let row = row(service, RowStatus::Trouble, text);
            Some(row.with(strava_post::send(id, "Try again")))
        }
        // Said above.
        Publication::Wanted(Transfer::Sent { .. }) => None,
    }
}

/// The row of this computer, where every ride is.
pub(crate) fn local(id: Id<Ride>, fit_file: FitFile) -> ServiceRow {
    let service = ServiceId::Local;
    match fit_file {
        FitFile::Made => row(service, RowStatus::Good, "Saved"),
        FitFile::Missing => {
            let make = Command::MakeFitFile { id };
            let offer = Offer::new(Action::MakeFile, "Make the FIT file", make);
            row(service, RowStatus::Trouble, "No FIT file").with(offer)
        }
    }
}
