//! The first real sign-in and upload to Strava, run by hand by the one who is allowed to,
//! and never by the usual tests. It is here and not beside the client's tests because the
//! ride it uploads is recorded and written by the app's own code.
//!
//! A test run reaches no other computer (`coach_sync::net`); the command clears that openly.
//!
//! ```text
//! COACH_LOOPBACK_ONLY=0 COACH_REAL_STRAVA=1 STRAVA_CLIENT_ID=... STRAVA_CLIENT_SECRET=... \
//!     cargo test -p coach-app-core --test real_strava -- \
//!     --ignored --exact the_first_real_upload --nocapture
//! ```
//!
//! In order: the sign-in (a person agrees in the browser, within five minutes), one upload of
//! a few minutes ridden on simulated devices in The Hairpins, seen as the rider's settings on
//! Strava say, and one renewal of the tokens. Then:
//!
//! - `COACH_REAL_STRAVA_REVOKE=1` takes the access back at the end. Without it the link stays
//!   at Strava.
//! - `COACH_REAL_STRAVA_KEEP=<directory>` keeps the tokens and the ride there. A second run
//!   with it signs in and uploads nothing, and only renews; with `COACH_REAL_STRAVA_AGAIN=1`
//!   it uploads the same ride once more, to show what Strava makes of it. The directory
//!   holds tokens: delete it after.
//!
//! Neither a secret, a code nor a token is printed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command as Program, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_sync::platform::{PlatformError, Pushed, RideUpload, SyncTarget as _};
use coach_sync::secret::Secret;
use coach_sync::strava::sign_in::SignIn;
use coach_sync::strava::{Application, Setup, Strava, TokenKeeper, Tokens, activity_page};
use common::Bench;
use serde_json::{Value, json};

const RIDDEN: Duration = Duration::from_secs(6 * 60);
/// How often an upload that is still being processed is looked at again, and how long apart.
const ROUNDS: u32 = 12;
const BETWEEN: Duration = Duration::from_secs(5);

struct Steps(Instant);

impl Steps {
    fn say(&self, line: &str) {
        println!("[{:6.1} s] {line}", self.0.elapsed().as_secs_f64());
    }
}

/// An answer about an upload, as it came.
fn heard(status: u16, body: &str) {
    println!("    Strava answered {status}: {body}");
}

fn setup() -> Setup {
    Setup {
        heard: Some(heard),
        ..Setup::default()
    }
}

fn is_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1")
}

/// What is kept between two runs.
struct Kept {
    folder: PathBuf,
}

impl Kept {
    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let next = self.folder.join(format!("{name}.tmp"));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&next)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(next, self.folder.join(name))
    }

    fn json(&self, name: &str) -> Option<Value> {
        let bytes = fs::read(self.folder.join(name)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn tokens(&self) -> Option<Tokens> {
        let kept = self.json("tokens.json")?;
        Some(Tokens {
            access: Secret::new(kept["access"].as_str()?),
            expires_at: kept["expires_at"].as_i64()?,
            refresh: Secret::new(kept["refresh"].as_str()?),
        })
    }
}

impl TokenKeeper for Kept {
    fn keep(&self, tokens: &Tokens) -> io::Result<()> {
        let kept = json!({
            "access": tokens.access.reveal(),
            "expires_at": tokens.expires_at,
            "refresh": tokens.refresh.reveal(),
        });
        self.write("tokens.json", kept.to_string().as_bytes())
    }

    fn refused(&self) {}
}

fn application() -> Application {
    let value = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let secret = Secret::new(value("STRAVA_CLIENT_SECRET"));
    Application::new(&value("STRAVA_CLIENT_ID"), &secret).expect("these are not two codes")
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Step 1: a person agrees in the browser.
fn sign_in(steps: &Steps) -> Tokens {
    steps.say("1. Sign in");
    let sign_in = SignIn::begin(setup(), application()).expect("nothing can listen");
    let url = sign_in.url().to_owned();
    let port = url
        .split_once("localhost%3A")
        .and_then(|(_, rest)| rest.split_once("%2F"))
        .map_or("?", |(port, _)| port);
    steps.say(&format!("Listening on the loopback address, port {port}."));
    steps.say("Open this in your browser and agree, within five minutes:");
    println!("{url}");
    for opener in ["xdg-open", "open"] {
        let opened = Program::new(opener)
            .arg(&url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if opened.is_ok() {
            break;
        }
    }
    let signed_in = sign_in.finish(&AtomicBool::new(false));
    let signed_in = signed_in.unwrap_or_else(|error| panic!("the sign-in: {error:?}"));
    let scope = signed_in.scope.as_deref().unwrap_or("not told");
    steps.say(&format!("Signed in. Scopes granted: {scope}."));
    signed_in.tokens
}

/// What is sent of one ride.
struct Sent {
    external_id: String,
    name: String,
    description: String,
    file: Vec<u8>,
}

/// Rides The Hairpins on simulated devices and has the app make it ready, as for an upload
/// by hand: the same file and words as it sends itself.
async fn ridden() -> Sent {
    let bench = Bench::with(|root, options| {
        let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/world/worlds");
        options.worlds = Some(worlds);
        let downloads = root.path().join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        options.downloads = Some(downloads);
        // Not the bench's fixed day: two runs are not one ride to Strava.
        let day = jiff::Zoned::now().date().yesterday().unwrap();
        options.clock = common::clock(day);
    });
    bench.set_rider(220).await;
    bench.connect().await;
    let send = async |command: Value| {
        let command: Command = serde_json::from_value(command).unwrap();
        bench.app.dispatch(command).await.unwrap();
    };
    send(json!({"choose": {"ride": "free"}})).await;
    send(json!({"choose_place": {"place": {"world": "hairpins"}}})).await;
    send(json!({"start_ride": null})).await;
    bench.ride_for(RIDDEN).await;
    bench.app.act(RideAction::Save);
    let id = bench.end().await.ride.unwrap();
    send(json!({"prepare_strava_post": {"ride_id": id}})).await;
    let area = serde_json::from_value(json!("strava_post")).unwrap();
    let state = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    let post = &state["state"]["strava_post"]["post"];
    let text = |name: &str| {
        post[name]
            .as_str()
            .expect("the ride was not made ready")
            .to_owned()
    };
    let sent = Sent {
        external_id: format!("ride-{id}"),
        name: text("title"),
        description: text("description"),
        file: fs::read(text("file_path")).unwrap(),
    };
    bench.app.close().await;
    sent
}

/// What the file holds, to compare with what Strava shows. Returns how many places it has,
/// and its climb in metres.
fn describe(steps: &Steps, sent: &Sent) -> (usize, u16) {
    use rustyfit::profile::mesgdef::{Record, Session};
    use rustyfit::profile::typedef::MesgNum;
    let mut rest = &*sent.file;
    let fit = rustyfit::Decoder::new().decode(&mut rest).unwrap().unwrap();
    let degrees = |value: i32| f64::from(value) * 180.0 / f64::from(1_u32 << 31);
    let mut records = 0;
    let mut places = Vec::new();
    let mut session = String::new();
    let mut climb = 0;
    for message in &fit.messages {
        if message.num == MesgNum::SESSION {
            let message = Session::from(message);
            climb = message.total_ascent;
            session = format!(
                "sport {:?}, sub-sport {:?}, total climb {} m",
                message.sport, message.sub_sport, message.total_ascent
            );
        } else if message.num == MesgNum::RECORD {
            let record = Record::from(message);
            records += 1;
            if record.position_lat != i32::MAX {
                places.push((degrees(record.position_lat), degrees(record.position_long)));
            }
        }
    }
    let place = |at: Option<&(f64, f64)>| {
        at.map_or_else(
            || "none".to_owned(),
            |(lat, lon)| format!("{lat:.2}, {lon:.2}"),
        )
    };
    steps.say(&format!("The file: {records} records; {session}."));
    steps.say(&format!(
        "{} with a position; first {}; last {}.",
        places.len(),
        place(places.first()),
        place(places.last())
    ));
    println!("Title: {}\nDescription:\n{}", sent.name, sent.description);
    (places.len(), climb)
}

/// Uploads it and asks until it is there or refused. The activity's id, once it is there.
fn upload(steps: &Steps, strava: &Strava, sent: &Sent) -> Option<String> {
    let ride = RideUpload {
        external_id: &sent.external_id,
        name: &sent.name,
        description: &sent.description,
        file: &sent.file,
        session: None,
        is_virtual: true,
    };
    let mut pushed = strava.push_ride(&ride);
    for _ in 0..ROUNDS {
        match &pushed {
            Ok(Pushed::Underway(upload)) => {
                steps.say(&format!("Upload {upload} is being processed."));
                std::thread::sleep(BETWEEN);
                pushed = strava.ride_underway(upload);
            }
            _ => break,
        }
    }
    match pushed {
        Ok(Pushed::Arrived(arrived)) => {
            let known = if arrived.was_known {
                " (Strava had it already)"
            } else {
                ""
            };
            let page = arrived.id.as_deref().and_then(activity_page);
            let page = page.unwrap_or_else(|| "with an activity it does not name".to_owned());
            steps.say(&format!("It is there{known}: {page}"));
            return arrived.id;
        }
        Ok(Pushed::Underway(upload)) => {
            steps.say(&format!("Upload {upload} is still being processed."));
        }
        Err(PlatformError::Refused(why)) => steps.say(&format!("Strava did not take it: {why}")),
        Err(error) => steps.say(&format!("The upload failed: {error}")),
    }
    None
}

#[test]
#[ignore = "asks the real Strava: by hand only"]
fn the_first_real_upload() {
    assert!(
        is_on("COACH_REAL_STRAVA"),
        "set COACH_REAL_STRAVA=1 to ask the real Strava"
    );
    let steps = Steps(Instant::now());
    let temporary = tempfile::tempdir().unwrap();
    let named = std::env::var_os("COACH_REAL_STRAVA_KEEP").map(PathBuf::from);
    let folder = named.unwrap_or_else(|| temporary.path().to_owned());
    fs::create_dir_all(&folder).unwrap();
    let kept = Arc::new(Kept { folder });
    let kept_tokens = kept.tokens();
    let is_first = kept.json("ride.json").is_none();
    let tokens = kept_tokens.unwrap_or_else(|| {
        let tokens = sign_in(&steps);
        kept.keep(&tokens).expect("the tokens could not be written");
        tokens
    });
    let strava = Strava::new(
        setup(),
        application(),
        tokens,
        false,
        Arc::clone(&kept) as _,
        Arc::new(now),
    );

    let is_again = !is_first && is_on("COACH_REAL_STRAVA_AGAIN");
    if is_first || is_again {
        steps.say("2. Upload one ride");
        let sent = if is_first {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .start_paused(true)
                .build()
                .unwrap();
            let sent = runtime.block_on(ridden());
            let words = json!({
                "external_id": sent.external_id,
                "name": sent.name,
                "description": sent.description,
            });
            kept.write("ride.json", words.to_string().as_bytes())
                .unwrap();
            kept.write("ride.fit", &sent.file).unwrap();
            sent
        } else {
            let words = kept.json("ride.json").expect("no ride was kept");
            let text = |name: &str| words[name].as_str().unwrap().to_owned();
            Sent {
                external_id: text("external_id"),
                name: text("name"),
                description: text("description"),
                file: fs::read(kept.folder.join("ride.fit")).expect("no ride was kept"),
            }
        };
        describe(&steps, &sent);
        steps.say("Uploading, seen as your settings on Strava say.");
        if let Some(activity) = upload(&steps, &strava, &sent) {
            let words = json!({ "id": activity });
            kept.write("activity.json", words.to_string().as_bytes())
                .expect("the activity could not be kept");
        }
        steps.say("The upload is done with.");
    }

    steps.say("3. Renew the tokens");
    let before = kept.tokens().expect("no tokens are kept");
    match strava.renew() {
        Ok(()) => {
            let after = kept.tokens().expect("no tokens are kept");
            let hours = (after.expires_at - now()) as f64 / 3600.0;
            let changed = |is: bool| if is { "a new one" } else { "the same" };
            steps.say(&format!(
                "Renewed. Access token: {}; refresh token: {}; good for {hours:.1} hours.",
                changed(after.access != before.access),
                changed(after.refresh != before.refresh)
            ));
        }
        Err(error) => steps.say(&format!("The renewal failed: {error}")),
    }

    if is_on("COACH_REAL_STRAVA_REVOKE") {
        steps.say("4. Take the access back");
        match strava.revoke() {
            Ok(()) => steps.say("Strava took it back."),
            Err(error) => steps.say(&format!("Taking it back failed: {error}")),
        }
    } else {
        steps.say("The access is not taken back: Strava's settings show the application.");
    }
}

/// The part that asks nobody: the ride the run by hand would upload is what it says it is.
#[test]
fn the_ride_for_the_real_upload_is_of_a_world_with_places() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    let sent = runtime.block_on(ridden());
    let steps = Steps(Instant::now());
    let (places, climb) = describe(&steps, &sent);
    assert!(places > 300, "{places}");
    assert!(climb > 0);
    assert!(sent.name.contains("The Hairpins"), "{}", sent.name);
}
