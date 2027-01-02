//! The client of Strava against a stand-in of our own: what is sent, what is made of the
//! answers, the tokens and the sign-in.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod strava_stand_in;

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_sync::platform::{PlatformError, Pushed, RideUpload, SentRide, SyncTarget as _};
use coach_sync::secret::Secret;
use coach_sync::strava::sign_in::{SignIn, SignInError};
use coach_sync::strava::{
    Application, Servers, Setup, Strava, TokenKeeper, Tokens, Trouble, activity_page,
};
use strava_stand_in::{
    ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, Forced, REFRESH, Stand, agree, answer, browse,
    inactive, secret,
};

/// A moment of a quarter hour: 100 s after it began.
const NOW: i64 = 1_800_000_000 - 1_800_000_000 % 86_400 + 3_700;

#[derive(Default)]
struct Keeper {
    kept: Mutex<Vec<Tokens>>,
    fails: AtomicBool,
    is_refused: AtomicI64,
}

impl TokenKeeper for Keeper {
    fn keep(&self, tokens: &Tokens) -> io::Result<()> {
        if self.fails.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.kept.lock().unwrap().push(tokens.clone());
        Ok(())
    }

    fn refused(&self) {
        self.is_refused.fetch_add(1, Ordering::Relaxed);
    }
}

fn application() -> Application {
    Application::new(CLIENT_ID, &secret()).unwrap()
}

struct Linked {
    stand: Stand,
    strava: Strava,
    keeper: Arc<Keeper>,
    now: Arc<AtomicI64>,
}

/// Signs in at a stand-in, as the app does.
fn sign_in(stand: &Stand) -> Tokens {
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    let browser = std::thread::spawn(move || agree(&url));
    let tokens = sign_in.finish(&AtomicBool::new(false)).unwrap().tokens;
    browser.join().unwrap();
    tokens
}

fn client(setup: Setup, tokens: Tokens, keeper: &Arc<Keeper>, now: &Arc<AtomicI64>) -> Strava {
    let clock = Arc::clone(now);
    Strava::new(
        setup,
        application(),
        tokens,
        false,
        Arc::clone(keeper) as _,
        Arc::new(move || clock.load(Ordering::Relaxed)),
    )
}

fn linked_to(stand: Stand) -> Linked {
    let tokens = sign_in(&stand);
    let keeper = Arc::new(Keeper::default());
    let now = Arc::new(AtomicI64::new(NOW));
    let strava = client(stand.setup(), tokens, &keeper, &now);
    Linked {
        stand,
        strava,
        keeper,
        now,
    }
}

fn linked() -> Linked {
    linked_to(Stand::new())
}

fn ride(external_id: &str) -> RideUpload<'_> {
    RideUpload {
        external_id,
        name: "The Hairpins · Sweet spot",
        description: "Indoor ride\n1:00:00 · 30.0 km",
        file: b"not really a FIT file",
        session: None,
        is_virtual: true,
    }
}

fn underway(pushed: Pushed) -> String {
    match pushed {
        Pushed::Underway(upload) => upload,
        Pushed::Arrived(sent) => panic!("{sent:?}"),
    }
}

fn arrived(pushed: Pushed) -> SentRide {
    match pushed {
        Pushed::Arrived(sent) => sent,
        Pushed::Underway(upload) => panic!("still underway: {upload}"),
    }
}

#[test]
fn a_ride_is_uploaded_and_asked_about_until_it_is_there() {
    let linked = linked();
    linked.stand.slow(2);
    let upload = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    let started = Instant::now();
    let sent = arrived(linked.strava.ride_underway(&upload).unwrap());
    assert_eq!(sent.id.as_deref(), Some("990000007001"));
    assert!(!sent.was_known);
    // Two answers "being processed", and the third; never two questions without a wait.
    assert_eq!(linked.stand.asked("GET /api/v3/uploads/").len(), 3);
    assert!(started.elapsed() >= Duration::from_millis(15));

    let post = &linked.stand.asked("POST /api/v3/uploads")[0];
    assert_eq!(post.authorization(), format!("Bearer {ACCESS}1"));
    assert_eq!(post.query, "");
    let field = |name| post.field(name);
    assert_eq!(field("data_type").as_deref(), Some("fit"));
    assert_eq!(field("name").as_deref(), Some("The Hairpins · Sweet spot"));
    assert_eq!(
        field("description").as_deref(),
        Some("Indoor ride\n1:00:00 · 30.0 km")
    );
    assert_eq!(field("external_id").as_deref(), Some("ride-1"));
    assert_eq!(field("sport_type").as_deref(), Some("VirtualRide"));
    assert_eq!((field("trainer"), field("visibility")), (None, None));
    assert!(post.text().contains("filename=\"ride-1.fit\""));
    assert!(post.text().contains("not really a FIT file"));
    assert_eq!(
        activity_page("990000007001").as_deref(),
        Some("https://www.strava.com/activities/990000007001")
    );
    assert_eq!(activity_page("../x"), None);
}

#[test]
fn the_sport_and_the_words_are_said_only_when_there_is_something_to_say() {
    let linked = linked();
    let ride = RideUpload {
        is_virtual: false,
        description: "",
        ..ride("ride-9")
    };
    underway(linked.strava.push_ride(&ride).unwrap());
    let post = linked.stand.asked("POST /api/v3/uploads").pop().unwrap();
    assert_eq!(
        (
            post.field("sport_type"),
            post.field("description"),
            post.field("visibility")
        ),
        (None, None, None)
    );
}

#[test]
fn one_that_takes_long_is_left_for_later_and_not_sent_again() {
    let linked = linked();
    linked.stand.slow(9);
    let upload = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    assert_eq!(
        underway(linked.strava.ride_underway(&upload).unwrap()),
        upload
    );
    assert_eq!(
        underway(linked.strava.ride_underway(&upload).unwrap()),
        upload
    );
    arrived(linked.strava.ride_underway(&upload).unwrap());
    assert_eq!(linked.stand.asked("POST /api/v3/uploads").len(), 1);
}

#[test]
fn a_file_that_strava_has_counts_as_sent() {
    let linked = linked();
    linked.stand.slow(0);
    let upload = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    arrived(linked.strava.ride_underway(&upload).unwrap());
    // Told when it is asked about.
    let again = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    let sent = arrived(linked.strava.ride_underway(&again).unwrap());
    assert_eq!(
        (sent.id.as_deref(), sent.was_known),
        (Some("990000007001"), true)
    );
    assert_eq!(linked.stand.activities(), 1);
    // Told at once, with a link to the activity, or without naming one.
    for (error, id) in [
        (
            "ride-1.fit duplicate of <a href='/activities/55'>Ride</a>",
            Some("55"),
        ),
        ("ride-1.fit duplicate of another", None),
    ] {
        let body = serde_json::json!({"id": 9, "error": error}).to_string();
        linked
            .stand
            .force("POST /api/v3/uploads", answer(400, &body));
        let sent = arrived(linked.strava.push_ride(&ride("ride-1")).unwrap());
        assert_eq!((sent.id.as_deref(), sent.was_known), (id, true));
    }
}

#[test]
fn a_file_that_is_not_taken_says_why() {
    let linked = linked();
    linked.stand.slow(0);
    linked.stand.rejects("ride-1.fit: <b>The file is empty</b>");
    let upload = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    assert_eq!(
        linked.strava.ride_underway(&upload),
        Err(PlatformError::Refused("The file is empty".to_owned()))
    );
    let body = r#"{"message":"Bad Request","errors":[]}"#;
    linked
        .stand
        .force("POST /api/v3/uploads", answer(400, body));
    assert_eq!(
        linked.strava.push_ride(&ride("ride-2")),
        Err(PlatformError::Refused("Bad Request".to_owned()))
    );
}

#[test]
fn a_token_that_is_refused_or_old_is_renewed_and_the_new_one_kept_first() {
    let linked = linked();
    linked.stand.voids_access();
    underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    let kept = linked.keeper.kept.lock().unwrap().clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].refresh.reveal(), format!("{REFRESH}2"));
    let posts = linked.stand.asked("POST /api/v3/uploads");
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[1].authorization(), format!("Bearer {ACCESS}2"));
    let refresh = linked.stand.asked("POST /oauth/token").pop().unwrap();
    assert_eq!(refresh.form("grant_type").as_deref(), Some("refresh_token"));
    assert_eq!(refresh.form("refresh_token"), Some(format!("{REFRESH}1")));
    assert_eq!(refresh.query, "");

    // One that runs out is renewed before it is sent.
    linked.now.store(4_000_000_000 - 60, Ordering::Relaxed);
    linked.stand.expires_at(5_000_000_000);
    underway(linked.strava.push_ride(&ride("ride-2")).unwrap());
    assert_eq!(linked.stand.asked("POST /oauth/token").len(), 3);
    assert_eq!(linked.stand.asked("POST /api/v3/uploads").len(), 3);
}

#[test]
fn a_refresh_token_that_stays_is_kept_all_the_same() {
    let linked = linked();
    linked.stand.does_not_rotate();
    for external_id in ["ride-1", "ride-2"] {
        linked.stand.voids_access();
        underway(linked.strava.push_ride(&ride(external_id)).unwrap());
    }
    let kept = linked.keeper.kept.lock().unwrap().clone();
    assert!(
        kept.iter()
            .all(|t| t.refresh.reveal() == format!("{REFRESH}1"))
    );
}

#[test]
fn tokens_that_cannot_be_written_are_used_and_written_later() {
    let linked = linked();
    linked.keeper.fails.store(true, Ordering::Relaxed);
    linked.stand.voids_access();
    underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    assert!(linked.keeper.kept.lock().unwrap().is_empty());
    linked.keeper.fails.store(false, Ordering::Relaxed);
    underway(linked.strava.push_ride(&ride("ride-2")).unwrap());
    let kept = linked.keeper.kept.lock().unwrap().clone();
    assert_eq!(kept[0].refresh.reveal(), format!("{REFRESH}2"));
}

#[test]
fn two_sends_at_once_renew_once() {
    let linked = linked();
    linked.stand.voids_access();
    // The first refresh waits, so that the second send comes while it is under way.
    linked.stand.force("POST /oauth/token", Forced::Held);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| linked.strava.push_ride(&ride("ride-1")));
        let second = scope.spawn(|| linked.strava.push_ride(&ride("ride-2")));
        std::thread::sleep(Duration::from_millis(100));
        linked.stand.release();
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
    });
    // The sign-in's exchange, and one refresh.
    assert_eq!(linked.stand.asked("POST /oauth/token").len(), 2);
    assert_eq!(linked.keeper.kept.lock().unwrap().len(), 1);
}

#[test]
fn a_link_that_is_no_longer_accepted_asks_nothing_more() {
    let linked = linked();
    linked.stand.voids_all();
    for external_id in ["ride-1", "ride-2"] {
        assert_eq!(
            linked.strava.push_ride(&ride(external_id)),
            Err(PlatformError::Unauthorised)
        );
    }
    assert_eq!(linked.strava.trouble(), Some(Trouble::Refused));
    assert_eq!(linked.keeper.is_refused.load(Ordering::Relaxed), 1);
    assert_eq!(linked.stand.asked("POST /api/v3/uploads").len(), 1);
    assert_eq!(linked.stand.asked("POST /oauth/token").len(), 2);
}

#[test]
fn an_application_without_a_subscription_keeps_its_link() {
    let linked = linked();
    linked.stand.force("POST /api/v3/uploads", inactive());
    assert_eq!(
        linked.strava.push_ride(&ride("ride-1")),
        Err(PlatformError::Suspended)
    );
    assert_eq!(linked.strava.trouble(), Some(Trouble::Suspended));
    underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    assert_eq!(linked.strava.trouble(), None);
}

#[test]
fn too_many_requests_wait_for_the_window_and_ask_nothing_before() {
    let full_quarter = "X-RateLimit-Limit: 200,2000\r\nX-RateLimit-Usage: 201,300\r\n";
    let full_day = "X-RateLimit-Limit: 200,2000\r\nX-RateLimit-Usage: 4,2000\r\n";
    let said = "Retry-After: 30\r\n";
    for (headers, wait) in [
        (full_quarter, 900 - NOW % 900),
        (full_day, 86_400 - NOW % 86_400),
        ("", 900 - NOW % 900),
        (said, 30),
    ] {
        let linked = linked();
        linked.stand.force(
            "POST /api/v3/uploads",
            Forced::Answer {
                status: 429,
                headers: headers.to_owned(),
                body: "{}".to_owned(),
            },
        );
        let limited = |seconds: i64| {
            Err(PlatformError::RateLimited {
                retry_after: Some(Duration::from_secs(seconds.unsigned_abs())),
            })
        };
        assert_eq!(
            linked.strava.push_ride(&ride("ride-1")),
            limited(wait),
            "{headers}"
        );
        linked.now.store(NOW + wait - 1, Ordering::Relaxed);
        assert_eq!(linked.strava.push_ride(&ride("ride-1")), limited(1));
        assert_eq!(linked.stand.asked("POST /api/v3/uploads").len(), 1);
        linked.now.store(NOW + wait, Ordering::Relaxed);
        underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    }
}

#[test]
fn faults_and_silence_are_told_apart() {
    let linked = linked();
    linked
        .stand
        .force("POST /api/v3/uploads", answer(503, "{}"));
    assert_eq!(
        linked.strava.push_ride(&ride("ride-1")),
        Err(PlatformError::ServerFault(503))
    );
    linked.stand.force("POST /api/v3/uploads", Forced::Silence);
    assert!(matches!(
        linked.strava.push_ride(&ride("ride-1")),
        Err(PlatformError::NoAnswer(_))
    ));
    linked
        .stand
        .force("POST /api/v3/uploads", answer(201, "<html>"));
    assert!(matches!(
        linked.strava.push_ride(&ride("ride-1")),
        Err(PlatformError::NotUnderstood(_))
    ));
    // Nothing listens: nothing was sent.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let setup = Setup {
        servers: Servers::at(&address),
        ..linked.stand.setup()
    };
    let strava = client(setup, sign_in(&linked.stand), &linked.keeper, &linked.now);
    assert!(matches!(
        strava.push_ride(&ride("ride-1")),
        Err(PlatformError::Offline(_))
    ));
}

#[test]
fn access_is_taken_back_and_nothing_asked_after() {
    let linked = linked();
    linked.strava.revoke().unwrap();
    let revoked = &linked.stand.asked("POST /oauth/revoke")[0];
    assert_eq!(revoked.form("token"), Some(format!("{REFRESH}1")));
    assert!(revoked.authorization().starts_with("Basic "));
    assert_eq!(revoked.query, "");
    assert_eq!(
        linked.strava.push_ride(&ride("ride-1")),
        Err(PlatformError::Unauthorised)
    );
    assert!(linked.stand.asked("POST /api/v3/uploads").is_empty());
}

#[test]
fn no_secret_is_in_an_address_or_in_what_is_printed() {
    let linked = linked();
    linked.stand.voids_access();
    let upload = underway(linked.strava.push_ride(&ride("ride-1")).unwrap());
    arrived(linked.strava.ride_underway(&upload).unwrap());
    linked.strava.revoke().unwrap();
    let tokens = linked.keeper.kept.lock().unwrap()[0].clone();
    let mut printed = format!(
        "{:?} {:?} {tokens:?}",
        linked.strava,
        linked.strava.application()
    );
    for request in linked.stand.requests() {
        // The sign-in page is the browser's: the application's number and nothing secret.
        printed.push_str(&request.path);
        printed.push_str(&request.query.replace(CODE, ""));
    }
    for secret in [CLIENT_SECRET, ACCESS, REFRESH, CODE] {
        assert!(!printed.contains(secret), "{secret} in {printed}");
    }
}

const REFUSED: &str =
    "www.strava.com is refused: only this computer may be reached (COACH_LOOPBACK_ONLY is set)";

/// A test run reaches this computer only (`coach_sync::net`): a test that forgot to name
/// the stand-in sends nothing anywhere.
#[test]
fn nothing_goes_anywhere_but_to_this_computer() {
    // Else this test would ask Strava itself.
    assert!(coach_sync::net::is_loopback_only());
    let keeper = Arc::new(Keeper::default());
    let now = Arc::new(AtomicI64::new(NOW));
    let tokens = Tokens {
        access: Secret::new("a"),
        expires_at: 0,
        refresh: Secret::new("r"),
    };
    let refused = Err::<(), _>(PlatformError::Offline(REFUSED.to_owned()));
    let strava = client(Setup::default(), tokens.clone(), &keeper, &now);
    assert_eq!(strava.push_ride(&ride("ride-1")).map(drop), refused);
    assert_eq!(strava.ride_underway("1").map(drop), {
        // Waits its second, and is refused all the same.
        refused.clone()
    });
    assert_eq!(strava.revoke(), refused);
    let discarded = coach_sync::strava::discard(&Servers::real(), &application(), &tokens);
    assert_eq!(discarded, refused);
    // And a sign-in: the browser is not opened here, and the exchange is refused.
    let sign_in = SignIn::begin(Setup::default(), application()).unwrap();
    let url = sign_in.url().to_owned();
    assert!(url.starts_with("https://www.strava.com/oauth/authorize?client_id=41234&"));
    let back = redirect_of(&url, "&code=x&scope=activity%3Awrite");
    std::thread::spawn(move || browse(&back));
    assert_eq!(
        sign_in.finish(&AtomicBool::new(false)).map(drop),
        Err(SignInError::Platform(PlatformError::Offline(
            REFUSED.to_owned()
        )))
    );
}

#[test]
fn another_computer_is_refused_by_name() {
    assert!(coach_sync::net::is_loopback_only());
    // A documentation address: nothing is there.
    let servers = Servers::at("https://192.0.2.1");
    let tokens = Tokens {
        access: Secret::new("a"),
        expires_at: 0,
        refresh: Secret::new("r"),
    };
    let discarded = coach_sync::strava::discard(&servers, &application(), &tokens);
    let Err(PlatformError::Offline(said)) = discarded else {
        panic!("{discarded:?}");
    };
    assert!(said.starts_with("192.0.2.1 is refused"), "{said}");
}

/// Where the sign-in page at `url` would send the browser, with these further values.
fn redirect_of(url: &str, further: &str) -> String {
    let query = url.split_once('?').unwrap().1;
    let value = |name| strava_stand_in::value_of(query, name).unwrap();
    format!(
        "{}?state={}{further}",
        value("redirect_uri"),
        value("state")
    )
}

fn finish_with(stand: &Stand, further: &'static str) -> Result<(), SignInError> {
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let back = redirect_of(sign_in.url(), further);
    let browser = std::thread::spawn(move || browse(&back));
    let done = sign_in.finish(&AtomicBool::new(false)).map(drop);
    assert_eq!(browser.join().unwrap().0, 200);
    done
}

#[test]
fn a_sign_in_asks_for_uploading_and_exchanges_the_code() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    assert!(url.contains("response_type=code"));
    assert!(url.contains("scope=activity%3Awrite&"));
    assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A"));
    assert!(!url.contains(CLIENT_SECRET));
    let browser = std::thread::spawn({
        let url = url.clone();
        move || agree(&url)
    });
    let signed_in = sign_in.finish(&AtomicBool::new(false)).unwrap();
    let tokens = signed_in.tokens;
    assert_eq!(signed_in.athlete_id.as_deref(), Some("900"));
    assert_eq!(signed_in.scope.as_deref(), Some("read,activity:write"));
    assert_eq!(tokens.access.reveal(), format!("{ACCESS}1"));
    let (status, page) = browser.join().unwrap();
    assert_eq!(status, 200);
    for name in ["Strava", "strava", "Coach", "coach"] {
        assert!(!page.contains(name), "{page}");
    }
    assert_eq!(page.matches("<p>").count(), 2);
    let exchange = &stand.asked("POST /oauth/token")[0];
    assert_eq!(exchange.form("code").as_deref(), Some(CODE));
    assert_eq!(
        exchange.form("grant_type").as_deref(),
        Some("authorization_code")
    );
}

#[test]
fn what_is_not_the_answer_changes_nothing_and_both_addresses_of_localhost_listen() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let back = redirect_of(sign_in.url(), &format!("&code={CODE}"));
    let port = back
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    let browser = std::thread::spawn(move || {
        for path in [
            "/",
            "/favicon.ico",
            "/strava",
            "/strava?x=1",
            "/other?code=1",
        ] {
            assert_eq!(
                browse(&format!("http://127.0.0.1:{port}{path}")).0,
                404,
                "{path}"
            );
        }
        // A connection that says nothing holds nothing up.
        let silent = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        let at_six = TcpStream::connect(format!("[::1]:{port}"));
        if std::net::TcpListener::bind("[::1]:0").is_ok() {
            assert!(at_six.is_ok(), "localhost may be ::1");
        }
        drop(at_six);
        assert_eq!(browse(&back).0, 200);
        drop(silent);
        port
    });
    // Without a `scope` in the answer the link stands: a lack would show at an upload.
    sign_in.finish(&AtomicBool::new(false)).unwrap();
    let port = browser.join().unwrap();
    // Nothing listens after.
    assert!(TcpStream::connect(format!("127.0.0.1:{port}")).is_err());
}

#[test]
fn what_stands_in_the_way_of_a_sign_in_is_told() {
    let stand = Stand::new();
    assert_eq!(
        finish_with(&stand, "&error=access_denied"),
        Err(SignInError::Denied)
    );
    assert_eq!(
        finish_with(&stand, "&code=PLANTEDcode&scope=read"),
        Err(SignInError::ScopeMissing)
    );
    for wrong in [
        "http://x/strava?code=PLANTEDcode",
        "?state=other&code=PLANTEDcode",
    ] {
        let mut setup = stand.setup();
        setup.timing.sign_in = Duration::from_millis(300);
        let sign_in = SignIn::begin(setup, application()).unwrap();
        let back = redirect_of(sign_in.url(), "");
        let to = back.split('?').next().unwrap();
        let query = wrong.split_once('?').unwrap().1;
        let to = format!("{to}?{query}");
        let stranger = std::thread::spawn(move || browse(&to));
        // Not the answer to this sign-in: it goes on waiting.
        assert_eq!(
            sign_in.finish(&AtomicBool::new(false)).map(drop),
            Err(SignInError::TimedOut)
        );
        assert_eq!(stranger.join().unwrap().0, 404);
    }
    assert_eq!(
        finish_with(&stand, "&code=wrong"),
        Err(SignInError::Platform(PlatformError::Refused(
            "Bad Request".to_owned()
        )))
    );
    // None of them asked for tokens, but the last.
    assert_eq!(stand.asked("POST /oauth/token").len(), 1);
}

#[test]
fn a_sign_in_can_be_called_off_and_ends_by_itself() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let done = scope.spawn(|| sign_in.finish(&cancel).map(drop));
        std::thread::sleep(Duration::from_millis(50));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(done.join().unwrap(), Err(SignInError::Cancelled));
    });
    let mut setup = stand.setup();
    setup.timing.sign_in = Duration::from_millis(50);
    let sign_in = SignIn::begin(setup, application()).unwrap();
    assert_eq!(
        sign_in.finish(&AtomicBool::new(false)).map(drop),
        Err(SignInError::TimedOut)
    );
    assert!(stand.asked("POST /oauth/token").is_empty());
}

#[test]
fn codes_that_cannot_be_codes_are_refused_without_being_repeated() {
    for (id, code) in [
        ("x", "abc"),
        ("", "abc"),
        ("1", ""),
        ("1", "a b"),
        ("1", "é"),
    ] {
        let error = Application::new(id, &Secret::new(code)).unwrap_err();
        assert!(
            code.is_empty() || !error.to_string().contains(code),
            "{error}"
        );
    }
    let empty = |id, code| {
        Application::new(id, &Secret::new(code))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(empty(" ", "abc"), "Type the Client ID.");
    assert_eq!(empty("1", "  "), "Type the Client Secret.");
    assert_eq!(empty("", ""), "Type the Client ID.");
    let spaced = Application::new(" 12 ", &Secret::new(" abc ")).unwrap();
    assert_eq!(spaced.client_id(), "12");
    assert_eq!(spaced.client_secret().reveal(), "abc");
}
