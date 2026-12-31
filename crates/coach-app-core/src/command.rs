//! Every command as data, for whoever passes commands on: the process that hosts
//! the app decodes a [`Command`], hands it to [`App::dispatch`] and sends back the
//! [`Answer`] or the [`Failure`]. Each stands for the method of [`App`] of the same
//! name, where it is explained.

use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Bike, CourseInfo, Draft, Id, LibraryWorkout, LogEntry, Plan, PlanDay, PlanSession,
    PlannedSession, ProfileEntry, ProfileValue, Proposal, Ride, Source,
};
use coach_core::race::presets::{FieldLevel, Temper};
use coach_session::{ResumeFrom, Resumption};
use coach_sync::platform::PlatformError;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::calendar::{Moved, Week};
use crate::coach::CoachCall;
use crate::devices::DeviceUse;
use crate::error::AppError;
use crate::fitness::FitnessState;
use crate::follow::FollowDialog;
use crate::graphics::GraphicsKind;
use crate::library::{FileImport, WorkoutCheck};
use crate::maps::MapLook;
use crate::plan_grid::PlanEdit;
use crate::prepare::{Place, PowerSource, RideChoice, RideOverrides};
use crate::proposals::Proposed;
use crate::race_setup::{AttackChange, BotChange, RaceMark};
use crate::reply::Reply;
use crate::review::{Annotation, RideLine, RideReview};
use crate::ride::{RideAction, RideTrace};
use crate::ride_link::RideLink;
use crate::settings::Zoom;
use crate::sync::{DifferenceAction, DifferenceAnswer, DifferenceResult, Secret};
use crate::wire::Stored;
use crate::workout_editor::{DraftChange, EditorOpen};

/// Where an interrupted ride goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CarryOnFrom {
    /// In the second it was interrupted.
    #[default]
    SameSecond,
    /// At the beginning of the step it was in.
    StepStart,
}

impl From<CarryOnFrom> for Resumption {
    fn from(from: CarryOnFrom) -> Self {
        Self {
            from: match from {
                CarryOnFrom::SameSecond => ResumeFrom::SameSecond,
                CarryOnFrom::StepStart => ResumeFrom::StepStart,
            },
            ..Self::default()
        }
    }
}

/// Something to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "each is the method of App of the same name")]
pub enum Command {
    // At the start.
    CarryOn {
        directory: String,
        from: CarryOnFrom,
    },
    SaveUnfinished {
        directory: String,
    },
    DiscardUnfinished {
        directory: String,
    },
    // Devices.
    SearchDevices,
    StopSearch,
    RememberDevice {
        address: String,
    },
    UseDevice {
        address: String,
        used_as: DeviceUse,
    },
    NameDevice {
        address: String,
        name: Option<String>,
    },
    ForgetDevice {
        address: String,
    },
    ReleaseTrainer {
        address: String,
    },
    // Calendar.
    ShowWeeks {
        from: Date,
        weeks: u8,
    },
    ShowMonth {
        of: Date,
    },
    ShowThisWeek,
    WeeksBetween {
        first: Date,
        last: Date,
    },
    PlannedSession {
        id: Id<PlannedSession>,
    },
    /// Answers with `moved`.
    MoveSession {
        id: Id<PlannedSession>,
        to: Date,
    },
    SkipSession {
        id: Id<PlannedSession>,
    },
    RestoreSession {
        id: Id<PlannedSession>,
    },
    DeleteSession {
        id: Id<PlannedSession>,
    },
    FulfilSession {
        id: Id<PlannedSession>,
        ride: Id<Ride>,
    },
    // Rides that were planned sessions.
    /// Answers with `moved` where anything was linked.
    LinkRides {
        links: Vec<RideLink>,
        refused: Vec<Id<Ride>>,
    },
    UnlinkRide {
        ride: Id<Ride>,
    },
    TickLink {
        ride: Id<Ride>,
        is_ticked: bool,
    },
    PutOffLink {
        rides: Vec<Id<Ride>>,
    },
    // Rides.
    OpenRide {
        id: Id<Ride>,
    },
    CloseRide,
    RideReview {
        id: Id<Ride>,
        points: u16,
    },
    RidesBetween {
        first: Date,
        last: Date,
    },
    AnnotateRide {
        id: Id<Ride>,
        annotation: Annotation,
    },
    PrepareStravaPost {
        ride_id: Id<Ride>,
    },
    CloseStravaPost,
    NotePublication {
        ride_id: Id<Ride>,
        is_published: bool,
    },
    // Strava.
    LinkStrava {
        client_id: String,
        client_secret: Secret,
    },
    SignInStrava,
    CancelStravaSignIn,
    UnlinkStrava,
    SendToStrava {
        ride_id: Id<Ride>,
    },
    FitFile {
        id: Id<Ride>,
    },
    MakeFitFile {
        id: Id<Ride>,
    },
    DeleteRide {
        id: Id<Ride>,
    },
    ReindexRides,
    // Library and plans.
    ImportFile {
        path: String,
    },
    ImportFound {
        id: String,
    },
    IgnoreFound {
        ids: Vec<String>,
    },
    CheckWorkout {
        json: String,
    },
    LibraryWorkout {
        id: Id<LibraryWorkout>,
    },
    Schedule {
        workout: Id<LibraryWorkout>,
        date: Date,
    },
    DeleteWorkout {
        id: Id<LibraryWorkout>,
    },
    // A workout made by hand.
    OpenWorkoutEditor {
        of: EditorOpen,
    },
    ChangeWorkoutDraft {
        change: DraftChange,
    },
    SaveWorkoutDraft,
    SaveWorkoutDraftAsCopy,
    /// The answer "change them too" to what saving asked.
    SaveWorkoutDraftInSessions,
    CloseWorkoutEditor,
    DeleteCourse {
        id: Id<CourseInfo>,
    },
    /// A plan made by hand, with no session in it.
    CreatePlan {
        name: String,
        weeks: u16,
        /// What it works towards; empty for nothing in particular.
        goal: String,
        /// That day as typed; empty if it has none.
        goal_date: String,
    },
    /// The grid in which a plan is edited.
    OpenPlanGrid {
        id: Id<Plan>,
    },
    ClosePlanGrid,
    /// One thing done to a plan by hand.
    EditPlan {
        id: Id<Plan>,
        change: PlanEdit,
    },
    /// Takes back the last of those.
    UndoPlanEdit {
        id: Id<Plan>,
    },
    OpenPlan {
        id: Id<Plan>,
    },
    ClosePlan,
    /// Another week of the open plan.
    OpenPlanWeek {
        week: u16,
    },
    /// The dialog for following a plan. `ends_on_goal` takes the place of `starts`.
    PreviewFollow {
        id: Id<Plan>,
        starts: Option<Date>,
        ends_on_goal: bool,
        from_week: Option<u16>,
    },
    FollowPlan {
        id: Id<Plan>,
        starts: Date,
        from_week: u16,
    },
    StopPlan {
        id: Id<Plan>,
    },
    RenamePlan {
        id: Id<Plan>,
        name: String,
    },
    DuplicatePlan {
        id: Id<Plan>,
        name: Option<String>,
    },
    ExportPlan {
        id: Id<Plan>,
    },
    DeletePlan {
        id: Id<Plan>,
    },
    MovePlanSession {
        id: Id<PlanSession>,
        week: u16,
        weekday: PlanDay,
    },
    RemovePlanSession {
        id: Id<PlanSession>,
    },
    /// Takes back the last move: the `undo` of its answer.
    UndoMove {
        id: u32,
    },
    ReplacePlanSessionWorkout {
        id: Id<PlanSession>,
        workout: Id<LibraryWorkout>,
    },
    // Rider.
    SetFigure {
        value: ProfileValue,
        from: Option<Date>,
    },
    RemoveFigure {
        id: Id<ProfileEntry>,
    },
    SetBike {
        bike: Bike,
    },
    /// The teeth of the chainrings, in any order.
    SetChainrings {
        teeth: Vec<u16>,
    },
    /// Those of the sprockets.
    SetCassette {
        teeth: Vec<u16>,
    },
    // Proposals and the coach.
    Accept {
        id: Id<Proposal>,
    },
    Decline {
        id: Id<Proposal>,
        note: String,
    },
    ProposeAsCoach {
        draft: Draft,
    },
    CoachLog {
        first: Date,
        last: Date,
    },
    EditLogEntry {
        id: Id<LogEntry>,
        text: String,
    },
    DeleteLogEntry {
        id: Id<LogEntry>,
    },
    AddLogEntry {
        source: Source,
        entry: LogEntry,
    },
    CoachCalls {
        limit: u16,
    },
    Undo {
        id: Id<Proposal>,
    },
    // intervals.icu.
    ConnectIntervals {
        athlete_id: String,
        api_key: Secret,
    },
    DisconnectIntervals,
    SyncNow,
    AnswerUpload {
        id: Id<Ride>,
        send: bool,
    },
    PullProfile,
    /// Chooses what to do about a difference with intervals.icu; without an `action` the
    /// choice is taken back. Nothing is written.
    ChooseDifference {
        id: String,
        /// The `mark` of the difference as it was shown.
        mark: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<DifferenceAction>,
    },
    /// Does all that was chosen.
    SettleDifferences {
        answers: Vec<DifferenceAnswer>,
    },
    ForgetDifferenceChoices,
    // Worlds and data.
    ReloadWorlds,
    MeasureData,
    ReportGraphics {
        number: Option<u32>,
        name: String,
        kind: GraphicsKind,
        is_at_start: bool,
    },
    // Before the ride.
    Choose {
        ride: RideChoice,
        /// Where it goes, chosen in the same step; none keeps what is chosen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<Place>,
    },
    ChoosePlace {
        place: Place,
    },
    OpenRoutes,
    CloseRoutes,
    OpenRouteMap {
        route_id: String,
        width_px: u32,
        height_px: u32,
        /// None: the whole route.
        view: Option<MapLook>,
    },
    CloseRouteMap,
    ChooseRoute {
        /// None: without a world.
        world_id: Option<String>,
        route_id: String,
    },
    ChoosePowerSource {
        source: PowerSource,
    },
    ChooseIntensity {
        percent: u16,
    },
    OverrideRide {
        overrides: RideOverrides,
    },
    // The race that is prepared.
    SetRaceLaps {
        laps: u32,
    },
    SetRaceBots {
        count: u32,
    },
    /// The neutral metres before it: one of those that are offered, 0 for none.
    SetRaceRollOut {
        metres: u32,
    },
    ChooseRaceLevel {
        level: FieldLevel,
    },
    ChooseRaceTemper {
        temper: Temper,
    },
    ShuffleRace,
    AddRaceBot,
    EditRaceBot {
        bot_id: String,
        change: BotChange,
    },
    RemoveRaceBot {
        bot_id: String,
    },
    AddRaceAttack {
        bot_id: String,
        /// None: where the core thinks best.
        at_m: Option<f64>,
    },
    EditRaceAttack {
        attack_id: String,
        change: AttackChange,
    },
    MoveRaceAttack {
        attack_id: String,
        at_m: f64,
    },
    RemoveRaceAttack {
        attack_id: String,
    },
    // The ride.
    StartRide,
    Act {
        action: RideAction,
    },
    RideTrace,
    LeaveRide,
    // Fitness.
    ShowFitness {
        days: u32,
    },
    FitnessBetween {
        first: Date,
        last: Date,
    },
    // Settings and notices.
    SetSetting {
        key: String,
        value: SettingValue,
    },
    ResetSetting {
        key: String,
    },
    Zoom {
        zoom: Zoom,
    },
    DismissNotice {
        id: u64,
    },
    // Example data.
    FillWithDemo,
}

/// What a command gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// It is done; the states show it.
    Done,
    /// Whether the interface is to end now, to be started again on another graphics card.
    StartAgain(bool),
    /// What was moved, and how to take it back.
    Moved(Box<Moved>),
    /// The session that was made.
    MadeSession(Id<PlannedSession>),
    /// The note that was made.
    MadeLogEntry(Id<LogEntry>),
    /// The trainer was released: that in a sentence for the rider.
    TrainerReleased(String),
    /// The ride that was saved.
    SavedRide(Id<Ride>),
    /// What a file held.
    Imported(FileImport),
    /// Weeks of the calendar.
    Weeks(Vec<Week>),
    /// A session in full.
    Session(Box<Stored<PlannedSession>>),
    /// A workout in full.
    Workout(Box<Stored<LibraryWorkout>>),
    /// A workout that was looked at.
    Checked(Box<WorkoutCheck>),
    /// A ride in full.
    Review(Box<RideReview>),
    /// Rides in a list.
    Rides(Vec<RideLine>),
    /// The plan that was made.
    MadePlan(Id<Plan>),
    /// What following a plan would be.
    Follow(Box<FollowDialog>),
    /// Notes of the coaching log.
    Log(Vec<Stored<LogEntry>>),
    /// What the coach called lately, the latest first.
    CoachCalls(Vec<CoachCall>),
    /// What became of a proposal of the coach.
    Proposed(Proposed),
    /// What became of each answer about the differences with intervals.icu.
    Settled(Vec<DifferenceResult>),
    /// The proposal made from what intervals.icu has; none if it has the same.
    Pulled(Option<Proposed>),
    /// The last minutes of the ride.
    Trace(RideTrace),
    /// Fitness over a period.
    Fitness(FitnessState),
    /// Where an attack of the race is now that it was added or moved.
    PlacedAttack(RaceMark),
    /// A file as text.
    Text(String),
    /// Where a file is.
    Path(String),
}

/// Why a command was not carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// What kind of failure it is, for whoever has to react to it.
    pub kind: FailureKind,
    /// It in a sentence for the rider.
    pub message: String,
    /// Each thing that is missing or wrong by itself, if there are several.
    pub details: Vec<String>,
}

/// The kinds of failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The app is closing.
    Closed,
    /// It makes no sense now.
    NotNow,
    /// A ride cannot start: something is missing.
    NotReady,
    /// The value is not one that is taken.
    Invalid,
    /// There is no such thing any more.
    NotFound,
    /// Somebody else has changed it, or decided on it, meanwhile: look again.
    Conflict,
    /// The file is not what it should be.
    BadFile,
    /// A device did not do its part.
    Device,
    /// Something could not be read or written.
    Storage,
    /// There is no connection to the internet, or no answer.
    Offline,
    /// The key of an account is not accepted.
    Unauthorised,
    /// A platform did not do as asked.
    Platform,
}

impl From<&AppError> for Failure {
    fn from(error: &AppError) -> Self {
        use coach_store::Error as Store;
        let kind = match error {
            AppError::Closed => FailureKind::Closed,
            AppError::NotNow(_) => FailureKind::NotNow,
            AppError::Conflict(_) => FailureKind::Conflict,
            AppError::Invalid(_) => FailureKind::Invalid,
            AppError::NotReady(_) => FailureKind::NotReady,
            AppError::Start(_)
            | AppError::Device(_)
            | AppError::Search(_)
            | AppError::NotReleased(_) => FailureKind::Device,
            AppError::UnknownDevice => FailureKind::NotFound,
            AppError::File { .. } | AppError::Course(_) | AppError::Import(_) => {
                FailureKind::BadFile
            }
            AppError::Store(error) => match error {
                Store::NotFound { .. } => FailureKind::NotFound,
                Store::Stale { .. } | Store::NotPending(_) | Store::CannotUndo(_) => {
                    FailureKind::Conflict
                }
                Store::Invalid { .. } | Store::Duplicate { .. } | Store::Setting(_) => {
                    FailureKind::Invalid
                }
                _ => FailureKind::Storage,
            },
            AppError::Ride { .. } | AppError::Unwritten(_) | AppError::Io { .. } => {
                FailureKind::Storage
            }
            AppError::Account(_) => FailureKind::Invalid,
            AppError::Platform(error) => match error {
                PlatformError::Offline(_) | PlatformError::NoAnswer(_) => FailureKind::Offline,
                PlatformError::Unauthorised => FailureKind::Unauthorised,
                _ => FailureKind::Platform,
            },
        };
        let problems = |problems: &coach_core::problem::Problems| {
            problems.all().iter().map(ToString::to_string).collect()
        };
        Self {
            kind,
            message: error.to_string(),
            details: match error {
                AppError::NotReady(missing) => missing.clone(),
                AppError::File {
                    problems: found, ..
                }
                | AppError::Store(Store::Invalid {
                    problems: found, ..
                }) => problems(found),
                _ => Vec::new(),
            },
        }
    }
}

impl App {
    /// Carries a command out. Commands are begun in the order of the calls.
    #[expect(clippy::too_many_lines, reason = "one line for each command")]
    pub fn dispatch(&self, command: Command) -> Reply<Answer> {
        use Command as C;
        match command {
            C::CarryOn { directory, from } => {
                self.answer(self.carry_on(&directory, from.into()), done)
            }
            C::SaveUnfinished { directory } => {
                self.answer(self.save_unfinished(&directory), Answer::SavedRide)
            }
            C::DiscardUnfinished { directory } => {
                self.answer(self.discard_unfinished(&directory), done)
            }
            C::SearchDevices => self.answer(self.search_devices(), done),
            C::StopSearch => self.answer(self.stop_search(), done),
            C::RememberDevice { address } => self.answer(self.remember_device(address), done),
            C::UseDevice { address, used_as } => {
                self.answer(self.use_device(address, used_as), done)
            }
            C::NameDevice { address, name } => self.answer(self.name_device(address, name), done),
            C::ForgetDevice { address } => self.answer(self.forget_device(address), done),
            C::ReleaseTrainer { address } => {
                self.answer(self.release_trainer(address), Answer::TrainerReleased)
            }
            C::ShowWeeks { from, weeks } => self.answer(self.show_weeks(from, weeks), done),
            C::ShowMonth { of } => self.answer(self.show_month(of), done),
            C::ShowThisWeek => self.answer(self.show_this_week(), done),
            C::WeeksBetween { first, last } => {
                self.answer(self.weeks_between(first, last), Answer::Weeks)
            }
            C::PlannedSession { id } => {
                self.answer(self.planned_session(id), |s| Answer::Session(Box::new(s)))
            }
            C::MoveSession { id, to } => self.answer(self.move_session(id, to), moved),
            C::UndoMove { id } => self.answer(self.undo_move(id), done),
            C::SkipSession { id } => self.answer(self.skip_session(id), done),
            C::RestoreSession { id } => self.answer(self.restore_session(id), done),
            C::DeleteSession { id } => self.answer(self.delete_session(id), done),
            C::FulfilSession { id, ride } => self.answer(self.fulfil_session(id, ride), done),
            C::LinkRides { links, refused } => self.answer(self.link_rides(links, refused), moved),
            C::UnlinkRide { ride } => self.answer(self.unlink_ride(ride), done),
            C::TickLink { ride, is_ticked } => self.answer(self.tick_link(ride, is_ticked), done),
            C::PutOffLink { rides } => self.answer(self.put_off_link(rides), done),
            C::OpenRide { id } => self.answer(self.open_ride(id), done),
            C::CloseRide => self.answer(self.close_ride(), done),
            C::RideReview { id, points } => {
                let review = self.ride_review(id, points.into());
                self.answer(review, |review| Answer::Review(Box::new(review)))
            }
            C::RidesBetween { first, last } => {
                self.answer(self.rides_between(first, last), Answer::Rides)
            }
            C::AnnotateRide { id, annotation } => {
                self.answer(self.annotate_ride(id, annotation), done)
            }
            C::PrepareStravaPost { ride_id } => {
                self.answer(self.prepare_strava_post(ride_id), done)
            }
            C::CloseStravaPost => self.answer(self.close_strava_post(), done),
            C::NotePublication {
                ride_id,
                is_published,
            } => self.answer(self.note_publication(ride_id, is_published), done),
            C::LinkStrava {
                client_id,
                client_secret,
            } => self.answer(self.link_strava(client_id, client_secret), done),
            C::SignInStrava => self.answer(self.sign_in_strava(), done),
            C::CancelStravaSignIn => self.answer(self.cancel_strava_sign_in(), done),
            C::UnlinkStrava => self.answer(self.unlink_strava(), done),
            C::SendToStrava { ride_id } => self.answer(self.send_to_strava(ride_id), done),
            C::FitFile { id } => self.answer(self.fit_file(id), |path| {
                Answer::Path(path.display().to_string())
            }),
            C::MakeFitFile { id } => self.answer(self.make_fit_file(id), |path| {
                Answer::Path(path.display().to_string())
            }),
            C::DeleteRide { id } => self.answer(self.delete_ride(id), done),
            C::ReindexRides => self.answer(self.reindex_rides(), done),
            C::ImportFile { path } => self.answer(self.import_file(path), Answer::Imported),
            C::ImportFound { id } => self.answer(self.import_found(id), Answer::Imported),
            C::IgnoreFound { ids } => self.answer(self.ignore_found(ids), done),
            C::CheckWorkout { json } => self.answer(self.check_workout(json), |check| {
                Answer::Checked(Box::new(check))
            }),
            C::LibraryWorkout { id } => {
                self.answer(self.library_workout(id), |w| Answer::Workout(Box::new(w)))
            }
            C::Schedule { workout, date } => {
                self.answer(self.schedule(workout, date), Answer::MadeSession)
            }
            C::DeleteWorkout { id } => self.answer(self.delete_workout(id), done),
            C::OpenWorkoutEditor { of } => self.answer(self.open_workout_editor(of), done),
            C::ChangeWorkoutDraft { change } => {
                self.answer(self.change_workout_draft(change), done)
            }
            C::SaveWorkoutDraft => self.answer(self.save_workout_draft(), done),
            C::SaveWorkoutDraftAsCopy => self.answer(self.save_workout_draft_as_copy(), done),
            C::SaveWorkoutDraftInSessions => {
                self.answer(self.save_workout_draft_in_sessions(), done)
            }
            C::CloseWorkoutEditor => self.answer(self.close_workout_editor(), done),
            C::DeleteCourse { id } => self.answer(self.delete_course(id), done),
            C::CreatePlan {
                name,
                weeks,
                goal,
                goal_date,
            } => self.answer(
                self.create_plan(name, weeks, goal, goal_date),
                Answer::MadePlan,
            ),
            C::OpenPlanGrid { id } => self.answer(self.open_plan_grid(id), done),
            C::ClosePlanGrid => self.answer(self.close_plan_grid(), done),
            C::EditPlan { id, change } => self.answer(self.edit_plan(id, change), done),
            C::UndoPlanEdit { id } => self.answer(self.undo_plan_edit(id), done),
            C::OpenPlan { id } => self.answer(self.open_plan(id), done),
            C::ClosePlan => self.answer(self.close_plan(), done),
            C::OpenPlanWeek { week } => self.answer(self.open_plan_week(week), done),
            C::PreviewFollow {
                id,
                starts,
                ends_on_goal,
                from_week,
            } => self.answer(
                self.preview_follow(id, starts, ends_on_goal, from_week),
                |dialog| Answer::Follow(Box::new(dialog)),
            ),
            C::FollowPlan {
                id,
                starts,
                from_week,
            } => self.answer(self.follow_plan(id, starts, from_week), done),
            C::StopPlan { id } => self.answer(self.stop_plan(id), done),
            C::RenamePlan { id, name } => self.answer(self.rename_plan(id, name), done),
            C::DuplicatePlan { id, name } => {
                self.answer(self.duplicate_plan(id, name), Answer::MadePlan)
            }
            C::ExportPlan { id } => self.answer(self.export_plan(id), Answer::Text),
            C::DeletePlan { id } => self.answer(self.delete_plan(id), done),
            C::MovePlanSession { id, week, weekday } => {
                self.answer(self.move_plan_session(id, week, weekday), moved)
            }
            C::RemovePlanSession { id } => self.answer(self.remove_plan_session(id), done),
            C::ReplacePlanSessionWorkout { id, workout } => {
                self.answer(self.replace_plan_session_workout(id, workout), done)
            }
            C::SetFigure { value, from } => self.answer(self.set_figure(value, from), done),
            C::RemoveFigure { id } => self.answer(self.remove_figure(id), done),
            C::SetBike { bike } => self.answer(self.set_bike(bike), done),
            C::SetChainrings { teeth } => self.answer(self.set_chainrings(teeth), done),
            C::SetCassette { teeth } => self.answer(self.set_cassette(teeth), done),
            C::Accept { id } => self.answer(self.accept(id), done),
            C::Decline { id, note } => self.answer(self.decline(id, note), done),
            C::ProposeAsCoach { draft } => {
                self.answer(self.propose_as_coach(draft), Answer::Proposed)
            }
            C::CoachLog { first, last } => self.answer(self.coach_log(first, last), Answer::Log),
            C::EditLogEntry { id, text } => self.answer(self.edit_log_entry(id, text), done),
            C::DeleteLogEntry { id } => self.answer(self.delete_log_entry(id), done),
            C::AddLogEntry { source, entry } => {
                self.answer(self.add_log_entry(source, entry), Answer::MadeLogEntry)
            }
            C::CoachCalls { limit } => {
                self.answer(self.coach_calls(limit.into()), Answer::CoachCalls)
            }
            C::Undo { id } => self.answer(self.undo(id), done),
            C::ConnectIntervals {
                athlete_id,
                api_key,
            } => self.answer(self.connect_intervals(athlete_id, api_key), done),
            C::DisconnectIntervals => self.answer(self.disconnect_intervals(), done),
            C::SyncNow => self.answer(self.sync_now(), done),
            C::AnswerUpload { id, send } => self.answer(self.answer_upload(id, send), done),
            C::PullProfile => self.answer(self.pull_profile(), Answer::Pulled),
            C::ChooseDifference { id, mark, action } => {
                self.answer(self.choose_difference(id, mark, action), done)
            }
            C::SettleDifferences { answers } => {
                self.answer(self.settle_differences(answers), Answer::Settled)
            }
            C::ForgetDifferenceChoices => self.answer(self.forget_difference_choices(), done),
            C::ReloadWorlds => self.answer(self.reload_worlds(), done),
            C::MeasureData => self.answer(self.measure_data(), done),
            C::ReportGraphics {
                number,
                name,
                kind,
                is_at_start,
            } => {
                let report = self.report_graphics(number, name, kind, is_at_start);
                self.answer(report, Answer::StartAgain)
            }
            C::Choose { ride, place } => self.answer(self.choose_at(ride, place), done),
            C::ChoosePlace { place } => self.answer(self.choose_place(place), done),
            C::OpenRoutes => self.answer(self.open_routes(), done),
            C::CloseRoutes => self.answer(self.close_routes(), done),
            C::OpenRouteMap {
                route_id,
                width_px,
                height_px,
                view,
            } => self.answer(
                self.open_route_map(route_id, width_px, height_px, view),
                done,
            ),
            C::CloseRouteMap => self.answer(self.close_route_map(), done),
            C::ChooseRoute { world_id, route_id } => {
                self.answer(self.choose_route(world_id, route_id), done)
            }
            C::ChoosePowerSource { source } => self.answer(self.choose_power_source(source), done),
            C::ChooseIntensity { percent } => self.answer(self.choose_intensity(percent), done),
            C::OverrideRide { overrides } => self.answer(self.override_ride(overrides), done),
            C::SetRaceLaps { laps } => self.answer(self.set_race_laps(laps), done),
            C::SetRaceBots { count } => self.answer(self.set_race_bots(count), done),
            C::SetRaceRollOut { metres } => self.answer(self.set_race_roll_out(metres), done),
            C::ChooseRaceLevel { level } => self.answer(self.choose_race_level(level), done),
            C::ChooseRaceTemper { temper } => self.answer(self.choose_race_temper(temper), done),
            C::ShuffleRace => self.answer(self.shuffle_race(), done),
            C::AddRaceBot => self.answer(self.add_race_bot(), done),
            C::EditRaceBot { bot_id, change } => {
                self.answer(self.edit_race_bot(bot_id, change), done)
            }
            C::RemoveRaceBot { bot_id } => self.answer(self.remove_race_bot(bot_id), done),
            C::AddRaceAttack { bot_id, at_m } => {
                self.answer(self.add_race_attack(bot_id, at_m), Answer::PlacedAttack)
            }
            C::EditRaceAttack { attack_id, change } => {
                self.answer(self.edit_race_attack(attack_id, change), done)
            }
            C::MoveRaceAttack { attack_id, at_m } => {
                self.answer(self.move_race_attack(attack_id, at_m), Answer::PlacedAttack)
            }
            C::RemoveRaceAttack { attack_id } => {
                self.answer(self.remove_race_attack(attack_id), done)
            }
            C::StartRide => self.answer(self.start_ride(), done),
            C::Act { action } => self.answer(self.ask(action), done),
            C::RideTrace => self.answer(self.ride_trace(), Answer::Trace),
            C::LeaveRide => self.at_once(|| self.leave_ride()),
            C::ShowFitness { days } => self.answer(self.show_fitness(days), done),
            C::FitnessBetween { first, last } => {
                self.answer(self.fitness_between(first, last), Answer::Fitness)
            }
            C::SetSetting { key, value } => self.answer(self.set_setting(key, value), done),
            C::ResetSetting { key } => self.answer(self.reset_setting(key), done),
            C::Zoom { zoom } => self.answer(self.zoom(zoom), done),
            C::DismissNotice { id } => self.at_once(|| self.dismiss_notice(id)),
            C::FillWithDemo => self.answer(self.fill_with_demo(), |_| Answer::Done),
        }
    }

    fn answer<T: Send + 'static>(
        &self,
        reply: Reply<T>,
        answer: impl FnOnce(T) -> Answer + Send + 'static,
    ) -> Reply<Answer> {
        self.spawn(async move { reply.await.map(answer) })
    }

    fn at_once(&self, act: impl FnOnce()) -> Reply<Answer> {
        act();
        self.spawn(async { Ok(Answer::Done) })
    }
}

/// A move that changed nothing is only done.
fn moved(moved: Option<Moved>) -> Answer {
    moved.map_or(Answer::Done, |moved| Answer::Moved(Box::new(moved)))
}

fn done((): ()) -> Answer {
    Answer::Done
}
