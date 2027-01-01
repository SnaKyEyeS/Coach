//! The link to Strava: the sign-in, what waits to be sent, and what Settings shows.
//!
//! - **Upload only.** Nothing is read from Strava beyond what the sign-in and an upload
//!   answer, and nothing of that goes to the coach.
//! - With a link, a ride goes when the rider presses "Send", or with "always" when it is
//!   saved. Without one he uploads the file himself ([`crate::strava_post`]).
//! - What waits is a queue of [`coach_sync::queue`] under the name "Strava", carried out by
//!   a task of its own, like that of intervals.icu.
//! - The codes and tokens are in a file that only this user can read (`keep`). They are
//!   in no state, no log and no message.

mod keep;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use coach_core::model::settings::{STRAVA_PUBLISH, SettingValue};
use coach_core::model::{EntityLink, Id, ProblemKind, Ride, Source, SyncProblem, SyncState};
use coach_store::{Area, Reader};
use coach_sync::platform::PlatformError;
use coach_sync::queue::{ComposeError, Composed, Composer, Halt, SyncQueue};
use coach_sync::secret::Secret;
use coach_sync::strava::sign_in::{SignIn, SignInError, SignedIn};
use coach_sync::strava::{APPLICATION_PAGE, Application, NAME, Setup, Strava, Trouble};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::task::spawn_blocking;
use tokio::time::Instant;

use self::keep::{Keeper, KeeperOf, Kept};
use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::reply::{Reply, Watch};
use crate::sync::{log_unnoted, report_of};
use crate::{review, service_state, strava_post};

/// Changes that come one after the other are sent together.
const SETTLE: Duration = Duration::from_secs(1);
/// How often it is tried again without a connection, or with a server that is down.
const OFFLINE_RETRY: Duration = Duration::from_secs(300);
/// How often with an application that Strava takes nothing from.
const SUSPENDED_RETRY: Duration = Duration::from_secs(3600);

/// The link to Strava, for Settings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StravaState {
    /// How it stands.
    pub link: LinkState,
    /// That in words: "Linked".
    pub link_text: String,
    /// What is in the way, in a sentence or two; none if nothing is.
    pub problem_text: Option<String>,
    /// While signing in: the page to open in the rider's browser.
    pub sign_in_url: Option<String>,
    /// What the link would do, in a line; none unless not linked.
    pub intro: Option<String>,
    /// While signing in: the words for opening `sign_in_url` once more.
    pub open_again: Option<String>,
    /// The heading of how to set it up; none unless not linked, as for the three below.
    pub help_title: Option<String>,
    /// The steps, in order; empty unless not linked.
    pub help_steps: Vec<String>,
    /// What else to know.
    pub help_note: Option<String>,
    /// The words for opening `application_url`.
    pub application_text: Option<String>,
    /// Where the two codes are found, to open in the browser; none once linked.
    pub application_url: Option<String>,
    /// Where it is decided who sees a ride, in a line; none unless linked.
    pub visibility_note: Option<String>,
    /// What can be done. To link, the two codes are asked for: `link_strava`.
    pub offers: Vec<Offer>,
}

/// How the link stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// There is none.
    #[default]
    NotLinked,
    /// The rider is to agree in his browser.
    SigningIn,
    /// Rides can be sent.
    Linked,
    /// There is one that Strava no longer accepts.
    Refused,
}

/// A link with what waits for it.
#[derive(Clone)]
struct Client {
    strava: Arc<Strava>,
    queue: SyncQueue,
    generation: u64,
}

struct Signing {
    attempt: u64,
    cancel: Arc<AtomicBool>,
    /// Says when its listeners are closed.
    closed: std::sync::mpsc::Receiver<()>,
    url: String,
}

#[derive(Default)]
struct Inner {
    client: Option<Client>,
    /// What the last run of the link met that holds for all rides: see [`service_state`].
    hindrance: Option<SyncProblem>,
    signing: Option<Signing>,
    attempts: u64,
    /// Why the last sign-in gave no link.
    problem: Option<String>,
}

/// The app's side of Strava.
pub(crate) struct Link {
    keeper: Arc<Keeper>,
    inner: Mutex<Inner>,
    wake: Arc<Notify>,
}

impl Drop for Link {
    fn drop(&mut self) {
        // The task finds that there is nothing left to do.
        self.wake.notify_one();
    }
}

impl Link {
    pub(crate) fn new(data: &std::path::Path) -> Self {
        Self {
            keeper: Arc::new(Keeper::new(data)),
            inner: Mutex::default(),
            wake: Arc::default(),
        }
    }

    fn client(&self) -> Option<Client> {
        lock(&self.inner).client.clone()
    }

    /// Goes on with this link.
    fn use_client(&self, client: Client) {
        let mut inner = lock(&self.inner);
        inner.client = Some(client);
        inner.hindrance = None;
    }

    pub(crate) fn is_linked(&self) -> bool {
        lock(&self.inner).client.is_some()
    }

    fn is_current(&self, generation: u64) -> bool {
        let inner = lock(&self.inner);
        inner.client.as_ref().map(|client| client.generation) == Some(generation)
    }

    /// Calls off a sign-in that is under way. When this returns, nothing listens for it
    /// any more: a browser that comes back to it is not heard.
    fn cancel_sign_in(&self) {
        let signing = lock(&self.inner).signing.take();
        if let Some(signing) = signing {
            signing.cancel.store(true, Ordering::Relaxed);
            // Nothing is ever sent: it returns when the listeners are gone, which the
            // thread that has them sees to within its next look.
            let _ = signing.closed.recv();
        }
    }

    /// Ends everything for good: the app closes. What is returned is to
    /// [`settle`](Strava::settle) first.
    pub(crate) fn stop(&self) -> Option<Arc<Strava>> {
        self.cancel_sign_in();
        let client = lock(&self.inner).client.take();
        self.wake.notify_one();
        client.map(|client| {
            client.strava.close();
            client.strava
        })
    }
}

fn setup(core: &Core) -> Setup {
    core.options.strava.clone()
}

/// What keeps a ride from being put together: what this computer cannot read for now is
/// tried again, anything else is said to the rider and the ride is given up.
fn compose_error(error: AppError) -> ComposeError {
    match error {
        AppError::Store(_)
        | AppError::Closed
        | AppError::Ride {
            is_passing: true, ..
        } => ComposeError::Local(error.detail()),
        AppError::Ride { cause, .. } => ComposeError::Cannot(match cause {
            // A file that is gone is told shortly: the row has two lines for it.
            Some(cause) if cause == plain::io(&std::io::ErrorKind::NotFound.into()) => {
                "the ride has no recording".to_owned()
            }
            Some(cause) => format!("the ride's recording cannot be used ({cause})"),
            None => "the ride's recording cannot be used".to_owned(),
        }),
        _ => ComposeError::Cannot(error.to_string()),
    }
}

/// What is sent of a ride: the words and the file of the upload by hand.
struct Posts(Weak<Core>);

impl Composer for Posts {
    fn compose(&self, ride: Id<Ride>) -> std::result::Result<Composed, ComposeError> {
        let core = self
            .0
            .upgrade()
            .ok_or_else(|| compose_error(AppError::Closed))?;
        let composed = strava_post::compose(&core, ride).map_err(compose_error)?;
        Ok(Composed {
            // Stable, so that the same ride is never there twice; without the app's name.
            external_id: format!("ride-{ride}"),
            is_virtual: composed.is_virtual(),
            name: composed.title,
            description: composed.description,
            file: composed.file,
        })
    }
}

fn client(core: &Arc<Core>, kept: &Kept, generation: u64) -> Result<Client> {
    let application = Application::new(&kept.client_id, &kept.client_secret)
        .map_err(|error| AppError::Account(plain::sentence(&error.to_string())))?;
    let clock = Arc::clone(&core.options.clock);
    let keeper = KeeperOf {
        keeper: Arc::clone(&core.strava.keeper),
        generation,
    };
    let strava = Strava::new(
        setup(core),
        application,
        kept.tokens(),
        kept.is_refused,
        Arc::new(keeper),
        Arc::new(move || clock().timestamp().as_second()),
    );
    let strava = Arc::new(strava.of_athlete(kept.athlete_id.clone()));
    let queue = SyncQueue::new(core.store.clone(), Arc::clone(&strava) as _)
        .composing(Arc::new(Posts(Arc::downgrade(core))));
    Ok(Client {
        strava,
        queue,
        generation,
    })
}

/// Takes the link up again.
pub(crate) fn open(core: &Arc<Core>) {
    let taken_up = core
        .strava
        .keeper
        .load()
        .map_err(failed)
        .and_then(|loaded| {
            if let Some((generation, kept)) = loaded {
                core.strava.use_client(client(core, &kept, generation)?);
            }
            Ok(())
        });
    if let Err(error) = taken_up {
        core.notice(error.to_string());
    }
}

fn failed(source: std::io::Error) -> AppError {
    AppError::Io {
        name: "the link to Strava".to_owned(),
        source,
    }
}

// ---- The background work -----------------------------------------------------------

/// Starts to carry out what waits.
pub(crate) fn start(app: &App) {
    let core = app.core();
    let wake = Arc::clone(&core.strava.wake);
    if core.strava.is_linked() {
        wake.notify_one();
    }
    tokio::spawn(work(Arc::downgrade(core), wake));
}

async fn work(core: Weak<Core>, wake: Arc<Notify>) {
    let mut due: Option<Instant> = None;
    loop {
        let waited = async {
            match due {
                Some(due) => tokio::time::sleep_until(due).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = wake.notified() => tokio::time::sleep(SETTLE).await,
            () = waited => {}
        }
        let Some(core) = core.upgrade() else { break };
        due = match core.strava.client() {
            Some(client) => run(&core, client).await,
            None => None,
        };
    }
}

/// Sends what waits. Returns when to do it again, if not before something new comes.
async fn run(core: &Arc<Core>, client: Client) -> Option<Instant> {
    let working = Arc::clone(core);
    let used = client.clone();
    let result = spawn_blocking(move || {
        used.queue
            .run_only(|_| working.strava.is_current(used.generation))
    })
    .await;
    if !core.strava.is_current(client.generation) {
        // The next one has been told to begin.
        return None;
    }
    let (report, notice) = report_of("Strava", result, plain::store);
    if let Some(notice) = notice {
        core.notice(notice);
    }
    log_unnoted(core, &report);
    {
        let mut inner = lock(&core.strava.inner);
        // The link may be another since a moment ago.
        if inner.client.as_ref().map(|now| now.generation) == Some(client.generation) {
            inner.hindrance = service_state::after(inner.hindrance.take(), &report);
        }
    }
    // What is in the way may have changed.
    core.touch(&[Area::Sync]);
    App::of(core).submit(|_| Ok(())).forget();
    let wait_for = |next: jiff::Timestamp| {
        let wait = next.duration_since(core.now().timestamp());
        Duration::try_from(wait).unwrap_or(SETTLE).max(SETTLE)
    };
    let next = report.next.map(wait_for);
    let wait = match report.halt {
        // Only the rider can do something about it.
        Some(Halt::Unauthorised) => None,
        Some(Halt::Offline | Halt::ServerDown) => Some(OFFLINE_RETRY),
        Some(Halt::Suspended) => Some(next.unwrap_or(SUSPENDED_RETRY)),
        Some(Halt::RateLimited) => Some(next.unwrap_or(OFFLINE_RETRY)),
        None => next,
    };
    wait.map(|wait| Instant::now() + wait)
}

/// The rides that wait only because of "always" wait no longer once that is not the rule.
/// What Strava has a file of stays.
pub(crate) fn apply_rule(core: &Core) -> Result<()> {
    let (Some(client), Some((generation, kept))) =
        (core.strava.client(), core.strava.keeper.latest())
    else {
        return Ok(());
    };
    let rule = core.store.read(|reader| reader.setting(&STRAVA_PUBLISH))?;
    if rule == "always" || kept.by_rule.is_empty() {
        return Ok(());
    }
    for ride in &kept.by_rule {
        let entity = EntityLink::Ride(*ride);
        let state = core
            .store
            .read(|reader| reader.sync_state(client.queue.key(), entity))?;
        // Also one that has been tried: had that attempt arrived after all, a later "Send"
        // is answered as a duplicate. One whose upload Strava has is left to arrive.
        let is_only_waiting =
            state.is_some_and(|state| state.data.upload.is_none() && state.data.pending.is_some());
        if is_only_waiting {
            client.queue.withdraw(entity)?;
        }
    }
    core.strava
        .keeper
        .change(generation, |kept| kept.by_rule.clear())
        .map_err(failed)
}

/// Queues a ride that was just saved, with "always".
pub(crate) fn ride_saved(core: &Core, id: Id<Ride>) -> Result<()> {
    let Some(client) = core.strava.client() else {
        return Ok(());
    };
    if core.store.read(|reader| reader.setting(&STRAVA_PUBLISH))? != "always" {
        return Ok(());
    }
    let ride = core.store.read(|reader| reader.get(id))?;
    if review::is_from_elsewhere(&ride.data).is_some() || is_said_there(core, id)? {
        return Ok(());
    }
    client.queue.send_ride(id)?;
    core.strava
        .keeper
        .change(client.generation, |kept| {
            kept.by_rule.insert(id);
        })
        .map_err(failed)?;
    core.strava.wake.notify_one();
    Ok(())
}

/// Whether the rider has said of a ride that he has put it there himself.
fn is_said_there(core: &Core, id: Id<Ride>) -> Result<bool> {
    let link = EntityLink::Ride(id);
    let state = core.store.read(|reader| reader.sync_state(NAME, link))?;
    Ok(state.is_some_and(|state| state.data.last_sync.is_some()))
}

/// Why nothing goes to Strava for now; none if nothing is in the way. All that is said of it
/// is read from here. What the link itself tells is known as soon as Strava has answered, the
/// rest once the run has ended.
fn hindrance(inner: &Inner) -> Option<SyncProblem> {
    let of_the_link = match inner.client.as_ref()?.strava.trouble() {
        Some(Trouble::Refused) => Some(ProblemKind::Unauthorised),
        Some(Trouble::Suspended) => Some(ProblemKind::Suspended),
        None => None,
    };
    of_the_link
        .map(SyncProblem::of)
        .or_else(|| inner.hindrance.clone())
}

/// How a ride stands with Strava: with the account that is linked, or else what the rider
/// has said of it himself. Without a link, a ride that any account of his has is there.
pub(crate) fn state_of(
    core: &Core,
    reader: &Reader<'_>,
    id: Id<Ride>,
) -> std::result::Result<Option<SyncState>, coach_store::Error> {
    let link = EntityLink::Ride(id);
    let client = core.strava.client();
    if let Some(client) = &client
        && let Some(state) = reader.sync_state(client.queue.key(), link)?
    {
        let hindrance = hindrance(&lock(&core.strava.inner));
        let now = core.now().timestamp();
        return Ok(Some(service_state::as_shown(
            state.data,
            hindrance.as_ref(),
            now,
        )));
    }
    if client.is_none() {
        let of_an_account = |state: &SyncState| {
            let target = state.target.strip_prefix(NAME);
            target.is_some_and(|rest| rest.starts_with('/')) && state.last_sync.is_some()
        };
        let states = reader.sync_states_of(link)?.into_iter();
        if let Some(state) = states.map(|state| state.data).find(of_an_account) {
            return Ok(Some(state));
        }
    }
    Ok(reader.sync_state(NAME, link)?.map(|state| state.data))
}

/// "Always" was said of the link that is left: the next one is asked about.
fn ask_again(core: &Core) -> Result<()> {
    if core.store.read(|reader| reader.setting(&STRAVA_PUBLISH))? != "always" {
        return Ok(());
    }
    let ask = SettingValue::Text("ask".to_owned());
    core.store
        .write(|writer| writer.set_setting(Source::App, STRAVA_PUBLISH.spec.key, &ask))?;
    core.touch(&[Area::Settings]);
    Ok(())
}

/// Asks Strava to take an access back, on a thread that may wait, and says if it could not.
fn take_back(core: &Arc<Core>, strava: Arc<Strava>) {
    // One that Strava no longer accepts has nothing to take back.
    let is_void = strava.trouble() == Some(Trouble::Refused);
    let told = Arc::downgrade(core);
    core.handle().spawn_blocking(move || {
        if strava.revoke().is_err()
            && !is_void
            && let Some(core) = told.upgrade()
        {
            App::of(&core)
                .submit(|core| {
                    core.notice("Strava could not be told. Remove the app on Strava's page.");
                    Ok(())
                })
                .forget();
        }
    });
}

// ---- The sign-in -------------------------------------------------------------------

/// Starts to listen, and waits on a thread of its own for the browser to come back.
fn sign_in(core: &Arc<Core>, application: Application) -> Result<()> {
    core.strava.cancel_sign_in();
    let mut sign_in = SignIn::begin(setup(core), application.clone()).map_err(failed)?;
    let closed = sign_in.closed();
    let cancel = Arc::new(AtomicBool::new(false));
    let attempt = {
        let mut inner = lock(&core.strava.inner);
        inner.attempts += 1;
        inner.problem = None;
        inner.signing = Some(Signing {
            attempt: inner.attempts,
            cancel: Arc::clone(&cancel),
            closed,
            url: sign_in.url().to_owned(),
        });
        inner.attempts
    };
    core.touch(&[Area::Sync]);
    let waiting = Arc::downgrade(core);
    core.handle().spawn_blocking(move || {
        let result = sign_in.finish(&cancel);
        if let Some(core) = waiting.upgrade() {
            App::of(&core)
                .submit(move |core| signed_in(core, attempt, &application, result))
                .forget();
        }
    });
    Ok(())
}

/// Takes back, on a thread that may wait, tokens that are not kept.
fn discard(core: &Core, application: Application, signed_in: SignedIn) {
    let servers = setup(core).servers;
    core.handle().spawn_blocking(move || {
        // If it does not answer, the tokens are forgotten all the same.
        let _ = coach_sync::strava::discard(&servers, &application, &signed_in.tokens);
    });
}

fn signed_in(
    core: &Arc<Core>,
    attempt: u64,
    application: &Application,
    result: std::result::Result<SignedIn, SignInError>,
) -> Result<()> {
    let is_wanted = {
        let mut inner = lock(&core.strava.inner);
        let is_wanted = inner.signing.as_ref().is_some_and(|s| s.attempt == attempt);
        if is_wanted {
            inner.signing = None;
        }
        is_wanted
    };
    if !is_wanted {
        // Called off as the browser came back. With a link, taking these back could take
        // that one's access too.
        if let Ok(signed_in) = result
            && !core.strava.is_linked()
        {
            discard(core, application.clone(), signed_in);
        }
        return Ok(());
    }
    core.touch(&[Area::Sync, Area::Settings]);
    let SignedIn {
        tokens, athlete_id, ..
    } = match result {
        Ok(signed_in) => signed_in,
        Err(error) => {
            lock(&core.strava.inner).problem = sign_in_problem(&error);
            return Ok(());
        }
    };
    let before = core.strava.keeper.latest().map(|(_, kept)| kept);
    let is_another = before.as_ref().is_some_and(|before| {
        let (before, now) = (before.athlete_id.as_ref(), athlete_id.as_ref());
        before.zip(now).is_some_and(|(before, now)| before != now)
    });
    let old = core.strava.client();
    let kept = Kept {
        client_id: application.client_id().to_owned(),
        client_secret: application.client_secret().clone(),
        access_token: tokens.access,
        expires_at: tokens.expires_at,
        refresh_token: tokens.refresh,
        athlete_id,
        is_refused: false,
        by_rule: before
            .filter(|_| !is_another)
            .map(|before| before.by_rule)
            .unwrap_or_default(),
    };
    let linked = core
        .strava
        .keeper
        .put(kept.clone())
        .map_err(failed)
        .and_then(|generation| client(core, &kept, generation));
    match linked {
        Ok(client) => {
            core.strava.use_client(client);
            // Only now that the new link stands is the old one given up: had it not, it
            // would go on as it was.
            if let Some(old) = old {
                old.strava.close();
                // What waits was for the other account.
                if is_another {
                    old.queue.take_back_all()?;
                    take_back(core, old.strava);
                }
            }
            if is_another {
                ask_again(core)?;
            }
            core.strava.wake.notify_one();
            Ok(())
        }
        Err(error) => {
            lock(&core.strava.inner).problem = Some(format!("The link was not saved. {error}"));
            Ok(())
        }
    }
}

/// What to say of a sign-in that gave no link; none for one the rider called off.
fn sign_in_problem(error: &SignInError) -> Option<String> {
    let text = match error {
        SignInError::Cancelled => return None,
        SignInError::TimedOut => "The sign-in took too long. Try again.",
        SignInError::Denied => "You did not allow it in the browser.",
        SignInError::ScopeMissing => {
            "Uploading was not allowed. Try again and leave it ticked on Strava's page."
        }
        SignInError::Platform(error) => match error {
            PlatformError::Offline(_) => "No connection to Strava. Try again.",
            PlatformError::Unauthorised | PlatformError::Refused(_) | PlatformError::NotFound => {
                "Strava refused it. Check the Client ID and Client Secret."
            }
            PlatformError::Suspended => {
                "Strava refused it: the application's owner needs a Strava subscription."
            }
            PlatformError::RateLimited { .. } => "Strava's limit is reached. Try again later.",
            _ => "Strava did not answer as expected. Try again later.",
        },
    };
    Some(text.to_owned())
}

// ---- What is shown -----------------------------------------------------------------

fn unlink_offer() -> Offer {
    Offer::new(Action::Unlink, "Unlink", Command::UnlinkStrava)
        .asking("Unlink Strava? Rides that are there stay.")
}

const HELP_STEPS: [&str; 3] = [
    "On Strava, Settings > My API Application. Authorization Callback Domain: localhost",
    "Copy its Client ID and Client Secret into the two fields.",
    "Press “Link” and sign in in the browser.",
];

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<StravaState> {
    let client = core.strava.client();
    let waiting = match &client {
        Some(client) => reader.sync_waiting(client.queue.key())?,
        None => Vec::new(),
    };
    let inner = lock(&core.strava.inner);
    let hindrance = hindrance(&inner);
    let kind = hindrance.as_ref().map(|problem| problem.kind);
    let link = match (&inner.signing, &inner.client, kind) {
        (Some(_), ..) => LinkState::SigningIn,
        (None, None, _) => LinkState::NotLinked,
        (None, Some(_), Some(ProblemKind::Unauthorised)) => LinkState::Refused,
        (None, Some(_), _) => LinkState::Linked,
    };
    let link_text = match link {
        LinkState::NotLinked => "Not linked",
        LinkState::SigningIn => "Finish signing in in your browser…",
        LinkState::Linked => "Linked",
        LinkState::Refused => "Not accepted",
    };
    let why_it_waits = service_state::why_all_wait(
        waiting.iter().map(|state| &state.data),
        hindrance.as_ref(),
        core.now().timestamp(),
    );
    // The link and the subscription are said also with nothing waiting. The rest is looked at
    // again only for a ride that waits, and may be over without one.
    let problem = match (link, hindrance.or(why_it_waits.clone())) {
        (LinkState::Refused, _) => {
            Some("Strava no longer accepts this link. Link again.".to_owned())
        }
        (LinkState::Linked, Some(problem)) if problem.kind == ProblemKind::Suspended => {
            Some("Your Strava subscription has ended: rides are not sent.".to_owned())
        }
        (LinkState::Linked, _) => why_it_waits
            .as_ref()
            .map(|problem| plain::sentence(&plain::attempt(problem))),
        _ => None,
    };
    let offers = match link {
        LinkState::NotLinked => vec![Offer::to_ask(Action::Link, "Link")],
        LinkState::SigningIn => vec![Offer::new(
            Action::CallOff,
            "Cancel",
            Command::CancelStravaSignIn,
        )],
        LinkState::Linked => vec![unlink_offer()],
        LinkState::Refused => vec![
            Offer::new(Action::SignIn, "Link again", Command::SignInStrava),
            unlink_offer(),
        ],
    };
    let is_new = link == LinkState::NotLinked;
    Ok(StravaState {
        link,
        link_text: link_text.to_owned(),
        problem_text: inner.problem.clone().or(problem),
        sign_in_url: inner.signing.as_ref().map(|signing| signing.url.clone()),
        intro: is_new
            .then(|| "Send rides to Strava by itself. Needs a Strava subscription.".to_owned()),
        open_again: inner
            .signing
            .as_ref()
            .map(|_| "Open the browser again".to_owned()),
        help_title: is_new.then(|| "How to set it up".to_owned()),
        help_steps: if is_new {
            HELP_STEPS.map(str::to_owned).to_vec()
        } else {
            Vec::new()
        },
        help_note: is_new
            .then(|| "The application works while your Strava subscription runs.".to_owned()),
        application_text: is_new.then(|| "Open Strava's API page".to_owned()),
        application_url: is_new.then(|| APPLICATION_PAGE.to_owned()),
        visibility_note: (link == LinkState::Linked)
            .then(|| "Who sees a ride is set on Strava.".to_owned()),
        offers,
    })
}

const NOT_LINKED: AppError = AppError::NotNow("Strava is not linked.");

impl App {
    /// The link to Strava.
    #[must_use]
    pub fn strava(&self) -> Watch<StravaState> {
        self.core().states.strava.watch()
    }

    /// Begins to link with the two codes of a Strava API application: the state then has
    /// the page to open in the browser. A link there is stays until this one stands.
    pub fn link_strava(&self, client_id: impl Into<String>, client_secret: Secret) -> Reply<()> {
        let client_id = client_id.into();
        self.submit(move |core| {
            let application = Application::new(&client_id, &client_secret)
                .map_err(|error| AppError::Invalid(error.to_string()))?;
            sign_in(core, application)
        })
    }

    /// Signs in again with the codes of the link there is.
    pub fn sign_in_strava(&self) -> Reply<()> {
        self.submit(|core| {
            let client = core.strava.client().ok_or(NOT_LINKED)?;
            sign_in(core, client.strava.application().clone())
        })
    }

    /// Calls off a sign-in that is under way.
    pub fn cancel_strava_sign_in(&self) -> Reply<()> {
        self.submit(|core| {
            core.strava.cancel_sign_in();
            core.touch(&[Area::Sync]);
            Ok(())
        })
    }

    /// Forgets the codes and tokens, whatever Strava says, and asks it to take the access
    /// back. What was waiting to be sent is taken back; what is there stays.
    pub fn unlink_strava(&self) -> Reply<()> {
        self.submit(|core| {
            core.strava.cancel_sign_in();
            let client = {
                let mut inner = lock(&core.strava.inner);
                inner.problem = None;
                inner.client.take()
            };
            core.touch(&[Area::Sync, Area::Settings]);
            let mut taken_back = Ok(());
            if let Some(client) = &client {
                client.strava.close();
                taken_back = client.queue.take_back_all();
            }
            core.strava.keeper.forget().map_err(failed)?;
            if let Some(client) = client {
                take_back(core, client.strava);
            }
            ask_again(core)?;
            Ok(taken_back?)
        })
    }

    /// Sends a ride to Strava, now or as soon as it can be. Also after it was refused.
    pub fn send_to_strava(&self, ride_id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            let client = core.strava.client().ok_or(NOT_LINKED)?;
            let ride = core.store.read(|reader| reader.get(ride_id))?;
            if let Some(why) = review::is_from_elsewhere(&ride.data) {
                return Err(AppError::NotNow(why));
            }
            if is_said_there(core, ride_id)? {
                return Ok(());
            }
            client.queue.send_ride(ride_id)?;
            core.strava
                .keeper
                .change(client.generation, |kept| {
                    kept.by_rule.remove(&ride_id);
                })
                .map_err(failed)?;
            core.strava.wake.notify_one();
            Ok(())
        })
    }
}
