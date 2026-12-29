//! The client of Strava as somebody who did not write it tried to break it: strangers at the
//! listener, answers that hold secrets, tokens that will not be renewed. Against the stand-in.
//!
//! A test that is ignored shows a fault, and says which.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod strava_stand_in;

use std::io::{self, Read as _, Write as _};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_sync::platform::{Pushed, RideUpload, SyncTarget as _};
use coach_sync::strava::sign_in::{SignIn, SignInError};
use coach_sync::strava::{Application, Strava, TokenKeeper, Tokens};
use strava_stand_in::{
    ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, Forced, REFRESH, Stand, agree, answer, browse, secret,
    value_of,
};

const SECRETS: [&str; 4] = [CLIENT_SECRET, ACCESS, REFRESH, CODE];
const NOW: i64 = 1_800_000_000;

fn application() -> Application {
    Application::new(CLIENT_ID, &secret()).unwrap()
}

#[derive(Default)]
struct Keeper(Mutex<Vec<Tokens>>);

impl TokenKeeper for Keeper {
    fn keep(&self, tokens: &Tokens) -> io::Result<()> {
        self.0.lock().unwrap().push(tokens.clone());
        Ok(())
    }

    fn refused(&self) {}
}

fn linked(stand: &Stand) -> (Strava, Arc<Keeper>) {
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    let browser = std::thread::spawn(move || agree(&url));
    let tokens = sign_in.finish(&AtomicBool::new(false)).unwrap().tokens;
    browser.join().unwrap();
    let keeper = Arc::new(Keeper::default());
    let strava = Strava::new(
        stand.setup(),
        application(),
        tokens,
        false,
        Arc::clone(&keeper) as _,
        Arc::new(|| NOW),
    );
    (strava, keeper)
}

fn ride(external_id: &str) -> RideUpload<'_> {
    RideUpload {
        external_id,
        name: "A ride",
        description: "",
        file: b"not really a FIT file",
        session: None,
        is_virtual: true,
        audience: None,
    }
}

fn assert_no_secret(what: &str, text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret} in {what}: {text}");
    }
}

/// Where the browser would come back to, without anything after the path.
fn place_of(url: &str) -> (String, String) {
    let query = url.split_once('?').unwrap().1;
    (
        value_of(query, "redirect_uri").unwrap(),
        value_of(query, "state").unwrap(),
    )
}

/// The first bytes of what the listener at `place` says to a request that is written so.
fn say(place: &str, request: &str) -> String {
    let host = place.strip_prefix("http://").unwrap();
    let host = host.split_once('/').unwrap().0;
    let mut stream = TcpStream::connect(host).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

#[test]
#[ignore = "a fault: whoever finds the port ends the sign-in, with an answer that is not for it"]
fn a_strangers_answer_does_not_end_the_sign_in() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    let (place, _) = place_of(&url);
    let browser = std::thread::spawn(move || {
        // A page in the rider's browser, or another program.
        browse(&format!("{place}?error=access_denied"));
        browse(&format!("{place}?state=guessed&code=theirs"));
        agree(&url)
    });
    let done = sign_in.finish(&AtomicBool::new(false));
    let _ = browser.join();
    assert_eq!(done.map(drop), Ok(()));
}

#[test]
fn a_strangers_code_is_never_exchanged() {
    let stand = Stand::new();
    for query in [
        "code=theirs",
        "state=&code=theirs",
        "state=guessed&code=theirs",
        "code=theirs&scope=activity%3Awrite",
    ] {
        let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
        let (place, _) = place_of(sign_in.url());
        let browser = std::thread::spawn(move || browse(&format!("{place}?{query}")));
        let done = sign_in.finish(&AtomicBool::new(false)).map(drop);
        assert_eq!(done, Err(SignInError::Mismatch), "{query}");
        browser.join().unwrap();
    }
    assert!(stand.asked("POST /oauth/token").is_empty());
}

#[test]
fn the_state_is_another_each_time() {
    let stand = Stand::new();
    let states: Vec<String> = (0..20)
        .map(|_| place_of(SignIn::begin(stand.setup(), application()).unwrap().url()).1)
        .collect();
    let distinct: std::collections::BTreeSet<_> = states.iter().collect();
    assert_eq!(distinct.len(), states.len());
    assert!(states.iter().all(|state| state.len() == 32));
}

#[test]
fn the_listener_answers_the_one_request_and_tells_nothing() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    let (place, state) = place_of(&url);
    let strangers = std::thread::spawn({
        let (place, state) = (place.clone(), state.clone());
        move || {
            let good = format!("/strava?state={state}&code={CODE}");
            let mut heard = Vec::new();
            for request in [
                format!("POST {good} HTTP/1.1\r\n\r\n"),
                format!("OPTIONS {good} HTTP/1.1\r\nOrigin: http://x\r\n\r\n"),
                format!("HEAD {good} HTTP/1.1\r\n\r\n"),
                format!("GET /../strava?state={state}&code={CODE} HTTP/1.1\r\n\r\n"),
                format!("GET http://localhost{good} HTTP/1.1\r\n\r\n"),
                "GET /strava.json HTTP/1.1\r\n\r\n".to_owned(),
                "\r\n\r\n".to_owned(),
                "GET\r\n\r\n".to_owned(),
                format!("GET /{} HTTP/1.1\r\n\r\n", "x".repeat(40_000)),
                "GET /strava?code=%zz%4 HTTP/1.1\r\nno end".to_owned(),
            ] {
                // The last says no more: the listener does not wait for it for ever.
                if request.ends_with("no end") {
                    let host = place.strip_prefix("http://").unwrap();
                    let host = host.split_once('/').unwrap().0;
                    let mut stream = TcpStream::connect(host).unwrap();
                    stream.write_all(request.as_bytes()).unwrap();
                    drop(stream);
                } else {
                    heard.push(say(&place, &request));
                }
            }
            let page = agree(&url);
            (heard, page)
        }
    });
    sign_in.finish(&AtomicBool::new(false)).unwrap();
    let (heard, (status, page)) = strangers.join().unwrap();
    for answer in &heard {
        assert!(!answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert!(!answer.contains(&state), "{answer}");
        assert!(
            !answer.to_lowercase().contains("access-control"),
            "{answer}"
        );
    }
    assert_eq!(status, 200);
    assert_no_secret("the page", &page);
    assert!(!page.contains(&state));
}

/// Many silent connections: a browser opens some in advance, a stranger as many as he likes.
#[test]
fn connections_that_say_nothing_hold_nothing_up() {
    let stand = Stand::new();
    let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
    let url = sign_in.url().to_owned();
    let (place, _) = place_of(&url);
    let browser = std::thread::spawn(move || {
        let host = place.strip_prefix("http://").unwrap();
        let host = host.split_once('/').unwrap().0.to_owned();
        let silent: Vec<_> = (0..60)
            .map(|_| TcpStream::connect(&host).unwrap())
            .collect();
        let started = std::time::Instant::now();
        agree(&url);
        drop(silent);
        started.elapsed()
    });
    sign_in.finish(&AtomicBool::new(false)).unwrap();
    assert!(browser.join().unwrap() < Duration::from_secs(3));
}

#[test]
fn a_silent_sign_in_ends_in_its_time_though_strangers_talk() {
    let stand = Stand::new();
    let mut setup = stand.setup();
    setup.timing.sign_in = Duration::from_millis(400);
    let sign_in = SignIn::begin(setup, application()).unwrap();
    let (place, _) = place_of(sign_in.url());
    let is_over = Arc::new(AtomicBool::new(false));
    let talks = std::thread::spawn({
        let is_over = Arc::clone(&is_over);
        let place = place.clone();
        move || {
            let host = place
                .strip_prefix("http://")
                .unwrap()
                .split_once('/')
                .unwrap()
                .0
                .to_owned();
            while !is_over.load(Ordering::Relaxed) {
                if let Ok(mut stream) = TcpStream::connect(&host) {
                    let _ = stream.write_all(b"GET / HTTP/1.1\r\n\r\n");
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            host
        }
    });
    let started = std::time::Instant::now();
    let done = sign_in.finish(&AtomicBool::new(false)).map(drop);
    assert_eq!(done, Err(SignInError::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(3));
    is_over.store(true, Ordering::Relaxed);
    let host = talks.join().unwrap();
    assert!(TcpStream::connect(host).is_err(), "nothing listens after");
}

/// What Strava could answer with a secret in it: an error in our words, never its.
#[test]
fn an_answer_with_secrets_in_it_is_not_repeated() {
    let stand = Stand::new();
    let bodies = [
        format!(r#"{{"access_token":["{ACCESS}x"],"refresh_token":"{REFRESH}x","expires_at":1}}"#),
        format!(
            r#"{{"access_token":"{ACCESS}x","refresh_token":"{REFRESH}x","expires_at":"{ACCESS}"}}"#
        ),
        format!(r#"{{"access_token":"{ACCESS}x","refresh_token":{{"{REFRESH}x":1}}}}"#),
        format!("{ACCESS}x"),
    ];
    for body in &bodies {
        stand.force("POST /oauth/token", answer(200, body));
        let sign_in = SignIn::begin(stand.setup(), application()).unwrap();
        let url = sign_in.url().to_owned();
        let browser = std::thread::spawn(move || agree(&url));
        let error = sign_in.finish(&AtomicBool::new(false)).unwrap_err();
        browser.join().unwrap();
        assert_no_secret("an error", &format!("{error:?}"));
    }
    let (strava, _) = linked(&stand);
    for body in &bodies {
        stand.force("POST /oauth/token", answer(200, body));
        let error = strava.renew().unwrap_err();
        assert_no_secret("an error", &format!("{error:?} {error}"));
    }
}

#[test]
#[ignore = "a fault: what the token address says of a refusal is repeated, whatever is in it"]
fn what_the_token_address_says_is_not_repeated() {
    let stand = Stand::new();
    let (strava, _) = linked(&stand);
    let body = format!(r#"{{"message":"bad value {REFRESH}1 for refresh_token"}}"#);
    stand.force("POST /oauth/token", answer(422, &body));
    let error = strava.renew().unwrap_err();
    // This text goes into the store and to the screen as the reason of a ride.
    assert_no_secret("an error", &format!("{error:?} {error}"));
}

#[test]
fn many_at_once_renew_once_and_use_the_new_token() {
    let stand = Stand::new();
    let (strava, keeper) = linked(&stand);
    stand.voids_access();
    std::thread::scope(|scope| {
        for number in 0..8 {
            let strava = &strava;
            scope.spawn(move || {
                let id = format!("ride-{number}");
                assert!(matches!(
                    strava.push_ride(&ride(&id)).unwrap(),
                    Pushed::Underway(_)
                ));
            });
        }
    });
    // The sign-in, and one renewal: one more would have voided the refresh token of another.
    assert_eq!(stand.asked("POST /oauth/token").len(), 2);
    assert_eq!(stand.activities(), 8);
    let kept = keeper.0.lock().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        Some(kept[0].refresh.reveal().to_owned()),
        stand.refresh_token()
    );
}

/// A renewal whose answer is lost has voided the old refresh token: the link is told as
/// refused, and is not hammered.
#[test]
fn a_renewal_whose_answer_is_lost_ends_in_a_refusal_and_not_in_a_loop() {
    let stand = Stand::new();
    let (strava, _) = linked(&stand);
    stand.voids_access();
    stand.force("POST /oauth/token", Forced::Silence);
    assert!(strava.push_ride(&ride("ride-1")).is_err());
    assert!(
        strava.trouble().is_none(),
        "it may only have been the network"
    );
    // Strava has renewed it: ours is void.
    stand.voids_all();
    assert!(strava.push_ride(&ride("ride-1")).is_err());
    assert!(strava.trouble().is_some());
    let asked = stand.requests().len();
    for _ in 0..5 {
        assert!(strava.push_ride(&ride("ride-1")).is_err());
        assert!(strava.renew().is_err());
    }
    assert_eq!(stand.requests().len(), asked);
}

/// Only these headers and forms, and no address, have a secret in them.
#[test]
fn a_secret_is_only_where_the_protocol_has_it() {
    let stand = Stand::new();
    let (strava, _) = linked(&stand);
    stand.voids_access();
    let upload = match strava.push_ride(&ride("ride-1")).unwrap() {
        Pushed::Underway(upload) => upload,
        Pushed::Arrived(sent) => panic!("{sent:?}"),
    };
    strava.ride_underway(&upload).unwrap();
    strava.revoke().unwrap();
    for request in stand.requests() {
        let line = format!("{} {}?{}", request.method, request.path, request.query);
        assert_no_secret("an address", &line);
        let is_of_sign_in = request.path.starts_with("/oauth/");
        if !is_of_sign_in {
            assert_no_secret("a body", &request.text());
            let others: Vec<&str> = request
                .headers
                .lines()
                .filter(|line| !line.to_lowercase().starts_with("authorization:"))
                .collect();
            assert_no_secret("a header", &others.join("\n"));
        }
    }
    assert_no_secret("a client", &format!("{strava:?}"));
}
