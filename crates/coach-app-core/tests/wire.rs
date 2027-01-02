//! What leaves the process: every state, command, answer and failure is written as
//! JSON and read back the same, and a client that comes and goes gets what it needs.
//!
//! `tests/golden/` has an example of each for whoever writes the interface. After a
//! change of a type, make them again with
//! `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test wire`, and look at the
//! difference: that is what the interface has to follow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod examples;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use coach_app_core::CourseChoice;
use coach_app_core::command::{Answer, CarryOnFrom, Command, Failure, FailureKind};
use coach_app_core::devices::DeviceUse;
use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::graphics::GraphicsKind;
use coach_app_core::plan_grid::{NewSession, PlanEdit};
use coach_app_core::prepare::{Place, PowerSource, RideChoice, RideOverrides};
use coach_app_core::proposals::ProposalCard;
use coach_app_core::race_setup::{AttackChange, BotChange};
use coach_app_core::review::Annotation;
use coach_app_core::ride::{RideAction, RideStage, ShiftingWord};
use coach_app_core::settings::Zoom;
use coach_app_core::strava::LinkState;
use coach_app_core::sync::{DifferenceAction, DifferenceAnswer, Secret};
use coach_app_core::system::CoachConnection;
use coach_app_core::wire::{Area, AreaState, Revisions, Snapshot};
use coach_app_core::workout_editor::{DraftChange, Edge, EditorOpen, StepChange};
use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Bike, Change, Draft, Id, LogEntry, PlanDay, PlannedSession, ProfileEntry, ProfileValue, Ride,
    Source,
};
use coach_core::race::plan::Style;
use coach_core::race::presets::{FieldLevel, Temper};
use coach_core::workout::draft::Preset;
use coach_core::workout::{Step, Target, Workout};
use coach_sync::platform::PlatformError;
use common::{Bench, TODAY};
use examples::{check_golden, golden_files, name, round_trip, shorten};
use jiff::civil::date;
use serde_json::Value;

fn id<T>(name: &str) -> Id<T> {
    Id::derived("2026-12-22T17:00:00Z".parse().unwrap(), name)
}

/// Waits until the app tells something that hangs on a stand-in's answer. The stand-ins
/// answer in real time, which the simulated clock does not wait for.
async fn comes(what: &str, is_there: impl Fn() -> bool) {
    for _ in 0..20_000 {
        if is_there() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        tokio::time::advance(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

/// The link to Strava in the states the interface draws: waiting for the browser, linked,
/// and no longer accepted.
async fn link_states(
    app: &coach_app_core::App,
    ride: Id<Ride>,
    stand: &strava_stand_in::Stand,
    states: &mut BTreeMap<String, Value>,
) {
    let until = async |link: LinkState| {
        comes(&format!("{link:?}"), || app.strava().latest().link == link).await;
    };
    let mut keep = |example: &str| {
        let mut json = round_trip(&app.snapshot(Area::Strava));
        let url = &mut json["state"]["strava"]["sign_in_url"];
        if url.is_string() {
            // A new port and state each time.
            *url = "https://www.strava.com/oauth/authorize?client_id=41234".into();
        }
        states.insert(example.to_owned(), json);
    };
    let link = Command::LinkStrava {
        client_id: strava_stand_in::CLIENT_ID.to_owned(),
        client_secret: strava_stand_in::secret(),
    };
    app.dispatch(link).await.unwrap();
    keep("strava, signing in");
    let url = app.strava().latest().sign_in_url.clone().unwrap();
    tokio::task::spawn_blocking(move || strava_stand_in::agree(&url))
        .await
        .unwrap();
    until(LinkState::Linked).await;
    keep("strava, linked");
    stand.voids_all();
    let send = Command::SendToStrava { ride_id: ride };
    app.dispatch(send).await.unwrap();
    until(LinkState::Refused).await;
    keep("strava, refused");
}

#[expect(clippy::too_many_lines, reason = "one for each command")]
/// One of every command. The match below does not compile if one is missing there;
/// the count does not add up if one is missing here.
fn commands() -> Vec<Command> {
    use Command as C;
    let directory = || "2026-12-22T17-00-00Z".to_owned();
    let address = || "00:11:22:33:44:55".to_owned();
    let (first, last) = (date(2026, 12, 1), date(2026, 12, 31));
    let workout = Workout::new("Tempo")
        .step(Step::new(Duration::from_secs(1200), Target::percent(80.0)).with_cue("Steady"));
    vec![
        C::CarryOn {
            directory: directory(),
            from: CarryOnFrom::SameSecond,
        },
        C::SaveUnfinished {
            directory: directory(),
        },
        C::DiscardUnfinished {
            directory: directory(),
        },
        C::SearchDevices,
        C::StopSearch,
        C::RememberDevice { address: address() },
        C::UseDevice {
            address: address(),
            used_as: DeviceUse::Power,
        },
        C::NameDevice {
            address: address(),
            name: Some("My pedals".to_owned()),
        },
        C::ForgetDevice { address: address() },
        C::ReleaseTrainer { address: address() },
        C::ShowMonth { of: first },
        C::ShowThisWeek,
        C::WeeksBetween { first, last },
        C::PlannedSession { id: id("session") },
        C::MoveSession {
            id: id("session"),
            to: last,
        },
        C::SkipSession { id: id("session") },
        C::RestoreSession { id: id("session") },
        C::DeleteSession { id: id("session") },
        C::LinkRides {
            links: vec![coach_app_core::ride_link::RideLink {
                ride: id("ride"),
                session: id("session"),
            }],
            refused: vec![id("ride")],
        },
        C::UnlinkRide { ride: id("ride") },
        C::TickLink {
            ride: id("ride"),
            is_ticked: false,
        },
        C::PutOffLink {
            rides: vec![id("ride")],
        },
        C::OpenRide { id: id("ride") },
        C::CloseRide,
        C::RideReview {
            id: id("ride"),
            points: 300,
        },
        C::RidesBetween { first, last },
        C::AnnotateRide {
            id: id("ride"),
            annotation: Annotation::Effort(Some(7)),
        },
        C::PrepareStravaPost {
            ride_id: id("ride"),
        },
        C::CloseStravaPost,
        C::NotePublication {
            ride_id: id("ride"),
            is_published: true,
        },
        C::LinkStrava {
            client_id: "41234".to_owned(),
            client_secret: Secret::new("0000000000000000000000000000000000000000"),
        },
        C::SignInStrava,
        C::CancelStravaSignIn,
        C::UnlinkStrava,
        C::SendToStrava {
            ride_id: id("ride"),
        },
        C::FitFile { id: id("ride") },
        C::MakeFitFile { id: id("ride") },
        C::DeleteRide { id: id("ride") },
        C::ImportFile {
            path: "/home/rider/tempo.zwo".to_owned(),
        },
        C::ImportFound {
            id: "0123456789abcdef0123456789abcdef".to_owned(),
        },
        C::IgnoreFound {
            ids: vec!["0123456789abcdef0123456789abcdef".to_owned()],
        },
        C::CheckWorkout {
            json: workout.to_json(),
        },
        C::LibraryWorkout { id: id("workout") },
        C::Schedule {
            workout: id("workout"),
            date: last,
        },
        C::DeleteWorkout { id: id("workout") },
        C::OpenWorkoutEditor {
            of: EditorOpen::Edit(id("workout")),
        },
        C::ChangeWorkoutDraft {
            change: DraftChange::Step {
                id: 1,
                change: StepChange::Value {
                    index: 0,
                    value: 90.0,
                },
            },
        },
        C::SaveWorkoutDraft,
        C::SaveWorkoutDraftAsCopy,
        C::SaveWorkoutDraftInSessions,
        C::CloseWorkoutEditor,
        C::DeleteCourse { id: id("course") },
        C::CreatePlan {
            name: "Spring".to_owned(),
            weeks: 8,
            goal: "Gran Fondo".to_owned(),
            goal_date: "3 Apr 2027".to_owned(),
        },
        C::OpenPlanGrid { id: id("plan") },
        C::ClosePlanGrid,
        C::EditPlan {
            id: id("plan"),
            change: PlanEdit::Add {
                week: 3,
                weekday: PlanDay::Friday,
                session: NewSession::Plain {
                    title: "Long ride".to_owned(),
                    length: "2 h 30".to_owned(),
                },
            },
        },
        C::UndoPlanEdit { id: id("plan") },
        C::OpenPlan { id: id("plan") },
        C::ClosePlan,
        C::OpenPlanWeek { week: 15 },
        C::PreviewFollow {
            id: id("plan"),
            starts: Some(first),
            ends_on_goal: false,
            from_week: Some(5),
        },
        C::FollowPlan {
            id: id("plan"),
            starts: first,
            from_week: 1,
        },
        C::StopPlan { id: id("plan") },
        C::RenamePlan {
            id: id("plan"),
            name: "Spring".to_owned(),
        },
        C::DuplicatePlan {
            id: id("plan"),
            name: None,
        },
        C::ExportPlan { id: id("plan") },
        C::DeletePlan { id: id("plan") },
        C::MovePlanSession {
            id: id("plan session"),
            week: 3,
            weekday: PlanDay::Saturday,
        },
        C::RemovePlanSession {
            id: id("plan session"),
        },
        C::UndoMove { id: 1 },
        C::SetFigure {
            value: ProfileValue::Ftp(200),
            from: Some(first),
        },
        C::RemoveFigure { id: id("figure") },
        C::SetBike {
            bike: Bike::road("Road bike"),
        },
        C::SetChainrings {
            teeth: vec![34, 50],
        },
        C::SetCassette {
            teeth: vec![11, 12, 13, 14, 15, 17, 19, 21, 24, 27, 30, 34],
        },
        C::Accept { id: id("proposal") },
        C::Decline {
            id: id("proposal"),
            note: "Not now.".to_owned(),
        },
        C::ProposeAsCoach {
            draft: Draft {
                changes: vec![Change::MoveSession {
                    id: id("session"),
                    revision: Some(1),
                    to: last,
                }],
                reason: "You cannot ride on Friday.".to_owned(),
                evidence: vec!["You said so.".to_owned()],
                about: None,
                expires_at: Some("2026-12-25T00:00:00Z".parse().unwrap()),
            },
        },
        C::CoachLog { first, last },
        C::Undo { id: id("proposal") },
        C::ConnectIntervals {
            athlete_id: "i12345".to_owned(),
            api_key: Secret::new("the-key"),
        },
        C::DisconnectIntervals,
        C::SyncNow,
        C::AnswerUpload {
            id: id("ride"),
            send: true,
        },
        C::PullProfile,
        C::ChooseDifference {
            id: "figure:ftp_w".to_owned(),
            mark: "0123456789abcdef0123456789abcdef".to_owned(),
            action: Some(DifferenceAction::TakeTheirs),
        },
        C::SettleDifferences {
            answers: vec![DifferenceAnswer {
                id: "ride:i55".to_owned(),
                mark: "0123456789abcdef0123456789abcdef".to_owned(),
                action: DifferenceAction::Leave,
            }],
        },
        C::ForgetDifferenceChoices,
        C::MeasureData,
        C::ReportGraphics {
            number: Some(0),
            name: "A graphics card".to_owned(),
            kind: GraphicsKind::Integrated,
            is_at_start: true,
        },
        C::EditLogEntry {
            id: id("note"),
            text: "Slept well.".to_owned(),
        },
        C::DeleteLogEntry { id: id("note") },
        C::AddLogEntry {
            source: Source::User,
            entry: LogEntry {
                date: last,
                text: "Slept badly.".to_owned(),
                links: Vec::new(),
            },
        },
        C::Choose {
            ride: RideChoice::Session(id("session")),
            place: None,
        },
        C::Choose {
            ride: RideChoice::Free,
            place: Some(Place::World("round_hill".to_owned())),
        },
        C::ChoosePlace {
            place: Place::Course(CourseChoice::Library(id("course"))),
        },
        C::OpenRoutes,
        C::CloseRoutes,
        C::OpenRouteMap {
            route_id: id::<Ride>("course").to_string(),
            width_px: 900,
            height_px: 600,
            view: Some(coach_app_core::maps::MapLook {
                of: coach_app_core::maps::MapView {
                    east: 0.512,
                    south: 0.334,
                    scale: 0.000_000_25,
                    width_px: 900,
                    height_px: 600,
                },
                x: 0.25,
                y: 0.75,
                zoom: 2.0,
            }),
        },
        C::CloseRouteMap,
        C::ChooseRoute {
            world_id: Some("round_hill".to_owned()),
            route_id: "main".to_owned(),
        },
        C::ChoosePowerSource {
            source: PowerSource::PowerMeter,
        },
        C::ChooseIntensity { percent: 95 },
        C::OverrideRide {
            overrides: RideOverrides {
                ftp_w: Some(190),
                ..RideOverrides::default()
            },
        },
        C::SetRaceLaps { laps: 3 },
        C::SetRaceBots { count: 12 },
        C::SetRaceRollOut { metres: 1000 },
        C::ChooseRaceLevel {
            level: FieldLevel::Harder,
        },
        C::ChooseRaceTemper {
            temper: Temper::Lively,
        },
        C::ShuffleRace,
        C::AddRaceBot,
        C::EditRaceBot {
            bot_id: "r1-1".to_owned(),
            change: BotChange::Style(Style::WheelSucker),
        },
        C::RemoveRaceBot {
            bot_id: "r1-1".to_owned(),
        },
        C::AddRaceAttack {
            bot_id: "r1-1".to_owned(),
            at_m: Some(9500.0),
        },
        C::EditRaceAttack {
            attack_id: "a7".to_owned(),
            change: AttackChange::DurationS(60),
        },
        C::MoveRaceAttack {
            attack_id: "a7".to_owned(),
            at_m: 12_400.0,
        },
        C::RemoveRaceAttack {
            attack_id: "a7".to_owned(),
        },
        C::StartRide,
        C::Act {
            action: RideAction::Harder(1),
        },
        C::LeaveRide,
        C::FitnessBetween { first, last },
        C::SetSetting {
            key: "interface.zoom".to_owned(),
            value: SettingValue::Integer(110),
        },
        C::ResetSetting {
            key: "interface.zoom".to_owned(),
        },
        C::Zoom { zoom: Zoom::In },
        C::DismissNotice { id: 1 },
        C::FillWithDemo,
    ]
}

#[test]
fn every_command_and_choice_can_be_sent() {
    let examples: BTreeMap<String, Value> = commands()
        .iter()
        .map(|command| {
            let json = round_trip(command);
            (name(&json), json)
        })
        .collect();
    // Serde names every variant it knows when it is given one it does not.
    let unknown = serde_json::from_str::<Command>("\"no_such_command\"");
    let known = unknown.unwrap_err().to_string().matches('`').count() / 2 - 1;
    assert_eq!(examples.len(), known, "a command has no example");
    golden_files("wire", &[("commands.json", &examples)], &[]);
    check_golden::<Command>("commands.json", &examples);

    let hill = CourseChoice::MadeUp(vec![(500.0, 0.0), (800.0, 6.0)]);
    for ride in [
        RideChoice::Workout(id("workout")),
        RideChoice::Given(Box::new(FtpProtocol::Ramp.workout())),
        RideChoice::FtpTest(FtpProtocol::TwentyMinutes),
        RideChoice::Free,
        RideChoice::Slope(3.0),
        RideChoice::Level(40.0),
        RideChoice::Course(hill),
        RideChoice::Race,
    ] {
        round_trip(&ride);
    }
    for place in [Place::Numbers, Place::World("The Holloway".to_owned())] {
        round_trip(&place);
    }
    for action in [
        RideAction::Start,
        RideAction::Pause,
        RideAction::Resume,
        RideAction::TogglePause,
        RideAction::SkipStep,
        RideAction::Back,
        RideAction::ExtendStep(60),
        RideAction::Shift { by: 1 },
        RideAction::ShiftFront { by: -1 },
        RideAction::SetShifting {
            mode: ShiftingWord::Manual,
        },
        RideAction::SwitchPowerSource,
        RideAction::ToggleMatching,
        RideAction::Mark("note".to_owned()),
        RideAction::Save,
        RideAction::Discard,
    ] {
        round_trip(&action);
    }
    for change in [
        BotChange::Name("Anna".to_owned()),
        BotChange::LevelPercent(98),
        BotChange::MassKg(Some(55)),
        BotChange::MassKg(None),
    ] {
        round_trip(&change);
    }
    round_trip(&AttackChange::StrengthPercent(160));
    for annotation in [
        Annotation::Title(None),
        Annotation::Feel(Some(5)),
        Annotation::Note("Good.".to_owned()),
    ] {
        round_trip(&annotation);
    }
}

/// A platform that no longer takes the rider's key: for the app that takes up an account
/// from the copied data. Without an address of its own it would ask intervals.icu itself.
fn refusing_platform() -> String {
    use std::io::{BufRead as _, Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut reader = std::io::BufReader::new(stream.unwrap());
            // All of the request is read, so that closing does not cut off the answer.
            let (mut line, mut length) = (String::new(), 0_u64);
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                let header = line.to_ascii_lowercase();
                if let Some(value) = header.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let _ = std::io::copy(&mut (&mut reader).take(length), &mut std::io::sink());
            let _ = reader
                .get_mut()
                .write_all(b"HTTP/1.1 401 X\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}");
        }
    });
    address
}

/// A platform that knows one rider and his rides and accepts nothing.
fn platform() -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0; 65536];
            let count = stream.read(&mut buffer).unwrap_or(0);
            let is = |beginning: &[u8]| buffer[..count].starts_with(beginning);
            let (status, body) = if is(b"GET /api/v1/athlete/i7 ") {
                (
                    200,
                    r#"{"sportSettings": [{"types": ["Ride"], "ftp": 220}]}"#,
                )
            } else if is(b"GET /api/v1/athlete/i7/activities") {
                (
                    200,
                    r#"[{"id": "i55", "start_date_local": "2026-12-13T09:00:00", "type": "Ride",
                         "name": "Sunday ride", "elapsed_time": 7300},
                        {"id": "1", "start_date_local": "2026-12-12T09:00:00", "source": "STRAVA",
                         "_note": "not available"}]"#,
                )
            } else {
                (422, "{}")
            };
            let answer = format!(
                "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    address
}

/// Every state in every stage of a ride, and the answers and failures on the way.
/// A road of two kilometres that climbs so many metres.
fn found_gpx(name: &str, climbs: u32) -> String {
    format!(
        r#"<gpx version="1.1"><trk><name>{name}</name><trkseg>
        <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt>
        <trkpt lat="50.82" lon="3.60"><ele>{}</ele></trkpt></trkseg></trk></gpx>"#,
        20 + climbs
    )
}

/// Two rides of the demo, taken in again as files: what is asked of them, what they can be
/// dragged onto, and one of them linked.
async fn rides_from_files(app: &coach_app_core::App, states: &mut BTreeMap<String, Value>) {
    let weeks = app
        .weeks_between(date(2026, 12, 1), date(2026, 12, 21))
        .await
        .unwrap();
    let done: Vec<_> = weeks
        .iter()
        .flat_map(|week| &week.days)
        .filter_map(|day| Some((day.date, day.cards.iter().find(|card| card.ride.is_some())?)))
        .filter(|(_, card)| card.session.is_some())
        .map(|(date, card)| (date, card.ride.unwrap()))
        .take(2)
        .collect();
    assert_eq!(done.len(), 2);
    let mut rides = Vec::new();
    for &(_, ride) in &done {
        let bytes = std::fs::read(app.fit_file(ride).await.unwrap()).unwrap();
        app.delete_ride(ride).await.unwrap();
        let taken = app.import("ride.fit", bytes).await.unwrap();
        let coach_app_core::library::FileImport::Ride { ride, .. } = taken else {
            panic!("{taken:?}");
        };
        rides.push(ride);
    }
    app.show_month(done[0].0).await.unwrap();
    let take = |states: &mut BTreeMap<String, Value>, area: Area, example: &str| {
        let mut json = round_trip(&app.snapshot(area));
        shorten(&mut json);
        states.insert(example.to_owned(), json);
    };
    take(states, Area::LinkQuestion, "link_question, asked");
    take(states, Area::Calendar, "calendar, rides from files");
    let question = app.link_question().latest().question.clone().unwrap();
    let link = serde_json::Value::Object(question.link.command.unwrap());
    app.dispatch(serde_json::from_value(link).unwrap())
        .await
        .unwrap();
    app.open_ride(rides[0]).await.unwrap();
    take(
        states,
        Area::Review,
        "review, a ride from a file and its session",
    );
}

#[tokio::test(start_paused = true)]
async fn every_state_answer_and_failure_can_be_sent() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        common::make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.intervals_server = Some(platform());
    });
    let app = &bench.app;
    let mut states: BTreeMap<String, Value> = BTreeMap::new();
    let mut take = |name: &str| {
        for snapshot in app.changed_since(&Revisions::new()) {
            let mut json = round_trip(&snapshot);
            shorten(&mut json);
            let area = self::name(&json["state"]);
            // The later ones only show what is new in them.
            let is_kept = match name {
                "asked about the calendar" => ["sync"].contains(&&*area),
                "connected" => ["sync", "system", "proposals", "review"].contains(&&*area),
                "changed without asking" => ["proposals", "calendar"].contains(&&*area),
                "paused" => ["live_ride", "ride_curve"].contains(&&*area),
                "after a test" => {
                    ["rider", "preparation", "proposals", "ride", "ride_review"].contains(&&*area)
                }
                "in a world" => [
                    "live_ride",
                    "ride_setup",
                    "ride_road",
                    "preparation",
                    "route_picker",
                ]
                .contains(&&*area),
                _ => true,
            };
            if !is_kept {
                continue;
            }
            states.insert(format!("{area}, {name}"), json);
        }
    };
    take("empty");
    app.fill_with_demo().await.unwrap();
    let mut answers: BTreeMap<String, Value> = BTreeMap::new();
    let mut ask = async |command: Command| {
        let answer = app.dispatch(command).await.unwrap();
        let mut json = round_trip(&answer);
        shorten(&mut json);
        answers.insert(name(&json), json);
        answer
    };
    let (first, last) = (date(2026, 12, 1), date(2026, 12, 31));
    ask(Command::SearchDevices).await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    let workout = app.library().latest().workouts[2].id;
    ask(Command::PlannedSession { id: next }).await;
    ask(Command::LibraryWorkout { id: workout }).await;
    ask(Command::Schedule {
        workout,
        date: last,
    })
    .await;
    ask(Command::WeeksBetween { first, last }).await;
    ask(Command::CoachLog { first, last }).await;
    let Answer::Moved(moved) = ask(Command::MoveSession { id: next, to: last }).await else {
        panic!("no move");
    };
    // Back, so that the states that follow are those of the demo.
    let back = Value::Object(moved.undo.command.clone().unwrap());
    ask(serde_json::from_value(back).unwrap()).await;
    ask(Command::FitnessBetween { first, last }).await;
    ask(Command::CheckWorkout {
        json: FtpProtocol::Ramp.workout().to_json(),
    })
    .await;
    let plan = app.plan().latest().plans[0].id;
    ask(Command::ExportPlan { id: plan }).await;
    let Answer::MadePlan(copy) = ask(Command::DuplicatePlan {
        id: plan,
        name: None,
    })
    .await
    else {
        panic!("no copy");
    };
    ask(Command::PreviewFollow {
        id: copy,
        starts: None,
        ends_on_goal: false,
        from_week: None,
    })
    .await;
    let entry = LogEntry {
        date: TODAY,
        text: "Slept badly.".to_owned(),
        links: Vec::new(),
    };
    ask(Command::AddLogEntry {
        source: Source::User,
        entry,
    })
    .await;
    let Answer::Rides(rides) = ask(Command::RidesBetween { first, last }).await else {
        panic!("no rides");
    };
    let ride = rides[0].id;
    ask(Command::RideReview {
        id: ride,
        points: 300,
    })
    .await;
    ask(Command::FitFile { id: ride }).await;
    ask(Command::OpenRide { id: ride }).await;
    let draft = Draft {
        changes: vec![Change::SetProfile(ProfileEntry {
            from: TODAY,
            value: ProfileValue::Ftp(215),
            note: String::new(),
        })],
        reason: "You ride above your targets.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    ask(Command::ProposeAsCoach { draft }).await;

    let place = Place::Course(CourseChoice::Library(app.library().latest().courses[0].id));
    ask(Command::ChoosePlace { place }).await;
    ask(Command::Choose {
        ride: RideChoice::Session(next),
        place: None,
    })
    .await;
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    take("before the ride");
    ask(Command::StartRide).await;
    bench.ride_for(Duration::from_secs(700)).await;
    take("in the ride");
    let copy = tempfile::tempdir().unwrap();
    common::copy(bench.root.path(), copy.path());
    let sim = coach_devices::transport::sim::SimTransport::new(3);
    let other = common::open(&copy, &sim, common::clock(TODAY));
    let mut crashed = round_trip(&other.snapshot(Area::Launch));
    other.close().await;
    shorten(&mut crashed);
    ask(Command::Act {
        action: RideAction::Save,
    })
    .await;
    bench.end().await;
    // It is measured on the side as well, sooner or later.
    app.measure_data().await.unwrap();
    take("after the ride");

    let planned = app.review().latest().ride().unwrap().id;
    // A test of the FTP, given up after some steps: paused, then among the past ones.
    ask(Command::Choose {
        ride: RideChoice::FtpTest(FtpProtocol::Ramp),
        place: None,
    })
    .await;
    ask(Command::StartRide).await;
    // Well inside a step: at its edge the same second does not always show the same.
    bench.ride_for(Duration::from_secs(520)).await;
    bench.sim.set_cadence(0.0);
    let mut live = app.live_ride();
    live.until(|state| state.ride.as_ref().is_some_and(|ride| ride.is_paused))
        .await
        .unwrap();
    // The simulated pedals are never quite at zero: until they say that nobody pedals.
    tokio::time::sleep(Duration::from_secs(10)).await;
    live.until(|state| {
        state
            .ride
            .as_ref()
            .is_some_and(|ride| ride.power_zone.is_none())
    })
    .await
    .unwrap();
    take("paused");
    bench.sim.set_cadence(85.0);
    app.act(RideAction::Save);
    bench.end().await;
    take("after a test");
    let state = app.proposals().latest();
    let is_of_a_test = |card: &&ProposalCard| !card.power_zones_after.is_empty();
    assert!(state.pending.iter().take(3).any(|card| is_of_a_test(&card)));
    // The ride against its plan is looked at again.
    app.open_ride(planned).await.unwrap();

    // Connected, and refused; what is there differs; one proposal taken back.
    // Whether the calendar goes there is asked for every new account.
    ask(Command::ConnectIntervals {
        athlete_id: "i7".to_owned(),
        api_key: Secret::new("a-key"),
    })
    .await;
    take("asked about the calendar");
    let Answer::Pulled(Some(pulled)) = ask(Command::PullProfile).await else {
        panic!("nothing pulled");
    };
    app.accept(pulled.id).await.unwrap();
    ask(Command::Undo { id: pulled.id }).await;
    // One answer to what is asked no more: refused, with why.
    ask(Command::SettleDifferences {
        answers: vec![DifferenceAnswer {
            id: "ride:gone".to_owned(),
            mark: "0123456789abcdef0123456789abcdef".to_owned(),
            action: DifferenceAction::Leave,
        }],
    })
    .await;
    app.set_service_failure("chat", "The coach", Some("Claude Code did not start"));
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    let mut sync = app.sync();
    sync.until(|state| state.refused > 0 && !state.is_busy)
        .await
        .unwrap();
    app.measure_data().await.unwrap();
    app.set_coach_connection(CoachConnection::Ready);
    take("connected");
    // The coach has his freedom and uses it.
    let tempo = Workout::new("Tempo")
        .step(Step::new(Duration::from_secs(1200), Target::percent(80.0)).with_cue("Steady"));
    let freedom = SettingValue::Text("sessions".to_owned());
    let moved = app.calendar().latest().next.clone().unwrap();
    // One that waits, of which the next takes a part over.
    let easy = PlannedSession::new(date(2026, 12, 30), "Easy hour");
    let rest = Change::MoveSession {
        id: moved.id,
        revision: None,
        to: date(2026, 12, 29),
    };
    app.propose_as_coach(Draft {
        changes: vec![rest, Change::CreateSession(easy)],
        reason: "A rest day helps.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    })
    .await
    .unwrap();
    app.set_setting("coach.freedom", freedom).await.unwrap();
    let draft = Draft {
        changes: vec![Change::MoveSession {
            id: moved.id,
            revision: None,
            to: moved.date.tomorrow().unwrap(),
        }],
        reason: "You have ridden hard today.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    app.propose_as_coach(draft).await.unwrap();
    // And puts another workout and a note in the place of what was planned.
    let moved = app.planned_session(moved.id).await.unwrap();
    let mut session = moved.data;
    session.workout = Some(tempo.into());
    (session.test, session.duration_s) = (None, None);
    session.notes = "Easier than planned.".to_owned();
    let change = Change::ReplaceSession {
        id: moved.id,
        revision: None,
        session,
    };
    app.propose_as_coach(Draft {
        changes: vec![change],
        reason: "You are tired.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    })
    .await
    .unwrap();
    take("changed without asking");

    // An interrupted ride, as another run of the app finds it.
    ask(Command::Choose {
        ride: RideChoice::Free,
        place: None,
    })
    .await;
    ask(Command::ChoosePlace {
        place: Place::World("round_hill".to_owned()),
    })
    .await;
    ask(Command::OpenPlan {
        id: app.plan().latest().plans[0].id,
    })
    .await;
    let mut open_plan = round_trip(&app.snapshot(Area::OpenPlan));
    shorten(&mut open_plan);
    ask(Command::ClosePlan).await;
    // Its grid, one change made.
    let grid_of = app.plan().latest().plans[0].id;
    ask(Command::OpenPlanGrid { id: grid_of }).await;
    ask(Command::EditPlan {
        id: grid_of,
        change: PlanEdit::AddWeek,
    })
    .await;
    let mut plan_grid = round_trip(&app.snapshot(Area::PlanGrid));
    shorten(&mut plan_grid);
    ask(Command::UndoPlanEdit { id: grid_of }).await;
    ask(Command::ClosePlanGrid).await;
    // A workout of the library in the editor, a step of a repeat pulled by its edge.
    let workouts = app.library().latest().workouts.clone();
    let sweet = workouts
        .iter()
        .find(|card| card.name == "Sweet spot 3 × 10");
    let of = EditorOpen::Edit(sweet.unwrap().id);
    ask(Command::OpenWorkoutEditor { of }).await;
    for change in [
        DraftChange::DragStart {
            block: 1,
            edge: Edge::Length,
        },
        DraftChange::Drag(0.3),
    ] {
        ask(Command::ChangeWorkoutDraft { change }).await;
    }
    let mut editor = round_trip(&app.snapshot(Area::WorkoutEditor));
    shorten(&mut editor);
    // The editor's page whole, for what draws it: no list of it is cut.
    let mut editors: BTreeMap<String, Value> = BTreeMap::new();
    let mut library = round_trip(&app.snapshot(Area::Library));
    library["revision"] = 1.into();
    editors.insert("library".to_owned(), library);
    let mut whole = |example: &str| {
        let mut json = round_trip(&app.snapshot(Area::WorkoutEditor));
        json["revision"] = 1.into();
        editors.insert(example.to_owned(), json);
    };
    let change = async |change: DraftChange| {
        let command = Command::ChangeWorkoutDraft { change };
        app.dispatch(command).await.unwrap();
    };
    let step = |id, what| DraftChange::Step { id, change: what };
    change(DraftChange::DragEnd { keep: false }).await;
    change(step(3, StepChange::AddCadence)).await;
    whole("sweet spot");
    change(DraftChange::Choose(Some(2))).await;
    whole("repeat chosen");
    change(DraftChange::Add(Preset::Steady)).await;
    let added = 6;
    change(DraftChange::Choose(Some(added))).await;
    change(step(added, StepChange::Minutes(0.0))).await;
    let value = StepChange::Value {
        index: 0,
        value: 250.0,
    };
    change(step(added, value)).await;
    change(step(added, StepChange::Cue("Sprint".to_owned()))).await;
    whole("problem");
    let of = EditorOpen::New;
    ask(Command::OpenWorkoutEditor { of }).await;
    whole("empty");
    // The same workout changed and saved: sessions to come ride it, so it is asked.
    let of = EditorOpen::Edit(sweet.unwrap().id);
    ask(Command::OpenWorkoutEditor { of }).await;
    change(step(3, StepChange::AddCadence)).await;
    ask(Command::SaveWorkoutDraft).await;
    whole("used");
    let mut asking = round_trip(&app.snapshot(Area::WorkoutEditor));
    shorten(&mut asking);
    golden_files("wire", &[("editor.json", &editors)], &[bench.root.path()]);
    check_golden::<Snapshot>("editor.json", &editors);
    ask(Command::CloseWorkoutEditor).await;
    let mut chosen_route = round_trip(&app.snapshot(Area::ChosenRoute));
    shorten(&mut chosen_route);
    let trainer = app.devices().latest();
    let mut cards = trainer.remembered.iter();
    let trainer = cards.find(|card| card.release.is_some()).unwrap();
    let address = trainer.address.clone();
    ask(Command::ReleaseTrainer { address }).await;
    ask(Command::OpenRoutes).await;
    // No map server is asked here: what comes from one is put in by hand.
    app.set_setting("maps.shown", SettingValue::Bool(false))
        .await
        .unwrap();
    ask(Command::OpenRouteMap {
        route_id: app.library().latest().courses[0].id.to_string(),
        width_px: 900,
        height_px: 600,
        view: None,
    })
    .await;
    let mut open_map = round_trip(&app.snapshot(Area::RouteMap));
    shorten(&mut open_map);
    let map = &mut open_map["state"]["route_map"]["map"];
    map["attribution_text"] = coach_sync::tiles::ATTRIBUTION.into();
    map["is_loading"] = true.into();
    // What a view that was asked for is told with.
    map["asked"] = serde_json::json!({"of": map["view"], "x": 0.5, "y": 0.5, "zoom": 2.0});
    map["under"] = serde_json::json!([{
        "path": "/home/rider/coach/data/map-tiles/0123456789abcdef/13/4195/2748.png",
        "left": 0.0, "top": -0.25, "width": 0.5, "height": 0.75,
    }]);
    map["landmarks"] = serde_json::json!([
        {"name": "Koppenberg", "left": 0.375, "top": 0.25},
    ]);
    map["tiles"] = serde_json::json!([{
        "path": "/home/rider/coach/data/map-tiles/0123456789abcdef/14/8390/5496.png",
        "left": 0.25, "top": -0.125, "width": 0.25, "height": 0.375,
    }]);
    ask(Command::CloseRouteMap).await;
    ask(Command::CloseStravaPost).await;
    // A race there, with an attack that was put by hand.
    let race = RideChoice::Race;
    ask(Command::Choose {
        ride: race,
        place: None,
    })
    .await;
    let bot_id = app.race_setup().latest().race.as_ref().unwrap().bots[0]
        .id
        .clone();
    ask(Command::AddRaceAttack {
        bot_id,
        at_m: Some(1300.0),
    })
    .await;
    let mut race = app.race_setup();
    race.until(|state| {
        state
            .race
            .as_ref()
            .is_some_and(|race| race.duration.is_some())
    })
    .await
    .unwrap();
    let mut race = round_trip(&app.snapshot(Area::RaceSetup));
    shorten(&mut race);
    ask(Command::Choose {
        ride: RideChoice::Free,
        place: None,
    })
    .await;
    // A folder with a route in it, and one that comes.
    let downloads = bench.root.path().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("before.gpx"), found_gpx("Paterberg", 40)).unwrap();
    let folder = SettingValue::Text(downloads.display().to_string());
    app.set_setting("routes.folder", folder).await.unwrap();
    tokio::time::sleep(Duration::from_secs(16)).await;
    std::fs::write(downloads.join("after.gpx"), found_gpx("Koppenberg", 60)).unwrap();
    tokio::time::sleep(Duration::from_secs(16)).await;
    let mut found_routes = round_trip(&app.snapshot(Area::FoundRoutes));
    shorten(&mut found_routes);
    let folder = &mut found_routes["state"]["found_routes"]["folder_path"];
    assert!(folder.is_string());
    *folder = "/home/rider/Downloads".into();
    app.set_setting("routes.folder", SettingValue::Text(String::new()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    ask(Command::StartRide).await;
    // On the way up the hill, not where it turns.
    bench.ride_for(Duration::from_secs(70)).await;
    take("in a world");
    let copy = tempfile::tempdir().unwrap();
    common::copy(bench.root.path(), copy.path());
    let sim = coach_devices::transport::sim::SimTransport::new(3);
    let mut options = common::options(&copy, &sim, common::clock(TODAY.tomorrow().unwrap()));
    options.worlds = Some(copy.path().join("worlds"));
    let stand = strava_stand_in::Stand::new();
    options.strava = stand.setup();
    options.intervals_server = Some(refusing_platform());
    let other = coach_app_core::App::attach(options).unwrap();
    let snapshot = other.snapshot(Area::Launch);
    let mut json = round_trip(&snapshot);
    shorten(&mut json);
    states.insert("launch, after a crash".to_owned(), json);
    states.insert("route_map, open".to_owned(), open_map);
    states.insert("race_setup, in a world".to_owned(), race);
    states.insert("chosen_route, a world".to_owned(), chosen_route);
    states.insert("open_plan, open".to_owned(), open_plan);
    states.insert("plan_grid, open".to_owned(), plan_grid);
    states.insert("workout_editor, open".to_owned(), editor);
    states.insert("workout_editor, asking".to_owned(), asking);
    states.insert("found_routes, some".to_owned(), found_routes);
    states.insert("launch, after a crash in a workout".to_owned(), crashed);
    let directory = other.launched().latest().unfinished[0].directory.clone();
    let saved = other
        .dispatch(Command::SaveUnfinished { directory })
        .await
        .unwrap();
    let json = round_trip(&saved);
    answers.insert(name(&json), json);
    // That ride made ready for Strava.
    let rides = other.rides_between(TODAY, TODAY).await.unwrap();
    let ride_id = rides.last().unwrap().id;
    let prepare = Command::PrepareStravaPost { ride_id };
    other.dispatch(prepare).await.unwrap();
    let mut ready = round_trip(&other.snapshot(Area::StravaPost));
    shorten(&mut ready);
    let post = &mut ready["state"]["strava_post"]["post"];
    let folder = "/home/rider/Downloads";
    let file = post["file_name"].as_str().unwrap();
    post["file_path"] = format!("{folder}/{file}").into();
    post["folder_path"] = folder.into();
    states.insert("strava_post, made ready".to_owned(), ready);
    let report = Command::ReportGraphics {
        number: None,
        name: "A graphics card".to_owned(),
        kind: GraphicsKind::Integrated,
        is_at_start: true,
    };
    let told = other.dispatch(report).await.unwrap();
    let json = round_trip(&told);
    answers.insert(name(&json), json);
    let path = common::EXAMPLE_PLAN.to_owned();
    let imported = other.dispatch(Command::ImportFile { path }).await.unwrap();
    let json = round_trip(&imported);
    answers.insert(name(&json), json);
    // A race on the flat road: on the way, and as it is looked at afterwards.
    let place = Place::Numbers;
    for command in [
        Command::ChoosePlace { place },
        Command::Choose {
            ride: RideChoice::Race,
            place: None,
        },
        Command::SetRaceLaps { laps: 1 },
        Command::SetRaceRollOut { metres: 250 },
    ] {
        other.dispatch(command).await.unwrap();
    }
    let mut preparation = other.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    other.dispatch(Command::StartRide).await.unwrap();
    let mut live = other.live_ride();
    // First behind the lead car.
    let is_rolling = |state: &coach_app_core::ride::LiveRideState| {
        let race = state.ride.as_ref().and_then(|ride| ride.race.as_ref());
        let car = race.and_then(|race| race.roll_out.as_ref());
        car.is_some_and(|car| car.left_m < 180.0)
    };
    live.until(is_rolling).await.unwrap();
    for (area, example) in [
        (Area::LiveRide, "live_ride, before the flag of a race"),
        (Area::RaceField, "race_field, before the flag of a race"),
    ] {
        let mut json = round_trip(&other.snapshot(area));
        shorten(&mut json);
        states.insert(example.to_owned(), json);
    }
    let is_told = |state: &coach_app_core::ride::LiveRideState| {
        let race = state.ride.as_ref().and_then(|ride| ride.race.as_ref());
        race.is_some_and(|race| race.wheel.is_some() && race.news.is_some())
    };
    live.until(is_told).await.unwrap();
    let mut keep = |area: Area, example: &str| {
        let mut json = round_trip(&other.snapshot(area));
        shorten(&mut json);
        states.insert(example.to_owned(), json);
    };
    keep(Area::LiveRide, "live_ride, in a race");
    keep(Area::RideRace, "ride_race, in a race");
    keep(Area::RaceField, "race_field, in a race");
    keep(Area::RideSetup, "ride_setup, in a race");
    other.act(RideAction::Save);
    let mut ride = other.ride();
    ride.until(|stage| !stage.is_active()).await.unwrap();
    // The ride waits to be sent, and shows why only once the refusal has been heard.
    comes("the refused key in the ride's row", || {
        let json = round_trip(&other.snapshot(Area::RideReview));
        let rows = json["state"]["ride_review"]["ride"]["services"].as_array();
        rows.into_iter().flatten().any(|row| {
            row["service"] == "intervals_icu" && row["state_text"] == "Key no longer accepted"
        })
    })
    .await;
    keep(Area::RideReview, "ride_review, after a race");
    let race_ride = other.rides_between(TODAY, TODAY.tomorrow().unwrap()).await;
    let race_ride = race_ride.unwrap().last().unwrap().id;
    link_states(&other, race_ride, &stand, &mut states).await;
    rides_from_files(&other, &mut states).await;
    other.close().await;

    let shown: BTreeSet<String> = states
        .keys()
        .map(|name| name.split(',').next().unwrap().to_owned())
        .collect();
    assert_eq!(shown.len(), Area::ALL.len());
    let unknown = serde_json::from_str::<Answer>("\"no_such_answer\"");
    let known = unknown.unwrap_err().to_string().matches('`').count() / 2 - 1;
    assert_eq!(
        answers.len(),
        known,
        "an answer has no example: {:?}",
        answers.keys()
    );
    golden_files(
        "wire",
        &[("states.json", &states), ("answers.json", &answers)],
        &[bench.root.path(), copy.path()],
    );
    check_golden::<Snapshot>("states.json", &states);
    check_golden::<Answer>("answers.json", &answers);

    // Failures.
    let mut failures: BTreeMap<String, Value> = BTreeMap::new();
    let mut fail = async |command: Command, kind: FailureKind| {
        let failure = Failure::from(&app.dispatch(command).await.unwrap_err());
        assert_eq!(failure.kind, kind, "{failure:?}");
        let json = round_trip(&failure);
        failures.insert(json["kind"].as_str().unwrap().to_owned(), json);
    };
    fail(Command::StartRide, FailureKind::NotNow).await;
    fail(
        Command::MoveSession {
            id: id("none"),
            to: last,
        },
        FailureKind::NotFound,
    )
    .await;
    let value = ProfileValue::Ftp(9);
    fail(
        Command::SetFigure { value, from: None },
        FailureKind::Invalid,
    )
    .await;
    let json = "{}".to_owned();
    fail(Command::CheckWorkout { json }, FailureKind::BadFile).await;
    let path = "/nowhere".to_owned();
    fail(Command::ImportFile { path }, FailureKind::Storage).await;
    let trainer = app.devices().latest().remembered[0].address.clone();
    fail(
        Command::ForgetDevice { address: trainer },
        FailureKind::Device,
    )
    .await;
    app.act(RideAction::Discard);
    bench.end().await;
    let proposal = app.proposals().latest().pending[0].id;
    app.accept(proposal).await.unwrap();
    fail(Command::Accept { id: proposal }, FailureKind::Conflict).await;
    let gone = app.library().latest().workouts[0].id;
    app.choose(RideChoice::Workout(gone)).await.unwrap();
    app.delete_workout(gone).await.unwrap();
    fail(Command::StartRide, FailureKind::NotReady).await;
    app.close().await;
    // Every kind but that of an app that is gone.
    let closed = Failure::from(&coach_app_core::AppError::Closed);
    failures.insert("closed".to_owned(), round_trip(&closed));
    for error in [
        PlatformError::Offline("the server cannot be found".to_owned()),
        PlatformError::Unauthorised,
        PlatformError::ServerFault(503),
    ] {
        let failure = Failure::from(&coach_app_core::AppError::Platform(error));
        let json = round_trip(&failure);
        failures.insert(json["kind"].as_str().unwrap().to_owned(), json);
    }
    assert_eq!(failures.len(), 12, "{:?}", failures.keys());
    golden_files(
        "wire",
        &[("failures.json", &failures)],
        &[bench.root.path()],
    );
    check_golden::<Failure>("failures.json", &failures);
}

/// A client that attaches in the middle of a ride that nobody looks at.
#[tokio::test(start_paused = true)]
async fn a_ride_goes_on_without_anybody_and_whoever_comes_late_sees_it() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    tokio::time::sleep(Duration::from_secs(300)).await;

    // Nothing seen: everything is sent.
    let all = app.changed_since(&Revisions::new());
    assert_eq!(all.len(), Area::ALL.len());
    let mut seen: Revisions = all.iter().map(|s| (s.state.area(), s.revision)).collect();
    let has = |wanted: fn(&AreaState) -> bool| all.iter().any(|s| wanted(&s.state));
    assert!(has(
        |s| matches!(s, AreaState::Ride(stage) if **stage == RideStage::Riding)
    ));
    assert!(has(
        |s| matches!(s, AreaState::RideSetup(setup) if setup.ride.is_some())
    ));
    assert!(has(|s| {
        let AreaState::LiveRide(live) = s else {
            return false;
        };
        live.ride
            .as_ref()
            .is_some_and(|ride| ride.elapsed.s > 290.0)
    }));

    // From here on only what moves is news.
    let mut changes = app.changes();
    let mut news: BTreeMap<Area, u32> = BTreeMap::new();
    let end = tokio::time::Instant::now() + Duration::from_secs(60);
    while tokio::time::timeout_at(end, changes.next()).await == Ok(true) {
        for snapshot in app.changed_since(&seen) {
            let area = snapshot.state.area();
            assert!(snapshot.revision > seen[&area]);
            seen.insert(area, snapshot.revision);
            *news.entry(area).or_default() += 1;
        }
    }
    assert_eq!(
        news.keys().copied().collect::<Vec<_>>(),
        [Area::Readings, Area::RideCurve, Area::LiveRide]
    );
    assert!(news[&Area::Readings] <= 61, "{news:?}");
    assert!(news[&Area::LiveRide] >= 59, "{news:?}");
    // A few hundred bytes to a few kilobytes, several times a second.
    let live = serde_json::to_string(&app.snapshot(Area::LiveRide)).unwrap();
    assert!(live.len() < 4096, "{}", live.len());
    app.close().await;
}
