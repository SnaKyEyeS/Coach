//! The client against a server of our own: what is asked, and what is made of the
//! answers. The answers have the shapes of real ones and made-up values.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::model::{PlannedSession, ProfileValue, RiderOn, Sex};
use coach_core::units::{Bpm, Watts};
use coach_core::workout::{Step, Target, Workout};
use coach_sync::intervals_icu::{Account, IntervalsIcu};
use coach_sync::platform::{
    ActivityContent, ActivitySource as _, PlatformError, RideUpload, RiderSource as _, SessionRef,
    SessionSource as _, SessionUpload, SyncTarget as _,
};
use jiff::civil::date;

const KEY: &str = "not-a-real-key";
/// "API_KEY:not-a-real-key" in base 64.
const LOGIN: &str = "Basic QVBJX0tFWTpub3QtYS1yZWFsLWtleQ==";

#[derive(Debug, Clone)]
struct Request {
    line: String,
    headers: String,
    body: Vec<u8>,
}

/// A server that gives the answers it was told, in order, and keeps the questions.
struct Server {
    address: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Server {
    /// Each answer is a status line without the version, further headers, and a body.
    fn new(answers: &[(&str, &str, &str)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&requests);
        let answers: Vec<String> = answers
            .iter()
            .map(|(status, headers, body)| {
                format!(
                    "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
                    body.len()
                )
            })
            .collect();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                kept.lock().unwrap().push(read(&mut stream));
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        Self { address, requests }
    }

    fn client(&self) -> IntervalsIcu {
        IntervalsIcu::at(&self.address, &Account::new("i7", KEY).unwrap())
    }

    fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    fn lines(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .map(|request| request.line)
            .collect()
    }
}

fn read(stream: &mut TcpStream) -> Request {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "the request ended in its head");
        bytes.extend_from_slice(&buffer[..count]);
    };
    let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
    let (line, headers) = head.split_once("\r\n").unwrap();
    let length = headers
        .lines()
        .find_map(|h| {
            h.to_lowercase()
                .strip_prefix("content-length:")?
                .trim()
                .parse()
                .ok()
        })
        .unwrap_or(0_usize);
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length {
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "the request ended in its body");
        body.extend_from_slice(&buffer[..count]);
    }
    Request {
        line: line.trim_end_matches(" HTTP/1.1").to_owned(),
        headers: headers.to_owned(),
        body,
    }
}

const OK: &str = "200 OK";

fn json(body: &str) -> (&str, &'static str, &str) {
    (OK, "Content-Type: application/json\r\n", body)
}

#[test]
fn the_rider_is_read_and_nothing_more_than_him() {
    let answer = r#"{
        "id": "i7", "email": "someone@example.org", "icu_api_key": "TOP-SECRET", "weight": 71.0,
        "icu_weight": 70.5, "sex": "F", "icu_resting_hr": null, "icu_date_of_birth": "1990-02-03",
        "sportSettings": [
            {"types": ["Run"], "ftp": 300, "lthr": 170},
            {"types": ["Ride", "VirtualRide"], "ftp": 240, "indoor_ftp": 230, "lthr": 160, "max_hr": 185,
             "power_zones": [55, 75, 90, 105, 120, 150, 999], "hr_zones": [130, 143, 150, 160, 165, 170, 185],
             "power_zone_names": ["a", "b"]}
        ]}"#;
    let server = Server::new(&[json(answer)]);
    let rider = server.client().rider().unwrap();
    assert!(!format!("{rider:?}").contains("SECRET"));
    let request = &server.requests()[0];
    assert_eq!(request.line, "GET /api/v1/athlete/i7");
    let headers = request.headers.to_lowercase();
    assert!(request.headers.contains(LOGIN), "{headers}");
    assert!(headers.contains("user-agent: coach/"));

    assert_eq!((rider.ftp_w, rider.indoor_ftp_w), (Some(240), Some(230)));
    assert_eq!(
        (rider.weight_kg, rider.birth_year, rider.sex),
        (Some(70.5), Some(1990), Some(Sex::Female))
    );
    assert_eq!(
        (
            rider.threshold_heart_rate,
            rider.max_heart_rate,
            rider.resting_heart_rate
        ),
        (Some(160), Some(185), None)
    );
    let zones = rider.heart_rate_zones.clone().unwrap();
    assert_eq!(zones.upper_percent, [81.0, 89.0, 94.0, 100.0, 103.0, 106.0]);
    // Every bound is still in its zone, and two beats above it in the next.
    for (zone, bpm) in [130.0, 143.0, 150.0, 160.0, 165.0, 170.0]
        .into_iter()
        .enumerate()
    {
        assert_eq!(zones.index_of(bpm, Bpm(160)), zone, "{bpm}");
        assert_eq!(zones.index_of(bpm + 2.0, Bpm(160)), zone + 1, "{bpm} + 2");
    }

    // Only what is different is put to the rider.
    let own = RiderOn {
        ftp: Some(Watts(240)),
        weight_kg: Some(72.0),
        max_heart_rate: Some(Bpm(185)),
        ..RiderOn::default()
    };
    let differences = rider.differences(&own);
    assert!(differences.contains(&ProfileValue::Weight(70.5)));
    assert!(differences.contains(&ProfileValue::IndoorFtp(Some(230))));
    assert!(!differences.iter().any(|value| matches!(
        value,
        ProfileValue::Ftp(_) | ProfileValue::MaxHeartRate(_) | ProfileValue::PowerZones(_)
    )));
}

#[test]
fn activities_from_strava_are_known_to_be_withheld() {
    let answer = r#"[
        {"id": "21000000001", "icu_athlete_id": "i7", "start_date_local": "2026-12-23T16:49:38",
         "source": "STRAVA", "_note": "STRAVA activities are not available via the API"},
        {"id": "i55", "start_date_local": "2026-12-21T09:00:00", "source": "UPLOAD", "name": "Sweet spot",
         "elapsed_time": 3610, "distance": 30500.5, "icu_training_load": 62, "external_id": "coach-ride-1", "extra": [1]},
        {"id": "i56", "start_date_local": "2026-12-20T09:00:00", "type": "Run", "name": "Run"},
        {"id": "i57", "start_date_local": "2026-12-19T09:00:00", "type": "GravelRide"}
    ]"#;
    let server = Server::new(&[json(answer)]);
    let activities = server
        .client()
        .activities(date(2026, 12, 1), date(2026, 12, 24))
        .unwrap();
    assert_eq!(
        server.lines(),
        ["GET /api/v1/athlete/i7/activities?oldest=2026-12-01&newest=2026-12-24T23%3A59%3A59"]
    );
    assert_eq!(
        activities[0].content,
        ActivityContent::Withheld {
            owner: "STRAVA".to_owned()
        }
    );
    assert_eq!(
        activities[0].started_at,
        date(2026, 12, 23).at(16, 49, 38, 0)
    );
    assert_eq!(
        activities[1].content,
        ActivityContent::Open {
            name: "Sweet spot".to_owned(),
            is_ride: true,
            external_id: Some("coach-ride-1".to_owned()),
            elapsed_s: Some(3610),
            distance_m: Some(30_500.5),
            load: Some(62.0),
        }
    );
    let is_ride =
        |content: &ActivityContent| matches!(content, ActivityContent::Open { is_ride: true, .. });
    assert!(!is_ride(&activities[2].content) && is_ride(&activities[3].content));
}

#[test]
fn the_page_of_a_ride_is_only_made_of_what_can_be_an_identifier() {
    let page = coach_sync::intervals_icu::activity_page;
    assert_eq!(
        page("i99").as_deref(),
        Some("https://intervals.icu/activities/i99")
    );
    for wrong in ["", "../settings", "i9?x=1"] {
        assert_eq!(page(wrong), None, "{wrong}");
    }
}

#[test]
fn fitness_is_read_by_day() {
    let answer = r#"[
        {"id": "2026-12-22", "ctl": 18.5, "atl": 24.25, "ctlLoad": 40.0, "atlLoad": 40.0, "weight": null},
        {"id": "2026-12-23", "ctl": null, "atl": null}
    ]"#;
    let server = Server::new(&[json(answer)]);
    let days = server
        .client()
        .fitness(date(2026, 12, 22), date(2026, 12, 23))
        .unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(
        (days[0].fitness, days[0].fatigue, days[0].load),
        (18.5, 24.25, 40.0)
    );
    assert_eq!(
        server.lines(),
        ["GET /api/v1/athlete/i7/wellness?oldest=2026-12-22&newest=2026-12-23"]
    );
}

fn session() -> PlannedSession {
    let step = |s, p| Step::new(Duration::from_secs(s), Target::percent(p));
    let workout = Workout::new("Sweet spot")
        .repeat(3, &[step(600, 90.0).with_cue("Steady"), step(300, 50.0)]);
    PlannedSession::with_workout(date(2026, 12, 26), workout)
}

fn upload<'a>(session: &'a PlannedSession, id: Option<&'a str>) -> SessionUpload<'a> {
    SessionUpload {
        external_id: "coach-session-1",
        id,
        starts_at: None,
        session,
    }
}

/// What the rider has said there of the time of day and of the kind of ride is his.
#[test]
fn a_change_keeps_the_time_of_day_and_the_type_that_are_there() {
    let server = Server::new(&[json(&EVENT.replace("T00:00:00", "T18:30:00")), json(EVENT)]);
    let client = server.client();
    let there = client.session("4711").unwrap().unwrap();
    assert_eq!(there.starts_at.to_string(), "18:30:00");
    let session = PlannedSession::new(date(2026, 12, 27), "Long ride");
    client
        .upsert_session(&SessionUpload {
            starts_at: Some(there.starts_at),
            ..upload(&session, Some("4711"))
        })
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&server.requests()[1].body).unwrap();
    assert_eq!(body["start_date_local"], "2026-12-27T18:30:00");
    assert_eq!(body.get("type"), None, "{body}");
}

const EVENT: &str = r#"{"id": 4711, "start_date_local": "2026-12-26T00:00:00", "category": "WORKOUT",
    "external_id": "coach-session-1", "name": "Sweet spot", "description": "3x", "workout_doc": {"steps": []}}"#;

#[test]
fn a_new_session_is_created_under_our_name_for_it_and_no_uid() {
    let server = Server::new(&[json(EVENT)]);
    let session = session();
    let remote = server
        .client()
        .upsert_session(&upload(&session, None))
        .unwrap();
    assert_eq!(
        (remote.id.as_str(), remote.date),
        ("4711", date(2026, 12, 26))
    );
    let request = &server.requests()[0];
    assert_eq!(request.line, "POST /api/v1/athlete/i7/events");
    assert!(
        request
            .headers
            .to_lowercase()
            .contains("content-type: application/json")
    );
    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "category": "WORKOUT", "type": "Ride", "start_date_local": "2026-12-26T00:00:00",
            "name": "Sweet spot", "description": "3x\n- Steady 10m 90%\n- 5m 50%\n",
            "external_id": "coach-session-1",
        })
    );
}

#[test]
fn an_entry_of_ours_is_known_by_our_name_for_it() {
    // What the queue looks through before it creates one.
    let list = format!("[{{\"id\": 1, \"start_date_local\": \"2026-12-01T00:00:00\"}}, {EVENT}]");
    let server = Server::new(&[json(&list)]);
    let entries = server
        .client()
        .sessions(date(2000, 1, 1), date(2100, 1, 1))
        .unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.external_id.as_deref()).collect();
    assert_eq!(names, [None, Some("coach-session-1")]);
    // Its text is what it would be sent with.
    assert_eq!(
        server.client().text_of(&session()).unwrap(),
        "3x\n- Steady 10m 90%\n- 5m 50%\n"
    );
}

#[test]
fn a_known_session_is_changed_and_a_lost_one_made_anew() {
    let server = Server::new(&[json(EVENT), ("404 Not Found", "", "{}"), json(EVENT)]);
    let client = server.client();
    let mut session = PlannedSession::new(date(2026, 12, 27), "Long ride");
    session.duration_s = Some(7200);
    session.notes = "- eat".to_owned();
    client
        .upsert_session(&upload(&session, Some("4711")))
        .unwrap();
    client
        .upsert_session(&upload(&session, Some("4711")))
        .unwrap();
    assert_eq!(
        server.lines(),
        [
            "PUT /api/v1/athlete/i7/events/4711",
            "PUT /api/v1/athlete/i7/events/4711",
            "POST /api/v1/athlete/i7/events",
        ]
    );
    let body: serde_json::Value = serde_json::from_slice(&server.requests()[2].body).unwrap();
    assert_eq!(
        (&body["moving_time"], &body["description"]),
        (&7200.into(), &"• eat".into())
    );
}

#[test]
fn deleting_is_done_when_it_is_gone() {
    let server = Server::new(&[(OK, "", "{}"), ("404 Not Found", "", ""), json("[]")]);
    let client = server.client();
    let session = |id| SessionRef {
        external_id: "coach-session-1",
        id,
    };
    client.delete_session(&session(Some("4711"))).unwrap();
    client.delete_session(&session(Some("4711"))).unwrap();
    client.delete_session(&session(None)).unwrap();
    assert_eq!(server.lines()[0], "DELETE /api/v1/athlete/i7/events/4711");
    assert!(server.lines()[2].starts_with("GET"));
    // An identifier becomes part of an address only if it is one.
    assert!(matches!(
        client.delete_session(&session(Some("1/../2"))),
        Err(PlatformError::NotUnderstood(_))
    ));
}

#[test]
fn a_ride_goes_as_a_file_in_a_form() {
    let server = Server::new(&[
        (
            "201 Created",
            "",
            r#"{"icu_athlete_id": "i7", "id": "i99", "activities": [{"id": "i99"}]}"#,
        ),
        (OK, "", r#"{"icu_athlete_id": "i7", "activities": []}"#),
    ]);
    let client = server.client();
    let file: Vec<u8> = (0..=255).cycle().take(100_000).collect();
    let ride = RideUpload {
        external_id: "coach-ride-1",
        name: "Over & under",
        description: "",
        file: &file,
        session: Some("4711"),
    };
    let sent = client.push_ride(&ride).unwrap();
    assert_eq!((sent.id.as_deref(), sent.was_known), (Some("i99"), false));
    let again = client.push_ride(&ride).unwrap();
    assert_eq!((again.id, again.was_known), (None, true));
    let request = &server.requests()[0];
    assert_eq!(
        request.line,
        "POST /api/v1/athlete/i7/activities?name=Over%20%26%20under&external_id=coach-ride-1&paired_event_id=4711"
    );
    let boundary = request
        .headers
        .lines()
        .find_map(|h| h.split_once("boundary="))
        .unwrap()
        .1;
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"coach-ride-1.fit\"\r\n"
    );
    assert!(request.body.starts_with(head.as_bytes()));
    assert!(
        request
            .body
            .ends_with(format!("\r\n--{boundary}--\r\n").as_bytes())
    );
    assert!(request.body.windows(file.len()).any(|w| w == file));
}

#[test]
fn the_calendar_and_files_are_read() {
    let list = format!("[{EVENT}]");
    let server = Server::new(&[json(&list), ("404 Not Found", "", ""), (OK, "", "FILE")]);
    let client = server.client();
    let sessions = client
        .sessions(date(2026, 12, 1), date(2027, 1, 31))
        .unwrap();
    assert_eq!(sessions[0].external_id.as_deref(), Some("coach-session-1"));
    assert_eq!(client.session("5"), Ok(None));
    assert_eq!(client.original_file("i99"), Ok(b"FILE".to_vec()));
    assert_eq!(server.lines()[2], "GET /api/v1/activity/i99/file");
}

#[test]
fn every_way_of_failing_is_told_from_the_others() {
    let secret = r#"{"id": "i7", "sportSettings": "TOP-SECRET"}"#;
    let cases = [
        (("401 Unauthorized", "", ""), PlatformError::Unauthorised),
        (("403 Forbidden", "", ""), PlatformError::Unauthorised),
        (
            ("429 Too Many Requests", "Retry-After: 90\r\n", ""),
            PlatformError::RateLimited {
                retry_after: Some(Duration::from_secs(90)),
            },
        ),
        (
            ("429 Too Many Requests", "", ""),
            PlatformError::RateLimited { retry_after: None },
        ),
        (
            (
                "422 Unprocessable",
                "",
                r#"{"status": 422, "error": "Invalid workout"}"#,
            ),
            PlatformError::Refused("Invalid workout".to_owned()),
        ),
        (
            ("400 Bad Request", "", "<html>"),
            PlatformError::Refused("status 400".to_owned()),
        ),
        (("503 Unavailable", "", ""), PlatformError::ServerFault(503)),
        (
            ("302 Found", "Location: http://127.0.0.1:1/\r\n", ""),
            PlatformError::NotUnderstood("status 302".to_owned()),
        ),
        (
            json("<html>"),
            PlatformError::NotUnderstood("it is not JSON".to_owned()),
        ),
        (
            json(secret),
            PlatformError::NotUnderstood("\"sportSettings\" is not as expected".to_owned()),
        ),
    ];
    for (answer, expected) in cases {
        let server = Server::new(&[answer]);
        assert_eq!(
            server.client().rider().map(|_| ()),
            Err(expected),
            "{answer:?}"
        );
    }

    // Nobody listens there any more.
    let address = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let account = Account::new("i7", KEY).unwrap();
    let nobody = IntervalsIcu::at(&address, &account).rider();
    assert!(
        matches!(nobody, Err(PlatformError::Offline(_))),
        "{nobody:?}"
    );

    // The connection ends in place of an answer: it may have arrived.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        read(&mut stream);
    });
    let cut = IntervalsIcu::at(&address, &account).rider();
    assert!(matches!(cut, Err(PlatformError::NoAnswer(_))), "{cut:?}");
    thread.join().unwrap();

    // The key does not travel in the open.
    let open = IntervalsIcu::at("http://example.org", &account).rider();
    assert!(matches!(open, Err(PlatformError::Offline(_))), "{open:?}");
}

/// Reads from the real account; sends nothing. Prints no personal figures.
/// `set -a; . ./.env; set +a; cargo test -p coach-sync --test intervals_icu -- --ignored --nocapture`
#[test]
#[ignore = "needs an account: INTERVALS_ICU_ATHLETE_ID and INTERVALS_ICU_API_KEY"]
fn the_real_account_can_be_read() {
    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let account = Account::new(
        &variable("INTERVALS_ICU_ATHLETE_ID"),
        &variable("INTERVALS_ICU_API_KEY"),
    )
    .unwrap();
    let client = IntervalsIcu::new(&account);
    let rider = client.rider().unwrap();
    println!(
        "rider: ftp {}, weight {}, power zones {}, heart-rate zones {:?}",
        rider.ftp_w.is_some(),
        rider.weight_kg.is_some(),
        rider.power_zones.is_some(),
        rider
            .heart_rate_zones
            .as_ref()
            .map(|zones| zones.upper_percent.len())
    );
    let (first, last) = (date(2026, 11, 24), date(2026, 12, 24));
    println!(
        "days of fitness: {}",
        client.fitness(first, last).unwrap().len()
    );
    let activities = client.activities(first, last).unwrap();
    let withheld = activities
        .iter()
        .filter(|a| matches!(a.content, ActivityContent::Withheld { .. }))
        .count();
    println!("activities: {}, withheld: {withheld}", activities.len());
    println!(
        "planned: {}",
        client.sessions(first, date(2027, 4, 10)).unwrap().len()
    );
}
