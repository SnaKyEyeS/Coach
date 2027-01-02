class_name CoreTypes
## What the core's states are made of, typed. Written by the core's own test, never by
## hand: `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test reading`.
##
## `CoreTypes.devices(core).remembered[0].name` instead of
## `core.object("devices").get("remembered")[0].name`: a field that does not exist is an
## error when the script is read, with or without a test that draws it (see below).
##
## - A state is made of objects over the dictionary that came; nothing is copied. A list
##   is made anew each time it is asked for: keep it in a variable.
## - What may be null is a `Variant`, or an object that may be null. Everything else has
##   its type. Whole numbers are ints, whatever JSON made of them.
## - An enumeration is a word. The words are in the class of its name:
##   `CoreTypes.Connection.LOST`.
## - The project setting `debug/gdscript/warnings/unsafe_property_access=2` makes a field
##   that does not exist an error. Without it that is only found when the line is run.
## - "Old" is what goes in the next version of the protocol, with what to read instead.


## What every object is made over.
class Read:
	extends RefCounted
	## As it came.
	var raw: Dictionary

	func _init(from: Dictionary) -> void:
		raw = from


# ---- The areas

## The calendar.
## Null before the core has said it.
static func calendar(core: Node) -> CalendarState:
	var from: Dictionary = core.object("calendar")
	return null if from.is_empty() else CalendarState.new(from)


## The home page. It is empty, with no layout, until the launch is over.
## Null before the core has said it.
static func home(core: Node) -> HomeState:
	var from: Dictionary = core.object("home")
	return null if from.is_empty() else HomeState.new(from)


## The coaching log, for the rider to read and to put right: what is in it, the coach reads
## again in every conversation.
## Null before the core has said it.
static func coach_notes(core: Node) -> CoachNotes:
	var from: Dictionary = core.object("coach_notes")
	return null if from.is_empty() else CoachNotes.new(from)


## The devices.
## Null before the core has said it.
static func devices(core: Node) -> DevicesState:
	var from: Dictionary = core.object("devices")
	return null if from.is_empty() else DevicesState.new(from)


## What the devices measure now. Apart from what else there is to say about them, because it
## changes every second.
## Null before the core has said it.
static func readings(core: Node) -> ReadingsState:
	var from: Dictionary = core.object("readings")
	return null if from.is_empty() else ReadingsState.new(from)


## What the screens show of the rider's fitness.
## Null before the core has said it.
static func fitness(core: Node) -> FitnessState:
	var from: Dictionary = core.object("fitness")
	return null if from.is_empty() else FitnessState.new(from)


## What was found when the app started.
## Null before the core has said it.
static func launch(core: Node) -> LaunchState:
	var from: Dictionary = core.object("launch")
	return null if from.is_empty() else LaunchState.new(from)


## The workouts and courses there are.
## Null before the core has said it.
static func library(core: Node) -> LibraryState:
	var from: Dictionary = core.object("library")
	return null if from.is_empty() else LibraryState.new(from)


## The notices the rider has not put away, oldest first.
## Null before the core has said it.
static func notices(core: Node) -> NoticesState:
	var from: Dictionary = core.object("notices")
	return null if from.is_empty() else NoticesState.new(from)


## The plans.
## Null before the core has said it.
static func plan(core: Node) -> PlanState:
	var from: Dictionary = core.object("plan")
	return null if from.is_empty() else PlanState.new(from)


## The plan that is open.
## Null before the core has said it.
static func open_plan(core: Node) -> OpenPlanState:
	var from: Dictionary = core.object("open_plan")
	return null if from.is_empty() else OpenPlanState.new(from)


## The plan that is being edited.
## Null before the core has said it.
static func plan_grid(core: Node) -> PlanGridState:
	var from: Dictionary = core.object("plan_grid")
	return null if from.is_empty() else PlanGridState.new(from)


## Before the ride.
## Null before the core has said it.
static func preparation(core: Node) -> PreparationState:
	var from: Dictionary = core.object("preparation")
	return null if from.is_empty() else PreparationState.new(from)


## The race that is prepared.
## Null before the core has said it.
static func race_setup(core: Node) -> RaceSetupState:
	var from: Dictionary = core.object("race_setup")
	return null if from.is_empty() else RaceSetupState.new(from)


## The proposals.
## Null before the core has said it.
static func proposals(core: Node) -> ProposalsState:
	var from: Dictionary = core.object("proposals")
	return null if from.is_empty() else ProposalsState.new(from)


## One of "closed", {"open": ...}, {"failed": ...}. Old: becomes an object like the others.
static func review(core: Node) -> Variant:
	return core.content("review")


## One of "idle", "starting", "riding", "ending", {"over": ...}. Old: becomes an object like the
## others.
static func ride(core: Node) -> Variant:
	return core.content("ride")


## What of the ride changes only with what the rider does and with the steps of its workout;
## nothing without one.
## Null before the core has said it.
static func ride_setup(core: Node) -> RideSetupState:
	var from: Dictionary = core.object("ride_setup")
	return null if from.is_empty() else RideSetupState.new(from)


## Where the ride is, in a word, and how it ended.
## Null before the core has said it.
static func ride_stage(core: Node) -> RideStageState:
	var from: Dictionary = core.object("ride_stage")
	return null if from.is_empty() else RideStageState.new(from)


## The ride that is open, or why it cannot be shown.
## Null before the core has said it.
static func ride_review(core: Node) -> RideReviewState:
	var from: Dictionary = core.object("ride_review")
	return null if from.is_empty() else RideReviewState.new(from)


## The route the next ride goes along, whether a picker is open or not.
## Null before the core has said it.
static func chosen_route(core: Node) -> ChosenRouteState:
	var from: Dictionary = core.object("chosen_route")
	return null if from.is_empty() else ChosenRouteState.new(from)


## The worlds and routes to choose from, while somebody looks at them: with their previews they
## are large, and nobody else needs them.
## Null before the core has said it.
static func route_picker(core: Node) -> RoutePickerState:
	var from: Dictionary = core.object("route_picker")
	return null if from.is_empty() else RoutePickerState.new(from)


## The routes found in the folder that is watched.
## Null before the core has said it.
static func found_routes(core: Node) -> FoundRoutesState:
	var from: Dictionary = core.object("found_routes")
	return null if from.is_empty() else FoundRoutesState.new(from)


## The route that is open large; nothing without one.
## Null before the core has said it.
static func route_map(core: Node) -> RouteMapState:
	var from: Dictionary = core.object("route_map")
	return null if from.is_empty() else RouteMapState.new(from)


## The road of the ride; nothing without a ride, or without a road.
## Null before the core has said it.
static func ride_road(core: Node) -> RideRoadState:
	var from: Dictionary = core.object("ride_road")
	return null if from.is_empty() else RideRoadState.new(from)


## What was ridden so far, for the graph; nothing without a ride.
## Null before the core has said it.
static func ride_curve(core: Node) -> RideCurveState:
	var from: Dictionary = core.object("ride_curve")
	return null if from.is_empty() else RideCurveState.new(from)


## The ride as it is now; nothing without one.
## Null before the core has said it.
static func live_ride(core: Node) -> LiveRideState:
	var from: Dictionary = core.object("live_ride")
	return null if from.is_empty() else LiveRideState.new(from)


## The race of the ride; nothing without one.
## Null before the core has said it.
static func ride_race(core: Node) -> RideRaceState:
	var from: Dictionary = core.object("ride_race")
	return null if from.is_empty() else RideRaceState.new(from)


## Where everybody is; nobody without a race.
## Null before the core has said it.
static func race_field(core: Node) -> RaceFieldState:
	var from: Dictionary = core.object("race_field")
	return null if from.is_empty() else RaceFieldState.new(from)


## The link to Strava, for Settings.
## Null before the core has said it.
static func strava(core: Node) -> StravaState:
	var from: Dictionary = core.object("strava")
	return null if from.is_empty() else StravaState.new(from)


## The ride that is made ready for Strava.
## Null before the core has said it.
static func strava_post(core: Node) -> StravaPostState:
	var from: Dictionary = core.object("strava_post")
	return null if from.is_empty() else StravaPostState.new(from)


## The rider.
## Null before the core has said it.
static func rider(core: Node) -> RiderState:
	var from: Dictionary = core.object("rider")
	return null if from.is_empty() else RiderState.new(from)


## The gears of the bicycle.
## Null before the core has said it.
static func gearing(core: Node) -> GearingState:
	var from: Dictionary = core.object("gearing")
	return null if from.is_empty() else GearingState.new(from)


## Every setting with its value.
## Null before the core has said it.
static func settings(core: Node) -> SettingsState:
	var from: Dictionary = core.object("settings")
	return null if from.is_empty() else SettingsState.new(from)


## The connection to intervals.icu.
## Null before the core has said it.
static func sync(core: Node) -> SyncOverview:
	var from: Dictionary = core.object("sync")
	return null if from.is_empty() else SyncOverview.new(from)


## The question whether rides were planned sessions.
## Null before the core has said it.
static func link_question(core: Node) -> LinkQuestionState:
	var from: Dictionary = core.object("link_question")
	return null if from.is_empty() else LinkQuestionState.new(from)


## The app on this computer.
## Null before the core has said it.
static func system(core: Node) -> SystemState:
	var from: Dictionary = core.object("system")
	return null if from.is_empty() else SystemState.new(from)


## The worlds there are.
## Null before the core has said it.
static func worlds(core: Node) -> WorldsState:
	var from: Dictionary = core.object("worlds")
	return null if from.is_empty() else WorldsState.new(from)


## The draft that is open.
## Null before the core has said it.
static func workout_editor(core: Node) -> WorkoutEditorState:
	var from: Dictionary = core.object("workout_editor")
	return null if from.is_empty() else WorkoutEditorState.new(from)


# ---- The words of the enumerations


## What a proposal can come from.
class AboutKind:
	## A ride.
	const RIDE := "ride"
	## A planned session.
	const SESSION := "session"
	## A plan.
	const PLAN := "plan"
	## A session of a plan.
	const PLAN_SESSION := "plan_session"
	## A workout of the library.
	const WORKOUT := "workout"
	## An imported route.
	const COURSE := "course"
	## Another proposal.
	const PROPOSAL := "proposal"
	## A conversation with the coach.
	const CONVERSATION := "conversation"


## The account at intervals.icu.
class AccountState:
	## None: the app works without.
	const NOT_CONNECTED := "not_connected"
	## There is one.
	const CONNECTED := "connected"
	## There is one, and its key is no longer accepted.
	const KEY_REFUSED := "key_refused"


## What an `Offer` is about.
class Action:
	## Sign out of the account the app keeps for a coach.
	const SIGN_OUT := "sign_out"
	## Take this one of several.
	const CHOOSE := "choose"
	## Take it out of the app's data.
	const REMOVE := "remove"
	## Look at it.
	const OPEN := "open"
	## Ride it: it is chosen, and the ride can be prepared.
	const RIDE := "ride"
	## Say how a ride felt.
	const RATE_FEEL := "rate_feel"
	## Say how hard a ride was.
	const RATE_EFFORT := "rate_effort"
	## Write a note on a ride. The text is to be asked for: `annotate_ride`.
	const WRITE_NOTE := "write_note"
	## Ride without a plan, as he likes.
	const RIDE_FREE := "ride_free"
	## Ride a race against simulated riders.
	const RIDE_RACE := "ride_race"
	## Ride an FTP test.
	const RIDE_TEST := "ride_test"
	## Ride a workout. Which one is to be asked for: they are in the library.
	const CHOOSE_WORKOUT := "choose_workout"
	## Choose another world or route: the page before the ride, with its picker open.
	const CHANGE_PLACE := "change_place"
	## Prepare another race: the page before it, with the road picker open.
	const NEW_RACE := "new_race"
	## Leave a session out.
	const LEAVE_OUT := "leave_out"
	## Take up again what was left out.
	const TAKE_UP_AGAIN := "take_up_again"
	## Change it. A text is to be asked for: `edit_log_entry`; a workout is opened in the editor.
	const EDIT := "edit"
	## Make a copy of it.
	const DUPLICATE := "duplicate"
	## Make a repeat of a step.
	const GROUP := "group"
	## Put the steps of a repeat in its place.
	const UNGROUP := "ungroup"
	## Delete it for good.
	const DELETE := "delete"
	## Put a plan's sessions on the calendar. What to choose is asked for: `preview_follow`.
	const FOLLOW := "follow"
	## Take them off again.
	const STOP := "stop"
	## Have it as a file.
	const EXPORT := "export"
	## Put a notice away.
	const PUT_AWAY := "put_away"
	## Show what comes before.
	const SHOW_PREVIOUS := "show_previous"
	## Show what comes after.
	const SHOW_FOLLOWING := "show_following"
	## Take a change back.
	const UNDO := "undo"
	## Send it to intervals.icu.
	const UPLOAD := "upload"
	## Keep it here, and do not send it.
	const KEEP_HERE := "keep_here"
	## Send it to Strava, or make it ready for it.
	const PUBLISH := "publish"
	## Link to another service (what is needed is to be asked for: `link_strava`), or a ride to the
	## session it was.
	const LINK := "link"
	## End that link.
	const UNLINK := "unlink"
	## Call off what is waited for.
	const CALL_OFF := "call_off"
	## Make the file that is missing.
	const MAKE_FILE := "make_file"
	## Take it into the app.
	const IMPORT := "import"
	## Do not offer it again.
	const IGNORE := "ignore"
	## Send the last message again.
	const TRY_AGAIN := "try_again"
	## Sign in to Claude.
	const SIGN_IN := "sign_in"
	## Install the coach's program, or its latest version, then look again.
	const INSTALL := "install"
	## See the plan and the billing of the Claude account.
	const CHECK_ACCOUNT := "check_account"
	## Choose another model for the coach, in the settings.
	const CHOOSE_MODEL := "choose_model"
	## Have the coach started again: the host's `restart`.
	const RESTART := "restart"
	## Begin a new conversation.
	const BEGIN_ANEW := "begin_anew"
	## Say yes to a proposal.
	const ACCEPT := "accept"
	## Say no to a proposal. A note may go with it: `decline`.
	const DECLINE := "decline"
	## Say yes to a question.
	const YES := "yes"
	## Say no to a question.
	const NO := "no"
	## Do what was chosen about the differences.
	const SETTLE := "settle"
	## Have it here as it is at the other side.
	const TAKE_THEIRS := "take_theirs"
	## Have it at the other side as it is here.
	const KEEP_MINE := "keep_mine"
	## Read the rider's figures at the other side once, to propose those that differ.
	const TAKE_PROFILE := "take_profile"
	## Look for devices.
	const SEARCH := "search"
	## Stop that.
	const STOP_SEARCH := "stop_search"
	## Keep a device that was found.
	const REMEMBER := "remember"
	## Use a device for this.
	const USE_AS := "use_as"
	## Give it another name. The name is to be asked for: `name_device`, `annotate_ride`,
	## `edit_race_bot`.
	const RENAME := "rename"
	## Take the load off a trainer.
	const RELEASE := "release"
	## Do not know a device any more.
	const FORGET := "forget"
	## Begin the ride without waiting for the pedals.
	const START := "start"
	## Stop its clock.
	const PAUSE := "pause"
	## Carry on after a pause, or with a ride that was interrupted.
	const GO_ON := "go_on"
	## Go to the next step of the workout.
	const SKIP := "skip"
	## Go back to the beginning of the step, or to the one before.
	const BACK := "back"
	## Make the step longer.
	const EXTEND := "extend"
	## Make the ride easier by one step.
	const EASIER := "easier"
	## Make it harder by one step.
	const HARDER := "harder"
	## Shift to the next harder gear.
	const SHIFT_UP := "shift_up"
	## Shift to the next easier gear.
	const SHIFT_DOWN := "shift_down"
	## Go to the next larger chainring.
	const LARGER_CHAINRING := "larger_chainring"
	## Go to the next smaller chainring.
	const SMALLER_CHAINRING := "smaller_chainring"
	## Shift in this way: one of several.
	const CHOOSE_SHIFTING := "choose_shifting"
	## Give the bicycle other chainrings, or another cassette. The teeth are to be asked for:
	## `set_chainrings`, `set_cassette`.
	const SET_TEETH := "set_teeth"
	## Have the other power meter count.
	const SWITCH_POWER := "switch_power"
	## Match the trainer to the power meter, or stop that.
	const MATCH := "match"
	## Put one more there: a rider in a race, an attack.
	const ADD := "add"
	## Let chance decide anew.
	const SHUFFLE := "shuffle"
	## Keep it: a ride that ends, a workout that was made.
	const SAVE := "save"
	## Leave it behind: a ride that ends, a draft.
	const DISCARD := "discard"


## How the power compares with the target.
class AdherenceWord:
	## Close enough.
	const ON_TARGET := "on_target"
	## Short of it.
	const UNDER := "under"
	## Over it.
	const OVER := "over"


## Where what the rider says of a ride stands with intervals.icu, in a word.
class AnnotationWord:
	## It is still to be sent.
	const WAITING := "waiting"
	## It is there.
	const SENT := "sent"
	## Something else is there, and stays.
	const KEPT := "kept"
	## It was given up.
	const REFUSED := "refused"


## Something to do with a card of the calendar.
class CardAction:
	## Look at its ride: `App::open_ride`.
	const OPEN_RIDE := "open_ride"
	## Ride it: `App::choose`.
	const RIDE := "ride"
	## Leave it out: `App::skip_session`.
	const SKIP := "skip"
	## Take it up again: `App::restore_session`.
	const RESTORE := "restore"
	## Delete it: `App::delete_session`.
	const DELETE := "delete"


## Where the content of a card stands.
class CardStatus:
	## To do, today or later.
	const PLANNED := "planned"
	## To do, but its day has passed.
	const MISSED := "missed"
	## Left out on purpose.
	const SKIPPED := "skipped"
	## A session that was ridden, or marked done.
	const DONE := "done"
	## A ride that nobody planned.
	const UNPLANNED := "unplanned"


## Where an interrupted ride goes on.
class CarryOnFrom:
	## In the second it was interrupted.
	const SAME_SECOND := "same_second"
	## At the beginning of the step it was in.
	const STEP_START := "step_start"


## Whether the chosen is a step or a repeat.
class ChosenKind:
	## A step.
	const STEP := "step"
	## A repeat.
	const REPEAT := "repeat"


## Where a ride is with a climb.
class ClimbStage:
	## Its foot comes.
	const ANNOUNCED := "announced"
	## Between foot and top.
	const CLIMBING := "climbing"
	## Its top is just behind.
	const OVER := "over"


## Whether the coach can be reached, in a word.
class CoachState:
	## Nobody has looked.
	const UNKNOWN := "unknown"
	## The coach's program is not on this computer.
	const NOT_INSTALLED := "not_installed"
	## It is there, and nobody is signed in.
	const NOT_SIGNED_IN := "not_signed_in"
	## The coach can be asked.
	const READY := "ready"
	## It is there and does not work.
	const FAILED := "failed"


## How a device is connected.
class Connection:
	## Connected, and what it is needed for arrives.
	const CONNECTED := "connected"
	## Connected, but it says nothing.
	const SILENT := "silent"
	## Not in reach yet; it is connected as soon as it is.
	const SEARCHING := "searching"
	## It was connected and dropped out; it is connected again as soon as it is back.
	const LOST := "lost"


## What a device is used for.
class DeviceRole:
	## Its power is the power of the ride.
	const POWER_REFERENCE := "power_reference"
	## It is the trainer that is controlled.
	const TRAINER := "trainer"
	## It gives the heart rate.
	const HEART_RATE := "heart_rate"
	## It gives the cadence.
	const CADENCE := "cadence"


## What a device is used for, as one choice for the panel.
class DeviceUse:
	## Its power is that of the ride, and its cadence as long as it gives one: a ride takes the
	## cadence from the power reference by itself, and from the trainer when that is lost. A role of
	## its own would take the second away.
	const POWER := "power"
	## It is the trainer that is controlled.
	const TRAINER := "trainer"
	## It gives the heart rate.
	const HEART_RATE := "heart_rate"
	## It gives the cadence only.
	const CADENCE := "cadence"
	## It stays connected and has no part of its own.
	const NOTHING := "nothing"


## What an answer comes to: what is written on intervals.icu, what here, or neither.
class DifferenceEffect:
	## What is there is replaced by ours.
	const REPLACES_THERE := "replaces_there"
	## Ours is sent there once more.
	const SENDS_AGAIN := "sends_again"
	## It is deleted there.
	const DELETES_THERE := "deletes_there"
	## What is there is taken over here; a ride is taken in.
	const TAKES_OVER := "takes_over"
	## It is deleted here.
	const DELETES_HERE := "deletes_here"
	## Neither side changes.
	const LEAVES := "leaves"


## What a difference is about.
class DifferenceKind:
	## A planned session was changed there.
	const SESSION_CHANGED := "session_changed"
	## A planned session was deleted there.
	const SESSION_DELETED := "session_deleted"
	## A planned session was deleted here and could not simply be deleted there, too, as it was
	## changed there; or several, told in one.
	const SESSION_STILL_THERE := "session_still_there"
	## A planned session was changed on both sides.
	const SESSION_CHANGED_BOTH := "session_changed_both"
	## A ride is there and not here.
	const RIDE := "ride"


## The mark that stands beside the distance to go.
class DistanceMark:
	## The last kilometre: the flamme rouge's small red triangle.
	const LAST_KILOMETRE := "last_kilometre"
	## Less than 100 m: the chequered flag of the finish.
	const FINISH := "finish"


## Which edge of a block is taken hold of.
class Edge:
	## The right one: how long the step is.
	const LENGTH := "length"
	## The top one: the target, both ends of a range together.
	const TARGET := "target"
	## The left corner of a ramp: where it starts.
	const FROM := "from"
	## The right corner of a ramp: where it ends.
	const TO := "to"


## Whether a ride has its FIT file.
class FitFile:
	## It is there.
	const MADE := "made"
	## It could not be made, or has gone.
	const MISSING := "missing"


## What values a setting takes, in a word.
class FormKind:
	## On or off.
	const TOGGLE := "toggle"
	## A whole number, from `min` to `max`.
	const INTEGER := "integer"
	## Any number, from `min` to `max`.
	const NUMBER := "number"
	## One of `options`.
	const CHOICE := "choice"
	## A line of text, such as an address.
	const TEXT := "text"
	## A folder: its whole path, or empty. It is chosen with a dialog, not typed.
	const FOLDER := "folder"


class FtpProtocol:
	const RAMP := "ramp"
	const TWENTY_MINUTES := "twenty_minutes"


## Why the graph of a ride shows this part.
class GraphReason:
	## It is everything there is, or it is moving back there.
	const WHOLE := "whole"
	## Short steps come or are ridden, too narrow to be seen in the whole.
	const SHORT_STEPS := "short_steps"
	## A climb comes or is ridden.
	const CLIMB := "climb"
	## The route is long: this is the part around the rider.
	const STRETCH := "stretch"


## What the graph of a ride is made of.
class GraphShows:
	## The steps of the workout, with what was ridden: `ride_setup` and `ride_curve`.
	const WORKOUT := "workout"
	## The profile of the road: `ride_road`.
	const ROAD := "road"


## What a trainer holds.
class HeldWord:
	## A power.
	const POWER := "power"
	## A slope.
	const SLOPE := "slope"
	## A fixed brake.
	const LEVEL := "level"


## Which of its parts leads the home page.
class HomeLayout:
	## Nothing ridden and nothing planned, and there are steps to get going.
	const FIRST_START := "first_start"
	## A plan or a session says what today holds, and it holds something.
	const TODAY := "today"
	## The same with nothing on today: today is a line, and the ways into a ride lead.
	const REST := "rest"
	## The ways into a ride.
	const RIDE := "ride"


## What kind of ride it is, in a word.
class KindWord:
	## A workout with power targets.
	const WORKOUT := "workout"
	## An FTP test.
	const FTP_TEST := "ftp_test"
	## A road whose slope is up to the rider.
	const SLOPE := "slope"
	## A fixed brake.
	const LEVEL := "level"
	## The gradient of the course.
	const COURSE := "course"


## How the link stands.
class LinkState:
	## There is none.
	const NOT_LINKED := "not_linked"
	## The rider is to agree in his browser.
	const SIGNING_IN := "signing_in"
	## Rides can be sent.
	const LINKED := "linked"
	## There is one that Strava no longer accepts.
	const REFUSED := "refused"


## Where a look stands, for the rider.
class LookWord:
	## It is being made: "Looking at your ride".
	const WRITING := "writing"
	## See the text.
	const READY := "ready"
	## It was not made.
	const FAILED := "failed"


## What a `RaceMark` is.
class MarkKind:
	## A lap begins.
	const LAP := "lap"
	## Somebody attacks.
	const ATTACK := "attack"


## What the matching of trainer and power meter does.
class MatchingWord:
	## The trainer is matched to the power meter.
	const ON := "on"
	## The rider has turned it off.
	const OFF := "off"
	## The trainer is itself the reference.
	const NOT_NEEDED := "not_needed"


## How the rider is to the pace.
class PaceWord:
	## The field goes slower for him, or stands.
	const FIELD_WAITS := "field_waits"
	## Neither that nor held.
	const ON_PACE := "on_pace"
	## He is right behind the car, gives more than that takes, and is held there.
	const HELD := "held"


## What has stopped the clock.
class PauseWord:
	## The rider asked for it.
	const ASKED := "asked"
	## Nobody pedals.
	const NOT_PEDALLING := "not_pedalling"
	## The trainer is lost.
	const TRAINER_LOST := "trainer_lost"
	## No meter tells the power, in a race.
	const POWER_LOST := "power_lost"
	## The computer slept.
	const SLEPT := "slept"


## A day of a plan's week, Monday first.
class PlanDay:
	## The first.
	const MONDAY := "monday"
	## The second.
	const TUESDAY := "tuesday"
	## The third.
	const WEDNESDAY := "wednesday"
	## The fourth.
	const THURSDAY := "thursday"
	## The fifth.
	const FRIDAY := "friday"
	## The sixth.
	const SATURDAY := "saturday"
	## The last.
	const SUNDAY := "sunday"


## How a ride met its session. The first that fits, in this order.
class PlanVerdict:
	## Efforts of the workout were left out or broken off.
	const EFFORTS_MISSING := "efforts_missing"
	## It took less than nine tenths of the time.
	const SHORTER := "shorter"
	## Its load is less than four fifths of what was planned.
	const EASIER := "easier"
	## It took more than a quarter longer.
	const LONGER := "longer"
	## Its load is more than a third higher.
	const HARDER := "harder"
	## None of these.
	const AS_PLANNED := "as_planned"


## Whose power counts.
class PowerSource:
	## The power meter: the pedals.
	const POWER_METER := "power_meter"
	## The trainer.
	const TRAINER := "trainer"


## What an attempt at a platform met.
class ProblemKind:
	## There is no connection.
	const OFFLINE := "offline"
	## It was sent and no answer came.
	const NO_ANSWER := "no_answer"
	## The key or token is not accepted.
	const UNAUTHORISED := "unauthorised"
	## Too much was asked.
	const RATE_LIMITED := "rate_limited"
	## It has no such thing.
	const NOT_FOUND := "not_found"
	## It does not want it; why, in `SyncProblem::said`.
	const REFUSED := "refused"
	## The app has nothing it could hand over, so the platform was not asked; why, in
	## `SyncProblem::said`.
	const UNSENDABLE := "unsendable"
	## It takes nothing from the account for now.
	const SUSPENDED := "suspended"
	## It has a fault of its own.
	const SERVER_FAULT := "server_fault"
	## It answered something the app does not understand.
	const NOT_UNDERSTOOD := "not_understood"
	## It cannot do it; what, in `SyncProblem::said`.
	const NOT_SUPPORTED := "not_supported"
	## The workout of a session cannot be written for the platform.
	const UNWRITABLE_WORKOUT := "unwritable_workout"
	## The platform was handed a file and has not finished it.
	const UNFINISHED := "unfinished"
	## This computer's own data could not be read or written.
	const LOCAL := "local"
	## The thing itself cannot be read on this computer.
	const UNREADABLE := "unreadable"
	## The sessions here could not be read, so nothing was compared.
	const SESSIONS_UNREAD := "sessions_unread"
	## Noted before the kind was kept.
	const EARLIER := "earlier"


## A figure of the profile.
class ProfileField:
	const WEIGHT_KG := "weight_kg"
	const HEIGHT_CM := "height_cm"
	const BIRTH_YEAR := "birth_year"
	const SEX := "sex"
	const FTP_W := "ftp_w"
	const INDOOR_FTP_W := "indoor_ftp_w"
	const MAX_HEART_RATE := "max_heart_rate"
	const THRESHOLD_HEART_RATE := "threshold_heart_rate"
	const RESTING_HEART_RATE := "resting_heart_rate"
	const POWER_ZONES := "power_zones"
	const HEART_RATE_ZONES := "heart_rate_zones"


## Whether the ride advances.
class Progress:
	## It waits for the first pedal stroke.
	const READY := "ready"
	## The timer runs.
	const RIDING := "riding"
	## The rider asked for a pause, and ends it.
	const PAUSED := "paused"
	## The legs stopped; pedalling goes on with it.
	const PAUSED_NOT_PEDALLING := "paused_not_pedalling"
	## The trainer is lost; its return and pedalling go on with it.
	const PAUSED_TRAINER_LOST := "paused_trainer_lost"
	## In a race no meter tells the power any more; one that does and pedalling go on with it.
	const PAUSED_POWER_LOST := "paused_power_lost"
	## The computer slept; pedalling goes on with it.
	const PAUSED_SLEPT := "paused_slept"
	## The last step is done.
	const FINISHED := "finished"


## Where a proposal stands.
class ProposalStatus:
	## The rider has not decided.
	const PENDING := "pending"
	## The rider said yes, and it was carried out. It stays so if it is taken back later: see
	## `Decision::undone_at`.
	const ACCEPTED := "accepted"
	## The rider said no.
	const DECLINED := "declined"
	## Nobody decided while it could be decided on: its time has passed, or it was closed
	## (`Decision::closed_because`).
	const EXPIRED := "expired"


## What a proposal is about: where in the app it belongs.
class ProposalTopic:
	## The rider's figures.
	const RIDER := "rider"
	## The settings.
	const SETTINGS := "settings"
	## Sessions of the calendar.
	const CALENDAR := "calendar"
	## Workouts of the library.
	const LIBRARY := "library"
	## A plan.
	const PLAN := "plan"


## Where a ride stands with Strava, in a word.
class PublicationWord:
	## The rider has not answered.
	const OPEN := "open"
	## It is not from here: whoever recorded it publishes it.
	const NOT_AVAILABLE := "not_available"
	## He does not want to.
	const DECLINED := "declined"
	## It is to be sent.
	const WAITING := "waiting"
	## It is there.
	const PUBLISHED := "published"
	## It was refused there.
	const REFUSED := "refused"


## Which of the three a quick start is, and which kind of ride was ridden last.
class QuickKind:
	## A ride without targets.
	const FREE := "free"
	## A race.
	const RACE := "race"
	## A workout with targets.
	const WORKOUT := "workout"


## What can happen to a rider.
class RaceNewsKind:
	## He tries to get away.
	const ATTACK := "attack"
	## He is ahead of the bunch.
	const AWAY := "away"
	## The bunch has him back.
	const CAUGHT := "caught"
	## He could not stay with the bunch.
	const DROPPED := "dropped"
	## He is in the bunch again.
	const BACK := "back"
	## He crossed the line.
	const FINISHED := "finished"


## What a brief notice is about.
class RaceNoticeKind:
	## The flag has dropped after a neutral roll-out.
	const FLAG := "flag"
	## The last kilometre has begun.
	const LAST_KILOMETRE := "last_kilometre"
	## A lap is over and it was not the last.
	const LAPS_TO_GO := "laps_to_go"


## How far a race is.
class RaceStageWord:
	## The rider has not crossed the line. Before the start, too, and while the field rolls out.
	const RACING := "racing"
	## He is over the line, and others are not.
	const FINISHED := "finished"
	## Everybody is, or the ride has been ended.
	const OVER := "over"


## What a reading measures.
class ReadingKind:
	## Power, in watts.
	const POWER := "power"
	## Heart rate, in beats a minute.
	const HEART_RATE := "heart_rate"
	## Cadence, in revolutions a minute.
	const CADENCE := "cadence"
	## Temperature, in °C.
	const TEMPERATURE := "temperature"


## Whether a ride is open.
class ReviewStage:
	## None is.
	const CLOSED := "closed"
	## One is.
	const OPEN := "open"
	## One was to be opened, and cannot be shown.
	const FAILED := "failed"


## Which page a ride has before it, in the words of `choose`. There are few of them, and what
## makes the ride hard is not among them: that is `KindWord`.
class RidePage:
	## A workout with targets.
	const WORKOUT := "workout"
	## An FTP test: which one is chosen there.
	const FTP_TEST := "ftp_test"
	## A ride without targets, along whatever road.
	const FREE := "free"
	## A race against simulated riders.
	const RACE := "race"


## What became of a ride.
class RideResult:
	## It is saved.
	const SAVED := "saved"
	## It is saved, and its FIT file could not be made.
	const SAVED_WITHOUT_FILE := "saved_without_file"
	## It is recorded and not in the calendar yet.
	const NOT_IN_CALENDAR := "not_in_calendar"
	## It could not be saved. Its recording is safe.
	const NOT_SAVED := "not_saved"
	## The rider has discarded it.
	const DISCARDED := "discarded"
	## He has discarded it, and its files could not be deleted.
	const NOT_DELETED := "not_deleted"
	## Nothing of it was worth keeping.
	const NOT_KEPT := "not_kept"


## What a row of the list is.
class RowKind:
	## A step.
	const STEP := "step"
	## The head of a repeat.
	const REPEAT := "repeat"


## How the ride stands there, for the colour or the mark of the row.
class RowStatus:
	## Nothing is under way.
	const NONE := "none"
	## It is on its way.
	const WORKING := "working"
	## It is there.
	const GOOD := "good"
	## It is not going by itself.
	const TROUBLE := "trouble"


## Where a search for devices stands, in a word.
class SearchState:
	## None is going on.
	const IDLE := "idle"
	## Looking.
	const SEARCHING := "searching"
	## It could not be done.
	const FAILED := "failed"


## Which service a row is about.
class ServiceId:
	## intervals.icu.
	const INTERVALS_ICU := "intervals_icu"
	## Strava.
	const STRAVA := "strava"
	## This computer.
	const LOCAL := "local"


## Who decides on the virtual gear.
class ShiftingWord:
	## The rider, chainrings and sprockets separately.
	const MANUAL := "manual"
	## The rider, up and down one sequence; the chainring follows.
	const SYNCHRO := "synchro"


## Who or what something came from.
class Source:
	## The rider, by hand.
	const USER := "user"
	## The coach.
	const COACH := "coach"
	## The app itself, from what it measured.
	const APP := "app"
	## A file.
	const IMPORT := "import"
	## A platform it is synchronised with.
	const SYNC := "sync"


## Where the ride is.
class StageWord:
	## There is none.
	const IDLE := "idle"
	## It is being started.
	const STARTING := "starting"
	## It is ridden, or waits for the first pedal stroke.
	const RIDING := "riding"
	## It is over: it is being saved and the trainer released.
	const ENDING := "ending"
	## It is over and everything is done.
	const OVER := "over"


## What the rider does about the wheel ahead.
class StanceWord:
	## He rides by himself.
	const FREE := "free"
	## He is kept on a wheel.
	const HOLDING := "holding"
	## He goes past.
	const PASSING := "passing"
	## He was at the front, has eased off, and lets the others by.
	const FALLING_BACK := "falling_back"


## How steep a piece of road is, in the classes the profile is coloured by.
class Steepness:
	## Below 0 %.
	const DOWNHILL := "downhill"
	## 0 to 3 %.
	const EASY := "easy"
	## 3 to 6 %.
	const MODERATE := "moderate"
	## 6 to 9 %.
	const HARD := "hard"
	## 9 % and more.
	const STEEP := "steep"


## What a `FirstStep` is about.
class StepKind:
	## Connecting a trainer: the Devices page.
	const TRAINER := "trainer"
	## Weight and FTP: the Rider page.
	const RIDER := "rider"
	## Finding the FTP with a test.
	const FTP_TEST := "ftp_test"


## How a bot rides.
class Style:
	## Evenly, taking its turn in the wind.
	const STEADY := "steady"
	## Waits for the climbs.
	const CLIMBER := "climber"
	## Waits for the finish.
	const SPRINTER := "sprinter"
	## Tries to get away.
	const ATTACKER := "attacker"
	## Stays behind others.
	const WHEEL_SUCKER := "wheel_sucker"


class TargetKind:
	const STEADY := "steady"
	const RANGE := "range"
	const RAMP := "ramp"
	const FREE_RIDE := "free_ride"


## What became of the trainer.
class TrainerState:
	## It was released.
	const RELEASED := "released"
	## It was not held.
	const WAS_FREE := "was_free"
	## It may still hold a load.
	const NOT_RELEASED := "not_released"


## Where a ride stands with a platform it is sent to, in a word.
class TransferWord:
	## It is not there and not meant to be.
	const NOT_SENT := "not_sent"
	## It is there.
	const SENT := "sent"
	## It is still to be sent.
	const WAITING := "waiting"
	## It was given up.
	const REFUSED := "refused"


## The groups of the library, in the order they are listed.
class WorkoutGroup:
	## Of no plan: the rider's own, however they came.
	const OWN := "own"
	## Of no plan: those that came with the app.
	const STARTER := "starter"
	## A plan's, each plan by itself.
	const PLAN := "plan"


## What says where the worlds are.
class WorldsFrom:
	## Whoever started the app has named it.
	const LAUNCH := "launch"
	## It is the app's own, installed with it.
	const APP := "app"


## The heart rate that zones are a percentage of.
class ZoneBasis:
	## The threshold heart rate.
	const THRESHOLD := "threshold"
	## The highest heart rate.
	const MAX := "max"


# ---- The objects


## A ride against the session it fulfilled.
class AgainstPlan:
	extends Read

	## The session.
	var session: String:
		get:
			return raw["session"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## What was planned.
	var planned: CardNumbers:
		get:
			return CardNumbers.new(raw["planned"])

	## How the ride met it. A word of `PlanVerdict`.
	var verdict: String:
		get:
			return raw["verdict"]

	## That in words: "done as planned", "done, 2 of 3 efforts".
	var verdict_text: String:
		get:
			return raw["verdict_text"]

	## What was planned, and how close he came to it, in a line: "Planned 1 h 05, load 66 · 97 % of
	## the efforts' time on target". What is not known is left out; empty if nothing is.
	var text: String:
		get:
			return raw["text"]


## What comes at some distance.
class Ahead:
	extends Read

	## In how many metres.
	var in_m: float:
		get:
			return raw["in_m"]

	## The gradient of the 200 m from there.
	var gradient_percent: float:
		get:
			return raw["gradient_percent"]

	## How steep that is. A word of `Steepness`.
	var steepness: String:
		get:
			return raw["steepness"]


## Something out of the ordinary that lasts.
class AlertText:
	extends Read

	## In a few words.
	var title: String:
		get:
			return raw["title"]

	## What it means, and what to do about it.
	var explanation: String:
		get:
			return raw["explanation"]

	## Both in a line: "Paused. Pedal to go on."
	var text: String:
		get:
			return raw["text"]


## A whole number that is made smaller or larger step by step.
class Amount:
	extends Read

	## It.
	var value: int:
		get:
			return int(raw["value"])

	## It in words: "3 laps".
	var value_text: String:
		get:
			return raw["value_text"]

	## The lowest value.
	var min: int:
		get:
			return int(raw["min"])

	## The highest value.
	var max: int:
		get:
			return int(raw["max"])

	## Its unit; empty if it has none.
	var unit: String:
		get:
			return raw["unit"]


## A mark on an axis of figures.
class AxisMark:
	extends Read

	## Where.
	var value: float:
		get:
			return raw["value"]

	## "20".
	var label: String:
		get:
			return raw["label"]


## A bicycle, real or virtual: what decides how fast a power takes it.
class Bike:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Mass of the bicycle and of what is worn and carried, in kg.
	var mass_kg: float:
		get:
			return raw["mass_kg"]

	## Drag area of rider and bicycle, in m².
	var drag_area_m2: float:
		get:
			return raw["drag_area_m2"]

	## Rolling resistance coefficient.
	var rolling_resistance: float:
		get:
			return raw["rolling_resistance"]

	## Share of the power that reaches the road, 0 to 1.
	var drivetrain_efficiency: float:
		get:
			return raw["drivetrain_efficiency"]

	## Circumference of the wheels, in mm.
	var wheel_circumference_mm: int:
		get:
			return int(raw["wheel_circumference_mm"])

	## Its gears, for rides with virtual shifting. May be null.
	var gearing: Variant:
		get:
			return raw.get("gearing")

	## Whether it is the one used unless another is chosen. At most one is.
	var is_default: bool:
		get:
			return raw["is_default"]


## One stretch as a block. Positions and heights are fractions of the strip.
class Block:
	extends Read

	## Left edge.
	var left: float:
		get:
			return raw["left"]

	## Right edge.
	var right: float:
		get:
			return raw["right"]

	## Height of the left side.
	var left_height: float:
		get:
			return raw["left_height"]

	## Height of the right side.
	var right_height: float:
		get:
			return raw["right_height"]

	## Zone of its mean power; none for a free stretch, or if no power was measured. An int, or
	## null.
	var zone: Variant:
		get:
			var value: Variant = raw["zone"]
			return null if value == null else int(value)

	## It has no target on purpose, and is no rest: the rider chooses his power there. Its height is
	## then the power it is meant for, if there is one. Never so of what was ridden, which has its
	## power.
	var is_free: bool:
		get:
			return raw["is_free"]

	## Its height means something: a target, what a free stretch is meant for, or what was measured.
	## If not, there is no height to draw; the sides hold half of the FTP then.
	var has_height: bool:
		get:
			return raw["has_height"]


## A repeat over the shape.
class Bracket:
	extends Read

	## Which.
	var id: int:
		get:
			return int(raw["id"])

	## Left end, as a share of the axis.
	var left: float:
		get:
			return raw["left"]

	## Right end.
	var right: float:
		get:
			return raw["right"]

	## How many repeats hold it: 0 for the outermost.
	var depth: int:
		get:
			return int(raw["depth"])

	## "3 ×"
	var text: String:
		get:
			return raw["text"]

	## It is the chosen one.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]


## A session, a ride, or both in one, as the calendar shows it.
class CalendarCard:
	extends Read

	## The planned session, if there is one. An identifier, or null.
	var session: Variant:
		get:
			return raw["session"]

	## The ride, if there is one. An identifier, or null.
	var ride: Variant:
		get:
			return raw["ride"]

	## Where it stands. A word of `CardStatus`.
	var status: String:
		get:
			return raw["status"]

	## That in words: "Missed".
	var status_text: String:
		get:
			return raw["status_text"]

	## What can be done with it. Old: read `CalendarCard.offers`.
	var actions: Array:
		get:
			return raw["actions"]

	## The same, ready to be sent.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## The numbers: of the ride if there is one, else of the plan.
	var numbers: CardNumbers:
		get:
			return CardNumbers.new(raw["numbers"])

	## The load with its name: "Load 66", or "Est. load 72" of what is not ridden yet. A text, or
	## null.
	var load_label: Variant:
		get:
			return raw["load_label"]

	## It in a line: "Fri 25 Dec 2026 · 1 h 10 · estimated load 72", and where it stands unless it
	## is planned and to come.
	var facts_text: String:
		get:
			return raw["facts_text"]

	## What was planned, for a ride that fulfilled a session. May be null.
	var planned: CardNumbers:
		get:
			var value: Variant = raw["planned"]
			return CardNumbers.new(value) if value is Dictionary else null

	## The small picture: a ride's as it was ridden, a session's as planned.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## Notes on the session.
	var notes: String:
		get:
			return raw["notes"]

	## What to say about it: its notes, or without any its workout in a sentence; of a race with a
	## name of its own what came of it.
	var description: String:
		get:
			return raw["description"]

	## The day it was first planned for, if it was moved. A day, "2026-12-25", or null. Old: read
	## `CalendarCard.moved_from_date, CalendarCard.moved_from_text`.
	var moved_from: Variant:
		get:
			return raw["moved_from"]

	## The same. A day, "2026-12-25", or null.
	var moved_from_date: Variant:
		get:
			return raw["moved_from_date"]

	## That in words: "Fri 25 Dec". A text, or null.
	var moved_from_text: Variant:
		get:
			return raw["moved_from_text"]

	## Whether the ride was recorded elsewhere and taken in.
	var is_imported: bool:
		get:
			return raw["is_imported"]

	## Present if it can be dragged to another day: it can be moved, and is not being ridden. May be
	## null.
	var drag: CardDrag:
		get:
			var value: Variant = raw["drag"]
			return CardDrag.new(value) if value is Dictionary else null

	## The sessions a ride that was none can be dragged onto, of those shown.
	var link_targets: Array[LinkTarget]:
		get:
			var all: Array[LinkTarget] = []
			for one: Dictionary in raw["link_targets"]:
				all.append(LinkTarget.new(one))
			return all


## The calendar.
class CalendarState:
	extends Read

	## The day it is. A day, "2026-12-25".
	var today: String:
		get:
			return raw["today"]

	## The month they are of, in words: "December 2026". That of today, for the usual weeks. Old:
	## read `CalendarState.month_text`.
	var month: String:
		get:
			return raw["month"]

	## The same.
	var month_text: String:
		get:
			return raw["month_text"]

	## The first day of that month. A day, "2026-12-25".
	var month_date: String:
		get:
			return raw["month_date"]

	## Shows the month before it. May be null.
	var previous: Offer:
		get:
			var value: Variant = raw["previous"]
			return Offer.new(value) if value is Dictionary else null

	## Shows the month after it. May be null.
	var following: Offer:
		get:
			var value: Variant = raw["following"]
			return Offer.new(value) if value is Dictionary else null

	## A day of the month before that one, for `App::show_month`. A day, "2026-12-25". Old: read
	## `CalendarState.previous`.
	var month_before: String:
		get:
			return raw["month_before"]

	## A day of the month after it. A day, "2026-12-25". Old: read `CalendarState.following`.
	var month_after: String:
		get:
			return raw["month_after"]

	## The weeks shown, oldest first.
	var weeks: Array[Week]:
		get:
			var all: Array[Week] = []
			for one: Dictionary in raw["weeks"]:
				all.append(Week.new(one))
			return all

	## The next session to ride. May be null.
	var next: NextSession:
		get:
			var value: Variant = raw["next"]
			return NextSession.new(value) if value is Dictionary else null

	## With nothing in the weeks shown and nothing to come: the ways on. A text, or null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]


## What goes with a card that is dragged.
class CardDrag:
	extends Read

	## What else to say over a day, of a session of a plan: "moves the day only, not the plan". A
	## text, or null.
	var note_text: Variant:
		get:
			return raw["note_text"]


## The numbers of a card; each only if it is known.
class CardNumbers:
	extends Read

	## Time ridden, or planned. May be null.
	var duration: Span:
		get:
			var value: Variant = raw["duration"]
			return Span.new(value) if value is Dictionary else null

	## Distance in metres. A float, or null.
	var distance_m: Variant:
		get:
			return raw["distance_m"]

	## That in words: "31 km". A text, or null.
	var distance_text: Variant:
		get:
			return raw["distance_text"]

	## Average heart rate in bpm. A float, or null.
	var average_heart_rate: Variant:
		get:
			return raw["average_heart_rate"]

	## That in words: "142 bpm". A text, or null.
	var average_heart_rate_text: Variant:
		get:
			return raw["average_heart_rate_text"]

	## Normalized power in watts. A float, or null.
	var normalized_power_w: Variant:
		get:
			return raw["normalized_power_w"]

	## That in words: "171 W". A text, or null.
	var normalized_power_text: Variant:
		get:
			return raw["normalized_power_text"]

	## Load; of a planned session an estimate. A float, or null.
	var load: Variant:
		get:
			return raw["load"]

	## That in words: "57". A text, or null.
	var load_text: Variant:
		get:
			return raw["load_text"]

	## Why there is no load, if that is for want of an FTP. A text, or null.
	var no_ftp_text: Variant:
		get:
			return raw["no_ftp_text"]


## Where a ride can go on.
class CarryOnPlace:
	extends Read

	## What the command takes. A word of `CarryOnFrom`.
	var from: String:
		get:
			return raw["from"]

	## It on a button: "At 41:12, where it stopped". Old: read `Offer.label`.
	var label: String:
		get:
			return raw["label"]

	## What happens then, for the rider.
	var text: String:
		get:
			return raw["text"]


## What carrying an interrupted ride on means.
class CarryingOn:
	extends Read

	## Where the ride can go on, the usual place first. Old: read `UnfinishedRide.offers`.
	var places: Array[CarryOnPlace]:
		get:
			var all: Array[CarryOnPlace] = []
			for one: Dictionary in raw["places"]:
				all.append(CarryOnPlace.new(one))
			return all

	## The devices it would use, as before any ride.
	var devices: Array[DeviceReadiness]:
		get:
			var all: Array[DeviceReadiness] = []
			for one: Dictionary in raw["devices"]:
				all.append(DeviceReadiness.new(one))
			return all

	## Which of them have to be there first, a sentence each. The others may come later. Nothing: it
	## can go on now.
	var missing: Array:
		get:
			return raw["missing"]


## A change in words.
class ChangeLine:
	extends Read

	## The day of the calendar it is about, as it was before the change, also when the change has
	## been made; none if it is about something else. A day, "2026-12-25", or null.
	var date: Variant:
		get:
			return raw["date"]

	## That in words: "Fri 25 Dec". A text, or null. Old: read `ChangeLine.date_text`.
	var day: Variant:
		get:
			return raw["day"]

	## The same. A text, or null.
	var date_text: Variant:
		get:
			return raw["date_text"]

	## What changes: "Sweet spot 3 × 12 moves to Sat 26 Dec".
	var text: String:
		get:
			return raw["text"]

	## Everything it changes, field by field; of what is added all there is, of what is removed all
	## there was. The steps of a workout are in `workout`.
	var fields: Array[FieldChange]:
		get:
			var all: Array[FieldChange] = []
			for one: Dictionary in raw["fields"]:
				all.append(FieldChange.new(one))
			return all

	## The workout before and after, if it is another, or comes or goes with the change. May be
	## null.
	var workout: WorkoutChange:
		get:
			var value: Variant = raw["workout"]
			return WorkoutChange.new(value) if value is Dictionary else null


## Where fitness, fatigue and form go if the followed plans are ridden as written.
class ChartForecast:
	extends Read

	## The place of its first point, which is where the past was last certain: today, or yesterday
	## while a session of today is still to ride.
	var start: int:
		get:
			return int(raw["start"])

	## Fitness from there on.
	var fitness: Array:
		get:
			return raw["fitness"]

	## Fatigue, the same days.
	var fatigue: Array:
		get:
			return raw["fatigue"]

	## Form, cut into stretches of one zone.
	var form_runs: Array[ZoneRun]:
		get:
			var all: Array[ZoneRun] = []
			for one: Dictionary in raw["form_runs"]:
				all.append(ZoneRun.new(one))
			return all

	## "If you ride the plan as written".
	var ahead_legend_text: String:
		get:
			return raw["ahead_legend_text"]

	## What it takes for granted, and what it leaves out.
	var note_text: String:
		get:
			return raw["note_text"]


## A period of the chart. It runs from `Self::first` to `Self::last`, which lies no further
## ahead of today than the period is long, whatever history there is behind.
class ChartPeriod:
	extends Read

	## "6 weeks".
	var label: String:
		get:
			return raw["label"]

	## Its first place.
	var first: int:
		get:
			return int(raw["first"])

	## Its last: what is ahead of it is not shown.
	var last: int:
		get:
			return int(raw["last"])

	## The top of the axis of fitness and fatigue, whose bottom is 0.
	var load_high: float:
		get:
			return raw["load_high"]

	## The marks of that axis.
	var load_marks: Array[AxisMark]:
		get:
			var all: Array[AxisMark] = []
			for one: Dictionary in raw["load_marks"]:
				all.append(AxisMark.new(one))
			return all

	## The bottom of the axis of form.
	var form_low: float:
		get:
			return raw["form_low"]

	## Its top.
	var form_high: float:
		get:
			return raw["form_high"]

	## The months that begin in it.
	var months: Array[DayMark]:
		get:
			var all: Array[DayMark] = []
			for one: Dictionary in raw["months"]:
				all.append(DayMark.new(one))
			return all

	## The goals of the forecast that lie in it.
	var goals: Array[DayMark]:
		get:
			var all: Array[DayMark] = []
			for one: Dictionary in raw["goals"]:
				all.append(DayMark.new(one))
			return all

	## Why the figures shown are lower than they would be; none if they are not. A text, or null.
	var note_text: Variant:
		get:
			return raw["note_text"]


## One value of a choice.
class ChoiceItem:
	extends Read

	## What is set.
	var value: String:
		get:
			return raw["value"]

	## What is shown.
	var label: String:
		get:
			return raw["label"]


## The chosen step or repeat.
class Chosen:
	extends Read

	## Which.
	var id: int:
		get:
			return int(raw["id"])

	## What it is. A word of `ChosenKind`.
	var kind: String:
		get:
			return raw["kind"]

	## "Step 2", "Repeat".
	var title_text: String:
		get:
			return raw["title_text"]

	## "in all 3 repeats", "steps 2 and 3, ridden in turn". A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## The fields of a step. May be null.
	var step: StepFields:
		get:
			var value: Variant = raw["step"]
			return StepFields.new(value) if value is Dictionary else null

	## The fields of a repeat. May be null.
	var repeat: RepeatFields:
		get:
			var value: Variant = raw["repeat"]
			return RepeatFields.new(value) if value is Dictionary else null

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## Where the ride goes, by name: for the buttons that open the picker.
class ChosenPlace:
	extends Read

	## The world; none for the plain screen. A text, or null.
	var world_id: Variant:
		get:
			return raw["world_id"]

	## Its name; "No world" for the plain screen.
	var world_name: String:
		get:
			return raw["world_name"]

	## The route.
	var route_id: String:
		get:
			return raw["route_id"]

	## Its name.
	var route_name: String:
		get:
			return raw["route_name"]


## The ride that is chosen.
class ChosenRide:
	extends Read

	## What kind it is. One of "workout", {"ftp_test": ...}, {"slope": ...}, {"level": ...},
	## "course". Old: read `ChosenRide.ride_kind, ChosenRide.protocol, ChosenRide.slope_percent,
	## ChosenRide.level_percent`.
	var kind: Variant:
		get:
			return raw["kind"]

	## That in words: "ERG: the trainer holds the target".
	var kind_text: String:
		get:
			return raw["kind_text"]

	## Which page it has before it: that of a workout, of an FTP test, of a free ride, or of a race.
	## A word of `RidePage`.
	var page: String:
		get:
			return raw["page"]

	## What kind it is, in a word. A word of `KindWord`.
	var ride_kind: String:
		get:
			return raw["ride_kind"]

	## The FTP test it is; none if it is none. A word of `FtpProtocol`, or null.
	var protocol: Variant:
		get:
			return raw["protocol"]

	## The slope it begins with; none if it is no ride with a slope. A float, or null.
	var slope_percent: Variant:
		get:
			return raw["slope_percent"]

	## The brake; none if it is no ride with a fixed one. A float, or null.
	var level_percent: Variant:
		get:
			return raw["level_percent"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## What to say about it: the notes of the session, what the workout says of itself, or the
	## workout in a sentence. Empty for a ride without a plan.
	var description: String:
		get:
			return raw["description"]

	## The session it would fulfil. An identifier, or null.
	var session: Variant:
		get:
			return raw["session"]

	## The day that is planned for. A day, "2026-12-25", or null. Old: read
	## `ChosenRide.planned_date`.
	var planned_for: Variant:
		get:
			return raw["planned_for"]

	## That in words: "Fri 25 Dec". A text, or null. Old: read `ChosenRide.planned_date_text`.
	var planned_day: Variant:
		get:
			return raw["planned_day"]

	## The day that is planned for. A day, "2026-12-25", or null.
	var planned_date: Variant:
		get:
			return raw["planned_date"]

	## That in words: "Fri 25 Dec". A text, or null.
	var planned_date_text: Variant:
		get:
			return raw["planned_date_text"]

	## Its workout at the intensity chosen, if it has one. May be null.
	var workout: WorkoutPreview:
		get:
			var value: Variant = raw["workout"]
			return WorkoutPreview.new(value) if value is Dictionary else null


## The route the next ride goes along, whether a picker is open or not.
class ChosenRouteState:
	extends Read

	## It; none if it is not there any more. May be null.
	var route: ShownRoute:
		get:
			var value: Variant = raw["route"]
			return ShownRoute.new(value) if value is Dictionary else null


## A piece of a climb.
class ClimbStretch:
	extends Read

	## Where it begins, in metres from the start of the lap.
	var from_m: float:
		get:
			return raw["from_m"]

	## Where it ends.
	var to_m: float:
		get:
			return raw["to_m"]

	## Its mean gradient.
	var gradient_percent: float:
		get:
			return raw["gradient_percent"]

	## That in words: "8 %".
	var text: String:
		get:
			return raw["text"]

	## How steep that is. A word of `Steepness`.
	var steepness: String:
		get:
			return raw["steepness"]


## What the coach says on the home screen: what he has just changed without asking, or else the
## first paragraph of his latest note in the coaching log. He writes it there like any note;
## what the rider need not read goes below an empty line.
class CoachLine:
	extends Read

	## The line, cut short if it is long.
	var text: String:
		get:
			return raw["text"]

	## When he wrote it.
	var at_unix_ms: int:
		get:
			return int(raw["at_unix_ms"])

	## That day in words: "Thu 24 Dec". Old: read `CoachLine.written_text`.
	var day: String:
		get:
			return raw["day"]

	## The same.
	var written_text: String:
		get:
			return raw["written_text"]

	## The change the line announces, if it announces one that was made without asking: what to give
	## `App::undo`. An identifier, or null. Old: read `CoachLine.offers`.
	var undo: Variant:
		get:
			return raw["undo"]

	## What can be done about it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The coach's look at a ride, on the page of the ride.
class CoachLook:
	extends Read

	## Where it stands. A word of `LookWord`.
	var state: String:
		get:
			return raw["state"]

	## What he says of it, one short paragraph; only when ready. A text, or null.
	var text: Variant:
		get:
			return raw["text"]

	## That it was not made, in one quiet sentence; only then. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## That it was not made for want of a coach: to be installed, or signed in to, in Settings >
	## Coach.
	var wants_settings: bool:
		get:
			return raw["wants_settings"]

	## To have it made after all, a command of the chat; only when it was not. A dictionary, or
	## null.
	var retry: Variant:
		get:
			return raw["retry"]

	## To ask more about it: opens the conversation in which it is made, a command of the chat. None
	## if there is no such conversation. A dictionary, or null.
	var ask: Variant:
		get:
			return raw["ask"]


## A note of the coaching log.
class CoachNote:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## The day it is about. A day, "2026-12-25".
	var date: String:
		get:
			return raw["date"]

	## That in words: "Tue 22 Dec 2026". Old: read `CoachNote.about_text`.
	var day: String:
		get:
			return raw["day"]

	## The same.
	var about_text: String:
		get:
			return raw["about_text"]

	## That day as a heading in a list: "Tue 22 Dec", with the year if it is not this one.
	var heading_text: String:
		get:
			return raw["heading_text"]

	## Who wrote it. A word of `Source`.
	var source: String:
		get:
			return raw["source"]

	## That in words: "Your coach".
	var source_text: String:
		get:
			return raw["source_text"]

	## When.
	var at_unix_ms: int:
		get:
			return int(raw["at_unix_ms"])

	## That in words: "Tue 22 Dec, 18:41".
	var written_text: String:
		get:
			return raw["written_text"]

	## What it says.
	var text: String:
		get:
			return raw["text"]

	## What it is about besides.
	var links: Array:
		get:
			return raw["links"]

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The coaching log, for the rider to read and to put right: what is in it, the coach reads
## again in every conversation.
class CoachNotes:
	extends Read

	## The notes, the latest first.
	var notes: Array[CoachNote]:
		get:
			var all: Array[CoachNote] = []
			for one: Dictionary in raw["notes"]:
				all.append(CoachNote.new(one))
			return all

	## How many older ones there are.
	var older: int:
		get:
			return int(raw["older"])

	## That in words: "12 older notes are not shown". None if there are none. A text, or null.
	var older_text: Variant:
		get:
			return raw["older_text"]


## What the coach says on the home page.
class CoachSlot:
	extends Read

	## His latest word; none if he has written nothing lately. May be null.
	var line: CoachLine:
		get:
			var value: Variant = raw["line"]
			return CoachLine.new(value) if value is Dictionary else null

	## What stands in its place at a first start. A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## What is said when there is neither a word of the coach's, on the page or said last in a
	## conversation, nor `about_text`: the row is never empty. A text, or null.
	var fallback_text: Variant:
		get:
			return raw["fallback_text"]

	## How many changes of his wait for an answer.
	var proposals: int:
		get:
			return int(raw["proposals"])

	## That in words: "1 proposed change". A text, or null.
	var proposals_text: Variant:
		get:
			return raw["proposals_text"]


## A course in the library. The points stay in its file and are read when it is ridden (see
## `crate::course`).
class CourseInfo:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Its file, by its name in the directory of courses.
	var file: String:
		get:
			return raw["file"]

	## Length in metres.
	var length_m: float:
		get:
			return raw["length_m"]

	## Metres climbed.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## Whatever there is to say about it, such as where it came from.
	var note: Variant:
		get:
			return raw.get("note")


## A course as it is drawn.
class CourseView:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Its length in metres.
	var length_m: float:
		get:
			return raw["length_m"]

	## What it climbs, in metres.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## Its lowest altitude in metres.
	var lowest_m: float:
		get:
			return raw["lowest_m"]

	## Its highest altitude in metres.
	var highest_m: float:
		get:
			return raw["highest_m"]

	## Whether it begins again when it is over: a world. Its length is then that of one lap.
	var is_repeating: bool:
		get:
			return raw["is_repeating"]

	## Whether its end is its start.
	var is_loop: bool:
		get:
			return raw["is_loop"]

	## The profile in slices of equal length.
	var slices: Array[Slice]:
		get:
			var all: Array[Slice] = []
			for one: Dictionary in raw["slices"]:
				all.append(Slice.new(one))
			return all

	## The road seen from above: x to the east and y to the north, both from 0 to 1 in the same
	## scale. Empty if the course has no places.
	var map: Array:
		get:
			return raw["map"]


## A day.
class Day:
	extends Read

	## Which. A day, "2026-12-25".
	var date: String:
		get:
			return raw["date"]

	## What stands in its corner: "25", and "1 Jan" for the first of a month. Old: read
	## `Day.date_text`.
	var label: String:
		get:
			return raw["label"]

	## The same.
	var date_text: String:
		get:
			return raw["date_text"]

	## It is the day it is.
	var is_today: bool:
		get:
			return raw["is_today"]

	## It is over.
	var is_past: bool:
		get:
			return raw["is_past"]

	## It takes a session that is dragged: it is not over.
	var takes_drop: bool:
		get:
			return raw["takes_drop"]

	## What a session held over it says, "To Sat 26"; none if it takes none. A text, or null.
	var drop_text: Variant:
		get:
			return raw["drop_text"]

	## It is of the month that is shown, and not of one beside it.
	var is_in_month: bool:
		get:
			return raw["is_in_month"]

	## What to say where there is nothing planned nor ridden: "Rest". None if there is. A text, or
	## null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]

	## What was planned and ridden, in this order: planned sessions, with the ride that fulfilled
	## them, then other rides.
	var cards: Array[CalendarCard]:
		get:
			var all: Array[CalendarCard] = []
			for one: Dictionary in raw["cards"]:
				all.append(CalendarCard.new(one))
			return all


## A mark along the days: a month, or a goal.
class DayMark:
	extends Read

	## Its place.
	var at: int:
		get:
			return int(raw["at"])

	## "Nov", "Jan 2027", "Club hill climb · 3 Apr".
	var text: String:
		get:
			return raw["text"]


## A device that is remembered.
class DeviceCard:
	extends Read

	## Its address, by which commands name it.
	var address: String:
		get:
			return raw["address"]

	## What to call it.
	var name: String:
		get:
			return raw["name"]

	## As `kind_text`. Old: read `DeviceCard.kind_text`.
	var kind: String:
		get:
			return raw["kind"]

	## What it is: "Trainer", "Power meter", "Heart-rate strap".
	var kind_text: String:
		get:
			return raw["kind_text"]

	## How it is connected. A word of `Connection`.
	var connection: String:
		get:
			return raw["connection"]

	## That in words: "not in reach yet".
	var connection_text: String:
		get:
			return raw["connection_text"]

	## As `problem_text`. A text, or null. Old: read `DeviceCard.problem_text`.
	var problem: Variant:
		get:
			return raw["problem"]

	## Why it cannot be connected, once that was tried, or what may keep it silent. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## What it is used for. A word of `DeviceUse`.
	var used_as: String:
		get:
			return raw["used_as"]

	## That in words: "Power reference and cadence".
	var used_as_text: String:
		get:
			return raw["used_as_text"]

	## As `use_offers`. Old: read `DeviceCard.use_offers`.
	var uses: Array[UseItem]:
		get:
			var all: Array[UseItem] = []
			for one: Dictionary in raw["uses"]:
				all.append(UseItem.new(one))
			return all

	## What it could be used for, one of which holds. Only "Not used" until it has been connected
	## once.
	var use_offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["use_offers"]:
				all.append(Offer.new(one))
			return all

	## As `capabilities_text`, one by one. Old: read `DeviceCard.capabilities_text`.
	var capabilities: Array:
		get:
			return raw["capabilities"]

	## What it measures and does: "Power, cadence". Empty until it has been connected once.
	var capabilities_text: String:
		get:
			return raw["capabilities_text"]

	## It is made up, for trying the app without devices.
	var is_simulated: bool:
		get:
			return raw["is_simulated"]

	## What it is and how it is connected, in a line: "Trainer · connected".
	var about_text: String:
		get:
			return raw["about_text"]

	## What it could be used for. Only `DeviceUse::Nothing` until it has been connected once. Old:
	## read `DeviceCard.use_offers`.
	var possible_uses: Array:
		get:
			return raw["possible_uses"]

	## Charge of its battery in percent, now or when last heard; none from a device that does not
	## say, such as a trainer on the mains. An int, or null.
	var battery_percent: Variant:
		get:
			var value: Variant = raw["battery_percent"]
			return null if value == null else int(value)

	## Said when that is getting low, and only then: "Battery low, 15 %". A text, or null.
	var battery_low_text: Variant:
		get:
			return raw["battery_low_text"]

	## It is lent to a ride and cannot be forgotten now.
	var is_in_use: bool:
		get:
			return raw["is_in_use"]

	## Taking the load off it, if it is a trainer that can be released now. May be null. Old: read
	## `DeviceCard.offers`.
	var release: ReleaseOffer:
		get:
			var value: Variant = raw["release"]
			return ReleaseOffer.new(value) if value is Dictionary else null

	## To release it, give it another name, or forget it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A device of the ride to come.
class DeviceReadiness:
	extends Read

	## What for. A word of `DeviceRole`.
	var role: String:
		get:
			return raw["role"]

	## That in words: "Heart rate".
	var role_text: String:
		get:
			return raw["role_text"]

	## Which; none if none is remembered that could do it. A text, or null.
	var device: Variant:
		get:
			return raw["device"]

	## How it is connected. A word of `Connection`, or null.
	var connection: Variant:
		get:
			return raw["connection"]

	## That in words, as on the page of the devices; none without one. A text, or null.
	var connection_text: Variant:
		get:
			return raw["connection_text"]

	## Whether the ride can have it, in a word or two: "Ready", "Searching…", "Not set".
	var readiness_text: String:
		get:
			return raw["readiness_text"]

	## What it does in the ride, or what to do to get it.
	var text: String:
		get:
			return raw["text"]

	## Charge of its battery in percent. An int, or null.
	var battery_percent: Variant:
		get:
			var value: Variant = raw["battery_percent"]
			return null if value == null else int(value)

	## Said when that is getting low, and only then: "Battery low, 15 %". A text, or null.
	var battery_low_text: Variant:
		get:
			return raw["battery_low_text"]

	## Whether the ride cannot do without.
	var is_required: bool:
		get:
			return raw["is_required"]


## What one device measures now.
class DeviceReading:
	extends Read

	## The device's address.
	var address: String:
		get:
			return raw["address"]

	## The value that shows that it works. One of {"power_w": ...}, {"heart_rate": ...},
	## {"cadence_rpm": ...}, {"temperature_c": ...}. Old: read `DeviceReading.kind,
	## DeviceReading.number`.
	var value: Variant:
		get:
			return raw["value"]

	## That as text: "172 W".
	var text: String:
		get:
			return raw["text"]

	## What it measures, in a word. A word of `ReadingKind`.
	var kind: String:
		get:
			return raw["kind"]

	## The number, in the unit of the text.
	var number: float:
		get:
			return raw["number"]


## The devices.
class DevicesState:
	extends Read

	## Those remembered, in the order they were first used.
	var remembered: Array[DeviceCard]:
		get:
			var all: Array[DeviceCard] = []
			for one: Dictionary in raw["remembered"]:
				all.append(DeviceCard.new(one))
			return all

	## Those a search has found that are not remembered.
	var nearby: Array[NearbyDevice]:
		get:
			var all: Array[NearbyDevice] = []
			for one: Dictionary in raw["nearby"]:
				all.append(NearbyDevice.new(one))
			return all

	## As `search_state`, with the reason in it. One of "idle", "searching", {"failed": ...}. Old:
	## read `DevicesState.search_state`.
	var search: Variant:
		get:
			return raw["search"]

	## Where the search stands. A word of `SearchState`.
	var search_state: String:
		get:
			return raw["search_state"]

	## That in a sentence; none while there is none. A text, or null.
	var search_text: Variant:
		get:
			return raw["search_text"]

	## As `bar`. Old: read `DevicesState.bar`.
	var status: Array[StatusItem]:
		get:
			var all: Array[StatusItem] = []
			for one: Dictionary in raw["status"]:
				all.append(StatusItem.new(one))
			return all

	## The status bar: who sets the resistance, gives the power and the heart rate.
	var bar: Array[StatusItem]:
		get:
			var all: Array[StatusItem] = []
			for one: Dictionary in raw["bar"]:
				all.append(StatusItem.new(one))
			return all

	## To search, or to stop that.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## That the trainer's power counts because there is no power meter, whatever the rider prefers.
	## None with a meter, or without a trainer. A text, or null.
	var stand_in_text: Variant:
		get:
			return raw["stand_in_text"]


## One side of a difference: a value to choose.
class DifferenceSide:
	extends Read

	## What this side has: "Sat 26 Dec", "Deleted", "220 W".
	var text: String:
		get:
			return raw["text"]

	## What to say under it: that choosing it deletes something, or does not make the two sides the
	## same; empty otherwise.
	var caption: String:
		get:
			return raw["caption"]

	## It is chosen, and is done when the rider settles.
	var chosen: bool:
		get:
			return raw["chosen"]

	## What choosing it comes to. A word of `DifferenceEffect`.
	var effect: String:
		get:
			return raw["effect"]

	## Chooses it, or takes the choice back if it is chosen. Nothing is written by it.
	var offer: Offer:
		get:
			return Offer.new(raw["offer"])


## The foot of the list: what settling would do, and the button that does it.
class DifferencesFoot:
	extends Read

	## What the choices come to, or what was settled last, or that nothing is written yet.
	var line: String:
		get:
			return raw["line"]

	## Settles what is chosen; refused while nothing is. None without any difference. May be null.
	var settle: Offer:
		get:
			var value: Variant = raw["settle"]
			return Offer.new(value) if value is Dictionary else null


## An edge of the shape that is held.
class DragView:
	extends Read

	## Which.
	var id: int:
		get:
			return int(raw["id"])

	## Which edge. A word of `Edge`.
	var edge: String:
		get:
			return raw["edge"]

	## What it stands for now, to be shown at the pointer.
	var text: String:
		get:
			return raw["text"]


## The editor's page.
class EditorView:
	extends Read

	## The name, as typed.
	var name: String:
		get:
			return raw["name"]

	## What it is for.
	var description: String:
		get:
			return raw["description"]

	## Words to find it by.
	var tags: Array:
		get:
			return raw["tags"]

	## How long it takes.
	var duration: Span:
		get:
			return Span.new(raw["duration"])

	## Its length and its load in a line: "1 h 05 · estimated load 64".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## What it is about in a sentence; empty if nothing is to be told.
	var sentence_text: String:
		get:
			return raw["sentence_text"]

	## What is wrong with the name, the description or the tags. A text, or null.
	var head_problem_text: Variant:
		get:
			return raw["head_problem_text"]

	## The name is what is wrong.
	var is_name_wrong: bool:
		get:
			return raw["is_name_wrong"]

	## What is wrong with the steps as a whole: none, too many, too long. A text, or null.
	var list_problem_text: Variant:
		get:
			return raw["list_problem_text"]

	## Said in the list's place while it is empty. A text, or null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]

	## All that keeps it from being saved is what has not been entered yet: nothing is wrong, and
	## `save.refused_text` says what it needs.
	var is_incomplete: bool:
		get:
			return raw["is_incomplete"]

	## What it was opened on was changed or deleted meanwhile; `save` then keeps a copy. A text, or
	## null.
	var overtaken_text: Variant:
		get:
			return raw["overtaken_text"]

	## The shape, with its axis.
	var shape: Shape:
		get:
			return Shape.new(raw["shape"])

	## The steps and repeats, in the order of the list.
	var rows: Array[Row]:
		get:
			var all: Array[Row] = []
			for one: Dictionary in raw["rows"]:
				all.append(Row.new(one))
			return all

	## The fields of the chosen one. May be null.
	var chosen: Chosen:
		get:
			var value: Variant = raw["chosen"]
			return Chosen.new(value) if value is Dictionary else null

	## What can be put in.
	var adds: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["adds"]:
				all.append(Offer.new(one))
			return all

	## The edge that is held. May be null.
	var drag: DragView:
		get:
			var value: Variant = raw["drag"]
			return DragView.new(value) if value is Dictionary else null

	## It differs from what was opened.
	var is_changed: bool:
		get:
			return raw["is_changed"]

	## Keeping it.
	var save: Offer:
		get:
			return Offer.new(raw["save"])

	## Leaving without keeping it, which asks if something would be lost.
	var cancel: Offer:
		get:
			return Offer.new(raw["cancel"])

	## What saving asks before anything is written, while it is not answered. May be null.
	var question: SaveQuestion:
		get:
			var value: Variant = raw["question"]
			return SaveQuestion.new(value) if value is Dictionary else null


## One effort of a ride.
class Effort:
	extends Read

	## Its name: what the workout calls it, counted if there are several.
	var name: String:
		get:
			return raw["name"]

	## When it began, in ride time; `None` if it was not reached. A float, or null.
	var start_s: Variant:
		get:
			return raw["start_s"]

	## Time ridden in it.
	var ridden: Span:
		get:
			return Span.new(raw["ridden"])

	## Its planned length.
	var planned: Span:
		get:
			return Span.new(raw["planned"])

	## Whether it was ridden to its end, or nearly.
	var is_completed: bool:
		get:
			return raw["is_completed"]

	## Lowest and highest power planned, in watts; none in a free ride.
	var target_w: Variant:
		get:
			return raw["target_w"]

	## Average power. A float, or null.
	var average_power_w: Variant:
		get:
			return raw["average_power_w"]

	## Average heart rate. A float, or null.
	var average_heart_rate: Variant:
		get:
			return raw["average_heart_rate"]

	## Highest heart rate. A float, or null.
	var max_heart_rate: Variant:
		get:
			return raw["max_heart_rate"]

	## Average cadence. A float, or null.
	var average_cadence: Variant:
		get:
			return raw["average_cadence"]

	## Share of the time ridden with the power on target, 0 to 1; none without a target. A float, or
	## null.
	var on_target: Variant:
		get:
			return raw["on_target"]

	## Its name and how long it was ridden: "Sweet spot 1 · 10:08", or "Sweet spot 3 · not ridden".
	var head_text: String:
		get:
			return raw["head_text"]

	## Its average power in words: "171 W". A text, or null.
	var average_power_text: Variant:
		get:
			return raw["average_power_text"]

	## What was asked: "target 171 W", "target 165–175 W". A text, or null.
	var target_text: Variant:
		get:
			return raw["target_text"]

	## Its average heart rate in words: "162 bpm average". A text, or null.
	var average_heart_rate_text: Variant:
		get:
			return raw["average_heart_rate_text"]


## The question before a ride is ended.
class EndQuestion:
	extends Read

	## The question itself: "End the ride?".
	var title: String:
		get:
			return raw["title"]

	## What saving it now means.
	var explanation: String:
		get:
			return raw["explanation"]


## A change that has fallen out of a proposal.
class FallenLine:
	extends Read

	## Where it stood among all the lines at first, from 0: it goes back there when the lines and
	## these are shown together.
	var place: int:
		get:
			return int(raw["place"])

	## What it said.
	var line: ChangeLine:
		get:
			return ChangeLine.new(raw["line"])

	## Why it is gone: "Replaced by a newer proposal".
	var because_text: String:
		get:
			return raw["because_text"]


## A field that changes.
class FieldChange:
	extends Read

	## Its name: "Notes".
	var name: String:
		get:
			return raw["name"]

	## What it says now; none if nothing. Several lines for phases and notes. A text, or null.
	var before: Variant:
		get:
			return raw["before"]

	## What it would say; none if nothing. A text, or null.
	var after: Variant:
		get:
			return raw["after"]

	## All of it: "Title: Endurance → Rest".
	var text: String:
		get:
			return raw["text"]


## Where a rider is, to be drawn there. Between two states he glides on with his speed.
class FieldRider:
	extends Read

	## Who, as in `ride_race`.
	var id: String:
		get:
			return raw["id"]

	## Where on the road, in metres from the beginning of the course, every lap counted. The
	## foremost point of his bicycle.
	var along_m: float:
		get:
			return raw["along_m"]

	## How far to the right of its middle; negative to the left.
	var aside_m: float:
		get:
			return raw["aside_m"]

	## His speed; 0 while the race waits.
	var speed_mps: float:
		get:
			return raw["speed_mps"]

	## His power; 0 then as well.
	var power_w: int:
		get:
			return int(raw["power_w"])

	## His place in the race.
	var rank: int:
		get:
			return int(raw["rank"])

	## How far the road is clear between his bicycle and the rider's, ahead or behind, in metres.
	## None of the rider, of who is alongside him, and of anybody once the rider is home, and while
	## it is neutral. A float, or null.
	var gap_m: Variant:
		get:
			return raw["gap_m"]

	## That in words: "46 m". A text, or null.
	var gap_text: Variant:
		get:
			return raw["gap_text"]


## One figure of the profile.
class Figure:
	extends Read

	## Which. A word of `ProfileField`.
	var field: String:
		get:
			return raw["field"]

	## Its name on the screen.
	var name: String:
		get:
			return raw["name"]

	## Its unit; empty if it has none.
	var unit: String:
		get:
			return raw["unit"]

	## Its value today, and since when. None if it is not set. May be null.
	var current: ProfileEntry:
		get:
			var value: Variant = raw["current"]
			return ProfileEntry.new(value) if value is Dictionary else null

	## Its value today, if it is one number; none if it is not set. A float, or null.
	var value: Variant:
		get:
			return raw["value"]

	## Its value in words, whatever it is: "190 W". None if it is not set. A text, or null.
	var value_text: Variant:
		get:
			return raw["value_text"]

	## The day it holds from. A day, "2026-12-25", or null.
	var from_date: Variant:
		get:
			return raw["from_date"]

	## That in words: "Tue 22 Dec 2026". A text, or null.
	var from_text: Variant:
		get:
			return raw["from_text"]


## A figure of a ride as it is shown.
class FigureLine:
	extends Read

	## Which, as the fields of `RideFigures` are called without their units.
	var key: String:
		get:
			return raw["key"]

	## Its name: "Average power".
	var name: String:
		get:
			return raw["name"]

	## Its value, in the unit of its words; a time in seconds. None as long as it is not known: the
	## words say so. A float, or null.
	var value: Variant:
		get:
			return raw["value"]

	## It in words: "171 W".
	var text: String:
		get:
			return raw["text"]


## One thing to do to get going.
class FirstStep:
	extends Read

	## What it is about. A word of `StepKind`.
	var kind: String:
		get:
			return raw["kind"]

	## Its name: "Connect a trainer".
	var title: String:
		get:
			return raw["title"]

	## Where it stands: "None connected yet".
	var state_text: String:
		get:
			return raw["state_text"]

	## What it is for, in a sentence.
	var about_text: String:
		get:
			return raw["about_text"]

	## Whether it is done.
	var is_done: bool:
		get:
			return raw["is_done"]

	## It on its button: "Devices".
	var label: String:
		get:
			return raw["label"]

	## The command of its button; none if the button leads to a page. May be null.
	var offer: Offer:
		get:
			var value: Variant = raw["offer"]
			return Offer.new(value) if value is Dictionary else null

	## Whether it is the one to do next.
	var is_advised: bool:
		get:
			return raw["is_advised"]


## The home page's card.
class FitnessCard:
	extends Read

	## "Fitness".
	var title_text: String:
		get:
			return raw["title_text"]

	## The way to the full chart: "Full chart".
	var open_label: String:
		get:
			return raw["open_label"]

	## In place of everything else, why there is nothing to show. A text, or null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]

	## Fitness, fatigue and form, in this order; none with `Self::empty_text`.
	var figures: Array[FitnessFigure]:
		get:
			var all: Array[FitnessFigure] = []
			for one: Dictionary in raw["figures"]:
				all.append(FitnessFigure.new(one))
			return all

	## The last six weeks; none with `Self::empty_text`. May be null.
	var curve: FitnessCurve:
		get:
			var value: Variant = raw["curve"]
			return FitnessCurve.new(value) if value is Dictionary else null


## The full chart. A day is told by its place in the chart, from 0; `Self::slots` is how many
## places there are, the days to come among them.
class FitnessChart:
	extends Read

	## "Fitness".
	var title_text: String:
		get:
			return raw["title_text"]

	## "From the load of your rides · Thu 31 Dec 2026".
	var heading_text: String:
		get:
			return raw["heading_text"]

	## Today's figures.
	var figures: Array[FitnessFigure]:
		get:
			var all: Array[FitnessFigure] = []
			for one: Dictionary in raw["figures"]:
				all.append(FitnessFigure.new(one))
			return all

	## Places along the chart.
	var slots: int:
		get:
			return int(raw["slots"])

	## The place of today.
	var today: int:
		get:
			return int(raw["today"])

	## "Today".
	var today_text: String:
		get:
			return raw["today_text"]

	## Fitness, from place 0 to today.
	var fitness: Array:
		get:
			return raw["fitness"]

	## Fatigue, the same days.
	var fatigue: Array:
		get:
			return raw["fatigue"]

	## Form, cut into stretches of one zone.
	var form_runs: Array[ZoneRun]:
		get:
			var all: Array[ZoneRun] = []
			for one: Dictionary in raw["form_runs"]:
				all.append(ZoneRun.new(one))
			return all

	## The zones of form, the highest first.
	var zones: Array[ZoneBand]:
		get:
			var all: Array[ZoneBand] = []
			for one: Dictionary in raw["zones"]:
				all.append(ZoneBand.new(one))
			return all

	## The limits of the zones, marked on the axis of form.
	var form_marks: Array[AxisMark]:
		get:
			var all: Array[AxisMark] = []
			for one: Dictionary in raw["form_marks"]:
				all.append(AxisMark.new(one))
			return all

	## The periods that can be chosen.
	var periods: Array[ChartPeriod]:
		get:
			var all: Array[ChartPeriod] = []
			for one: Dictionary in raw["periods"]:
				all.append(ChartPeriod.new(one))
			return all

	## The one the chart opens with.
	var usual_period: int:
		get:
			return int(raw["usual_period"])

	## Where the followed plans lead; none with no plan followed. May be null.
	var forecast: ChartForecast:
		get:
			var value: Variant = raw["forecast"]
			return ChartForecast.new(value) if value is Dictionary else null

	## "Fitness".
	var fitness_label: String:
		get:
			return raw["fitness_label"]

	## "Fatigue".
	var fatigue_label: String:
		get:
			return raw["fatigue_label"]

	## "Form".
	var form_label: String:
		get:
			return raw["form_label"]

	## What the three figures and the zones are.
	var about_text: String:
		get:
			return raw["about_text"]


## Fitness and fatigue over a few weeks, day by day, without axes.
class FitnessCurve:
	extends Read

	## Its days, oldest first.
	var fitness: Array:
		get:
			return raw["fitness"]

	## The same days.
	var fatigue: Array:
		get:
			return raw["fatigue"]

	## What the bottom of the curve's room stands for.
	var low: float:
		get:
			return raw["low"]

	## What its top stands for.
	var high: float:
		get:
			return raw["high"]

	## "Fitness".
	var fitness_label: String:
		get:
			return raw["fitness_label"]

	## "Fatigue".
	var fatigue_label: String:
		get:
			return raw["fatigue_label"]

	## "6 weeks".
	var period_label: String:
		get:
			return raw["period_label"]


## One of today's figures.
class FitnessFigure:
	extends Read

	## "Fitness", "Fatigue", "Form".
	var label: String:
		get:
			return raw["label"]

	## The figure.
	var value: float:
		get:
			return raw["value"]

	## That as it is shown: "40".
	var value_text: String:
		get:
			return raw["value_text"]

	## What stands under it: "6 weeks", "7 days", and under form its zone: "Grey zone".
	var note_text: String:
		get:
			return raw["note_text"]

	## The colour token of the zone, of form. A text, or null.
	var colour: Variant:
		get:
			return raw["colour"]


## The calendar's line: "Fitness 40 · Form 0," and the zone's name in its colour.
class FitnessLine:
	extends Read

	## Before the zone's name.
	var text: String:
		get:
			return raw["text"]

	## The zone's name.
	var zone_name: String:
		get:
			return raw["zone_name"]

	## The zone's colour token.
	var colour: String:
		get:
			return raw["colour"]

	## What a press does: "Open the fitness chart".
	var hint: String:
		get:
			return raw["hint"]


## What the screens show of the rider's fitness.
class FitnessState:
	extends Read

	## The home page's card.
	var card: FitnessCard:
		get:
			return FitnessCard.new(raw["card"])

	## The calendar's line; none where there is nothing to tell. May be null.
	var line: FitnessLine:
		get:
			var value: Variant = raw["line"]
			return FitnessLine.new(value) if value is Dictionary else null

	## The full chart; none where there is nothing to draw. May be null.
	var chart: FitnessChart:
		get:
			var value: Variant = raw["chart"]
			return FitnessChart.new(value) if value is Dictionary else null


## A route in the folder that is watched.
class FoundRoute:
	extends Read

	## What commands name it by.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Its file.
	var file_name: String:
		get:
			return raw["file_name"]

	## Its length.
	var length_m: float:
		get:
			return raw["length_m"]

	## That in words: "29 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## What it climbs.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## That in words: "272 m".
	var ascent_text: String:
		get:
			return raw["ascent_text"]

	## It in a line: "New route found: Koppenberg · 29 km · 272 m".
	var text: String:
		get:
			return raw["text"]

	## Take it in, or do not offer it again.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The routes found in the folder that is watched.
class FoundRoutesState:
	extends Read

	## The folder; none if none is watched. A text, or null.
	var folder_path: Variant:
		get:
			return raw["folder_path"]

	## Why it cannot be looked at now. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## How many wait, new or there already, as the list holds them; none if nothing does. An int, or
	## null.
	var waiting: Variant:
		get:
			var value: Variant = raw["waiting"]
			return null if value == null else int(value)

	## That in a line: "2 new routes in your folder", or "3 routes in your folder" if not all of
	## them are new. A text, or null.
	var waiting_text: Variant:
		get:
			return raw["waiting_text"]

	## What has come since he chose the folder, in the order it came.
	var arrived: Array[FoundRoute]:
		get:
			var all: Array[FoundRoute] = []
			for one: Dictionary in raw["arrived"]:
				all.append(FoundRoute.new(one))
			return all

	## What was there when he chose it, by name: to pick from, once.
	var there_already: Array[FoundRoute]:
		get:
			var all: Array[FoundRoute] = []
			for one: Dictionary in raw["there_already"]:
				all.append(FoundRoute.new(one))
			return all

	## Puts away what is left of those; none if there are none. May be null.
	var put_away: Offer:
		get:
			var value: Variant = raw["put_away"]
			return Offer.new(value) if value is Dictionary else null


## The FTP, with the way to a test.
class FtpLine:
	extends Read

	## "FTP 190 W, set 7 Dec", or that it is not set.
	var text: String:
		get:
			return raw["text"]

	## Chooses a test.
	var offer: Offer:
		get:
			return Offer.new(raw["offer"])


## What a finished test says.
class FtpResult:
	extends Read

	## Which test it was. A word of `FtpProtocol`.
	var protocol: String:
		get:
			return raw["protocol"]

	## The FTP it gives.
	var ftp_w: int:
		get:
			return int(raw["ftp_w"])

	## The average it rests on, in watts.
	var best_w: float:
		get:
			return raw["best_w"]

	## When that began, in ride time.
	var at: Span:
		get:
			return Span.new(raw["at"])

	## How the one follows from the other.
	var reasoning: String:
		get:
			return raw["reasoning"]


## One gear of the sequence.
class GearLine:
	extends Read

	## Teeth of the chainring.
	var front: int:
		get:
			return int(raw["front"])

	## Teeth of the sprocket.
	var rear: int:
		get:
			return int(raw["rear"])

	## Both: "50 × 17".
	var text: String:
		get:
			return raw["text"]

	## Turns of the wheel for one of the cranks.
	var ratio: float:
		get:
			return raw["ratio"]

	## That: "2.94".
	var ratio_text: String:
		get:
			return raw["ratio_text"]

	## How far a turn of the cranks takes the bicycle, in metres.
	var development_m: float:
		get:
			return raw["development_m"]

	## That: "6.3 m".
	var development_text: String:
		get:
			return raw["development_text"]


## The gears of a bicycle.
class Gearing:
	extends Read

	## Teeth of the chainrings, smallest first.
	var chainrings: Array:
		get:
			return raw["chainrings"]

	## Teeth of the sprockets, smallest first.
	var sprockets: Array:
		get:
			return raw["sprockets"]


## The chainrings, or the cassette.
class GearingPart:
	extends Read

	## The teeth of each, the smallest first.
	var teeth: Array:
		get:
			return raw["teeth"]

	## It in words: "50/34", "11-34, 12-speed".
	var text: String:
		get:
			return raw["text"]

	## Common ones, in groups. The one the bicycle has is chosen.
	var presets: Array[GearingPresets]:
		get:
			var all: Array[GearingPresets] = []
			for one: Dictionary in raw["presets"]:
				all.append(GearingPresets.new(one))
			return all

	## To have any others. The teeth are to be asked for. It is chosen if the bicycle has none of
	## the presets. May be null.
	var own: Offer:
		get:
			var value: Variant = raw["own"]
			return Offer.new(value) if value is Dictionary else null

	## Fewest teeth one can have.
	var teeth_min: int:
		get:
			return int(raw["teeth_min"])

	## Most teeth.
	var teeth_max: int:
		get:
			return int(raw["teeth_max"])

	## How many there can be; one at least.
	var count_max: int:
		get:
			return int(raw["count_max"])

	## These limits in a sentence.
	var limits_text: String:
		get:
			return raw["limits_text"]


## Common chainrings or cassettes of one kind.
class GearingPresets:
	extends Read

	## The kind: "2×", "11-speed".
	var name: String:
		get:
			return raw["name"]

	## The presets, ready to be taken: "50/34", and beside it "Compact", or the teeth of a cassette.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The gears of the bicycle.
class GearingState:
	extends Read

	## All of it in words: "50/34 with 11-34, 12-speed".
	var text: String:
		get:
			return raw["text"]

	## Whether it is only assumed: the rider has not said what he has.
	var is_assumed: bool:
		get:
			return raw["is_assumed"]

	## The chainrings.
	var chainrings: GearingPart:
		get:
			return GearingPart.new(raw["chainrings"])

	## The cassette.
	var cassette: GearingPart:
		get:
			return GearingPart.new(raw["cassette"])

	## The gears that are shifted through in synchro, the easiest first.
	var gears: Array[GearLine]:
		get:
			var all: Array[GearLine] = []
			for one: Dictionary in raw["gears"]:
				all.append(GearLine.new(one))
			return all

	## Those in a sentence or two: how many, from which to which, and where the chainring changes.
	var gears_text: String:
		get:
			return raw["gears_text"]

	## When a change counts, in a sentence.
	var applies_text: String:
		get:
			return raw["applies_text"]


## The goal of a followed plan.
class GoalLine:
	extends Read

	## Which plan.
	var plan: String:
		get:
			return raw["plan"]

	## The name of the goal.
	var name: String:
		get:
			return raw["name"]

	## The name of its plan, if that is not the goal's name. A text, or null.
	var plan_text: Variant:
		get:
			return raw["plan_text"]

	## Its day. A day, "2026-12-25".
	var goal_date: String:
		get:
			return raw["goal_date"]

	## That in words: "Sat 3 Apr 2027".
	var goal_date_text: String:
		get:
			return raw["goal_date_text"]

	## Days until then.
	var days_to_goal: int:
		get:
			return int(raw["days_to_goal"])

	## That in words: "today", "tomorrow", "in 101 days".
	var days_to_goal_text: String:
		get:
			return raw["days_to_goal_text"]

	## "Week 3 of 17", while the plan runs. A text, or null.
	var week_text: Variant:
		get:
			return raw["week_text"]

	## Opens the plan.
	var open: Offer:
		get:
			return Offer.new(raw["open"])


## A day of the grid.
class GridDay:
	extends Read

	## Which. A word of `PlanDay`.
	var weekday: String:
		get:
			return raw["weekday"]

	## "Friday".
	var weekday_text: String:
		get:
			return raw["weekday_text"]

	## "Friday, week 5".
	var place_text: String:
		get:
			return raw["place_text"]

	## Sessions can be put on it: not a day that is gone of a followed plan.
	var accepts: bool:
		get:
			return raw["accepts"]

	## "Add to Friday, week 5".
	var add_text: String:
		get:
			return raw["add_text"]

	## "Move to Friday, week 5".
	var move_text: String:
		get:
			return raw["move_text"]

	## The plan's sessions of this day.
	var sessions: Array[GridSession]:
		get:
			var all: Array[GridSession] = []
			for one: Dictionary in raw["sessions"]:
				all.append(GridSession.new(one))
			return all


## A phase, as each of its weeks has it.
class GridPhase:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it is for.
	var notes: String:
		get:
			return raw["notes"]

	## Its first week, from 1.
	var first_week: int:
		get:
			return int(raw["first_week"])

	## Its last.
	var last_week: int:
		get:
			return int(raw["last_week"])

	## How many weeks it has.
	var weeks: int:
		get:
			return int(raw["weeks"])

	## That in words: "4 weeks".
	var weeks_text: String:
		get:
			return raw["weeks_text"]

	## Its place among the phases, from 0.
	var index: int:
		get:
			return int(raw["index"])


## A session in the grid.
class GridSession:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## Its length. May be null.
	var length: Span:
		get:
			var value: Variant = raw["length"]
			return Span.new(value) if value is Dictionary else null

	## The strip of its workout; empty without steps.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## It is an FTP test.
	var is_test: bool:
		get:
			return raw["is_test"]

	## It was ridden: it stays as it is.
	var is_ridden: bool:
		get:
			return raw["is_ridden"]

	## Why it cannot be moved or changed, if it cannot. A text, or null.
	var refused_text: Variant:
		get:
			return raw["refused_text"]

	## Takes it out of the plan; it asks where entries leave the calendar.
	var remove: Offer:
		get:
			return Offer.new(raw["remove"])


## A week of the grid.
class GridWeek:
	extends Read

	## Which, from 1.
	var week: int:
		get:
			return int(raw["week"])

	## "Week 3".
	var label: String:
		get:
			return raw["label"]

	## The load planned in it.
	var load: float:
		get:
			return raw["load"]

	## That in words: "250".
	var load_text: String:
		get:
			return raw["load_text"]

	## The load ridden in its days.
	var done_load: float:
		get:
			return raw["done_load"]

	## The time of its sessions: "5 h 45". None without any. A text, or null.
	var hours_text: Variant:
		get:
			return raw["hours_text"]

	## It is the week it is.
	var is_current: bool:
		get:
			return raw["is_current"]

	## The phase it is in. May be null.
	var phase: GridPhase:
		get:
			var value: Variant = raw["phase"]
			return GridPhase.new(value) if value is Dictionary else null

	## Its seven days, Monday first.
	var days: Array[GridDay]:
		get:
			var all: Array[GridDay] = []
			for one: Dictionary in raw["days"]:
				all.append(GridDay.new(one))
			return all


## Heart-rate zones.
class HeartRateZones:
	extends Read

	## What the bounds are a percentage of. A word of `ZoneBasis`.
	var basis: String:
		get:
			return raw["basis"]

	## Upper bound of every zone but the last, which has none.
	var upper_percent: Array:
		get:
			return raw["upper_percent"]


## A change of a figure.
class HistoryLine:
	extends Read

	## Which it is, to take it out.
	var id: String:
		get:
			return raw["id"]

	## The day it holds from, its value, where it comes from.
	var entry: ProfileEntry:
		get:
			return ProfileEntry.new(raw["entry"])

	## It in words: "FTP set to 190 W".
	var text: String:
		get:
			return raw["text"]

	## Which figure it is of. A word of `ProfileField`.
	var field: String:
		get:
			return raw["field"]

	## The day it holds from. A day, "2026-12-25".
	var from_date: String:
		get:
			return raw["from_date"]

	## That in words: "Tue 22 Dec 2026".
	var from_text: String:
		get:
			return raw["from_text"]

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A session of today.
class HomeSession:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## Its length and load: "1 h 10 · estimated load 72".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## What to say about it, in a line; none if there is nothing, or it was ridden. A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## The name of its plan, if it has one. A text, or null.
	var plan_name: Variant:
		get:
			return raw["plan_name"]

	## The small picture of it.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## Whether it is still to ride, or was. A word of `CardStatus`.
	var status: String:
		get:
			return raw["status"]

	## That in words: "Planned", "Done".
	var status_text: String:
		get:
			return raw["status_text"]

	## Rides it, or opens its ride; none for one marked done without a ride. May be null.
	var offer: Offer:
		get:
			var value: Variant = raw["offer"]
			return Offer.new(value) if value is Dictionary else null


## The home page. It is empty, with no layout, until the launch is over.
class HomeState:
	extends Read

	## Which of its parts leads; none while it is not known. A word of `HomeLayout`, or null.
	var layout: Variant:
		get:
			return raw["layout"]

	## Its heading: "Friday 25 December", "Ride" or "Welcome to Coach".
	var heading_text: String:
		get:
			return raw["heading_text"]

	## The line beside or under it. A text, or null.
	var line_text: Variant:
		get:
			return raw["line_text"]

	## What today holds, in the layouts `today` and `rest`. May be null.
	var today: HomeToday:
		get:
			var value: Variant = raw["today"]
			return HomeToday.new(value) if value is Dictionary else null

	## What is planned for tomorrow, in the layout `rest`. May be null.
	var tomorrow: HomeTomorrow:
		get:
			var value: Variant = raw["tomorrow"]
			return HomeTomorrow.new(value) if value is Dictionary else null

	## The heading line with every goal in it, where a plan leads and there are more goals than one:
	## "Week 3 of 17 · Club hill climb in 39 days · Ronde in 101 days". For a window with no room
	## for the goals themselves. A text, or null.
	var goals_line_text: Variant:
		get:
			return raw["goals_line_text"]

	## That no plan is followed, or that the followed one is finished, in the layout `ride`. A text,
	## or null.
	var no_plan_text: Variant:
		get:
			return raw["no_plan_text"]

	## A free ride, a race and a workout, always in this order.
	var quick_starts: Array[QuickStart]:
		get:
			var all: Array[QuickStart] = []
			for one: Dictionary in raw["quick_starts"]:
				all.append(QuickStart.new(one))
			return all

	## The FTP with the way to a test, in the layout `ride`. May be null.
	var ftp: FtpLine:
		get:
			var value: Variant = raw["ftp"]
			return FtpLine.new(value) if value is Dictionary else null

	## The goals of the followed plans, the nearest first.
	var goals: Array[GoalLine]:
		get:
			var all: Array[GoalLine] = []
			for one: Dictionary in raw["goals"]:
				all.append(GoalLine.new(one))
			return all

	## What stands over them: "Goal", or "Goals".
	var goals_title_text: String:
		get:
			return raw["goals_title_text"]

	## The week of today. May be null.
	var week: WeekStrip:
		get:
			var value: Variant = raw["week"]
			return WeekStrip.new(value) if value is Dictionary else null

	## What the coach says.
	var coach: CoachSlot:
		get:
			return CoachSlot.new(raw["coach"])

	## The steps to get going, at a first start only.
	var steps: Array[FirstStep]:
		get:
			var all: Array[FirstStep] = []
			for one: Dictionary in raw["steps"]:
				all.append(FirstStep.new(one))
			return all


## What today holds.
class HomeToday:
	extends Read

	## The sessions of today, those still to ride first. Skipped ones are not among them.
	var sessions: Array[HomeSession]:
		get:
			var all: Array[HomeSession] = []
			for one: Dictionary in raw["sessions"]:
				all.append(HomeSession.new(one))
			return all

	## How much that is, with more than one: "2 sessions · 2 h 10". A text, or null.
	var sessions_text: Variant:
		get:
			return raw["sessions_text"]

	## What stands in place of a session when there is none: "Nothing planned today". A text, or
	## null.
	var head_text: Variant:
		get:
			return raw["head_text"]

	## More of it: "Rest day", "Session skipped", "Your plan begins Mon 4 Jan." A text, or null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]

	## What is missing to ride what is still to ride: an FTP, a trainer. A text, or null.
	var missing_text: Variant:
		get:
			return raw["missing_text"]


## What tomorrow holds, in a line.
class HomeTomorrow:
	extends Read

	## "Tomorrow: Sweet spot 3 × 12 · 1 h 10", "Tomorrow: 2 sessions · 2 h 10".
	var line_text: String:
		get:
			return raw["line_text"]

	## The small picture of it; empty with more sessions than one.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all


## Something along a road that has a name.
class Landmark:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Where it is, in metres from the start of the lap.
	var at_m: float:
		get:
			return raw["at_m"]

	## That in words: "7.9 km".
	var at_text: String:
		get:
			return raw["at_text"]

	## The same as a share of the way, 0 to 1.
	var position: float:
		get:
			return raw["position"]

	## Where that is on the map: to the east, in the scale of the map.
	var x: float:
		get:
			return raw["x"]

	## To the north.
	var y: float:
		get:
			return raw["y"]


## The last change made by hand.
class LastChange:
	extends Read

	## What it was: "Removed Endurance".
	var text: String:
		get:
			return raw["text"]

	## Takes it back.
	var offer: Offer:
		get:
			return Offer.new(raw["offer"])


## What was found when the app started.
class LaunchState:
	extends Read

	## Whether the rides on disk have been looked at. The calendar may lack some before.
	var is_ready: bool:
		get:
			return raw["is_ready"]

	## Rides that a crash or a power cut interrupted, the latest first. The rider decides on each:
	## carry on, save it as it is, or discard it.
	var unfinished: Array[UnfinishedRide]:
		get:
			var all: Array[UnfinishedRide] = []
			for one: Dictionary in raw["unfinished"]:
				all.append(UnfinishedRide.new(one))
			return all


## The workouts and courses there are.
class LibraryState:
	extends Read

	## The workouts: those of the rider first, then those that came with the app, then each plan's.
	var workouts: Array[WorkoutCard]:
		get:
			var all: Array[WorkoutCard] = []
			for one: Dictionary in raw["workouts"]:
				all.append(WorkoutCard.new(one))
			return all

	## Every tag there is, in alphabetical order.
	var tags: Array:
		get:
			return raw["tags"]

	## The courses.
	var courses: Array[Stored]:
		get:
			var all: Array[Stored] = []
			for one: Dictionary in raw["courses"]:
				all.append(Stored.new(one))
			return all

	## The same as they are shown: the imported routes.
	var routes: Array[RouteCard]:
		get:
			var all: Array[RouteCard] = []
			for one: Dictionary in raw["routes"]:
				all.append(RouteCard.new(one))
			return all


## The question, of one ride or of several.
class LinkQuestion:
	extends Read

	## Which ride it is, where it is one: "Imported ride · Sat 2 Jan · 2 h 31". A text, or null.
	var caption_text: Variant:
		get:
			return raw["caption_text"]

	## "Was this Long ride, Zone 2?", "Were these your planned sessions?".
	var title_text: String:
		get:
			return raw["title_text"]

	## A line for each ride, where they are several; none for one.
	var rows: Array[LinkRow]:
		get:
			var all: Array[LinkRow] = []
			for one: Dictionary in raw["rows"]:
				all.append(LinkRow.new(one))
			return all

	## Links those that are ticked, and takes the others as refused.
	var link: Offer:
		get:
			return Offer.new(raw["link"])

	## That it was not, where it is one ride. May be null.
	var refuse: Offer:
		get:
			var value: Variant = raw["refuse"]
			return Offer.new(value) if value is Dictionary else null

	## Closes it until the app is started again.
	var put_off: Offer:
		get:
			return Offer.new(raw["put_off"])


## The question whether rides were planned sessions.
class LinkQuestionState:
	extends Read

	## The question, while there is one. May be null.
	var question: LinkQuestion:
		get:
			var value: Variant = raw["question"]
			return LinkQuestion.new(value) if value is Dictionary else null


## A ride and its session in the question.
class LinkRow:
	extends Read

	## The ride.
	var ride: String:
		get:
			return raw["ride"]

	## "Tue 29 Dec · 1 h 12".
	var ride_text: String:
		get:
			return raw["ride_text"]

	## The session's name.
	var session_text: String:
		get:
			return raw["session_text"]

	## It is to be linked.
	var is_ticked: bool:
		get:
			return raw["is_ticked"]

	## Ticks it, or takes the tick away.
	var tick: Offer:
		get:
			return Offer.new(raw["tick"])


## A session that a ride can be dropped on.
class LinkTarget:
	extends Read

	## The session.
	var session: String:
		get:
			return raw["session"]

	## Says that the ride was it. Its label is to be said while the ride is held over it: "Link to
	## Sweet spot 3 × 12 · moves it to Sun 3".
	var offer: Offer:
		get:
			return Offer.new(raw["offer"])


## The lead car, to be drawn on the road. Between two states it glides on with its speed.
class LiveCar:
	extends Read

	## How far its rear is ahead of the rider's front wheel, along the road.
	var ahead_m: float:
		get:
			return raw["ahead_m"]

	## Where its rear is, counted as `place_m`: below 0 before the line of a loop.
	var rear_m: float:
		get:
			return raw["rear_m"]

	## How far its middle is to the right of the middle of the road; negative to the left.
	var aside_m: float:
		get:
			return raw["aside_m"]

	## How long it is: its front is so far beyond its rear.
	var length_m: float:
		get:
			return raw["length_m"]

	## Its speed; 0 while the race waits.
	var speed_mps: float:
		get:
			return raw["speed_mps"]

	## The flag has dropped, and it drives away ahead.
	var is_leaving: bool:
		get:
			return raw["is_leaving"]


## A climb that is near.
class LiveClimb:
	extends Read

	## Which of the climbs of the road, from 0.
	var index: int:
		get:
			return int(raw["index"])

	## Where the ride is with it. A word of `ClimbStage`.
	var stage: String:
		get:
			return raw["stage"]

	## Metres to its foot; 0 once that is behind.
	var to_foot_m: float:
		get:
			return raw["to_foot_m"]

	## Metres to its top; 0 once that is behind.
	var to_top_m: float:
		get:
			return raw["to_top_m"]

	## That in words: "1.2 km to the top".
	var to_top_text: String:
		get:
			return raw["to_top_text"]

	## Metres of height still to climb on it.
	var height_left_m: float:
		get:
			return raw["height_left_m"]

	## Metres of it that were ridden.
	var done_m: float:
		get:
			return raw["done_m"]

	## Where the ride is with it: "Climb in 670 m", "1.5 km into the climb", "At the top".
	var text: String:
		get:
			return raw["text"]

	## What it is, or what is left of it: "2.7 km at 8 % · 213 m", "1.2 km · 104 m to the top".
	var facts_text: String:
		get:
			return raw["facts_text"]


## The virtual gear of the ride.
class LiveGears:
	extends Read

	## It in words: "50 × 17".
	var text: String:
		get:
			return raw["text"]

	## Teeth of the chainring.
	var front: int:
		get:
			return int(raw["front"])

	## Teeth of the sprocket.
	var rear: int:
		get:
			return int(raw["rear"])

	## Its place in the sequence that is shifted through, 1 being the easiest. None for a
	## combination, chosen by hand, that is not part of it. An int, or null.
	var index: Variant:
		get:
			var value: Variant = raw["index"]
			return null if value == null else int(value)

	## How many gears that sequence has. None where `index` is. An int, or null.
	var count: Variant:
		get:
			var value: Variant = raw["count"]
			return null if value == null else int(value)

	## Who decides on the gear. A word of `ShiftingWord`.
	var mode: String:
		get:
			return raw["mode"]

	## That in a word: "Synchro".
	var mode_text: String:
		get:
			return raw["mode_text"]

	## Whether there is a harder gear to shift to: of the sequence, or in manual mode the next
	## sprocket. Old: read `LiveGears.offers`.
	var can_shift_up: bool:
		get:
			return raw["can_shift_up"]

	## Whether there is an easier one. Old: read `LiveGears.offers`.
	var can_shift_down: bool:
		get:
			return raw["can_shift_down"]

	## Whether the rider can go to a larger chainring: in manual mode only. Old: read
	## `LiveGears.offers`.
	var can_shift_front_up: bool:
		get:
			return raw["can_shift_front_up"]

	## Whether he can go to a smaller one. Old: read `LiveGears.offers`.
	var can_shift_front_down: bool:
		get:
			return raw["can_shift_front_down"]

	## What can be done: a harder gear, an easier one, and on a bicycle with several chainrings the
	## way of shifting and, in manual mode, the chainring.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## That the trainer cannot make this gear as hard as it should be here, in a sentence. A text,
	## or null.
	var limit_text: Variant:
		get:
			return raw["limit_text"]


## Riders who ride together.
class LiveGroup:
	extends Read

	## How far ahead of the rider it is, in seconds; negative behind him, 0 his own.
	var gap_s: float:
		get:
			return raw["gap_s"]

	## That in words: "24 s ahead", "31 s behind"; none of his own. A text, or null.
	var gap_text: Variant:
		get:
			return raw["gap_text"]

	## The time of that alone, where its place says which: "24 s". A text, or null.
	var gap_number_text: Variant:
		get:
			return raw["gap_number_text"]

	## How many they are.
	var size: int:
		get:
			return int(raw["size"])

	## Whether the rider is among them.
	var has_me: bool:
		get:
			return raw["has_me"]

	## Who it is, if it is one only. A text, or null.
	var rider_id: Variant:
		get:
			return raw["rider_id"]

	## Who it is, in words: "Kato", "3 riders", "You and 5", "You".
	var name: String:
		get:
			return raw["name"]

	## Where the first of them is, counted as `place_m`.
	var at_m: float:
		get:
			return raw["at_m"]


## Something that just happened.
class LiveNews:
	extends Read

	## Which, as in `ride_race`.
	var number: int:
		get:
			return int(raw["number"])

	## Who.
	var rider_id: String:
		get:
			return raw["rider_id"]

	## What. A word of `RaceNewsKind`.
	var kind: String:
		get:
			return raw["kind"]

	## It in words: "Anna attacks".
	var text: String:
		get:
			return raw["text"]

	## Who did it, as the sentence begins: "Anna", "You". A name too long for its place is cut, and
	## the rest of the sentence kept.
	var name: String:
		get:
			return raw["name"]

	## The rest of the sentence: "attacks", "finishes 3rd".
	var deed_text: String:
		get:
			return raw["deed_text"]

	## How long ago it was, in seconds of riding.
	var age_s: float:
		get:
			return raw["age_s"]


## A brief notice on the race card: told for 10 s of riding, and replaced by a later one.
class LiveNotice:
	extends Read

	## What about. A word of `RaceNoticeKind`.
	var kind: String:
		get:
			return raw["kind"]

	## It in words: "Racing", "Last kilometre", "2 laps to go", "Last lap".
	var text: String:
		get:
			return raw["text"]

	## How long ago it was, in seconds of riding.
	var age_s: float:
		get:
			return raw["age_s"]


## How the rider is to the pace of the lead car: between "the field waits for him" and "held
## behind the car". It is no power that he ought to give: there is none.
class LivePace:
	extends Read

	## Where he is, 0 to 1. The more below the middle band, the slower the field goes for him, and
	## at 0 it stands; the more above, the more of his power is braked away right behind the car.
	var value: float:
		get:
			return raw["value"]

	## The middle band, in which he is on the pace: from here ...
	var on_pace_from: float:
		get:
			return raw["on_pace_from"]

	## ... to here.
	var on_pace_to: float:
		get:
			return raw["on_pace_to"]

	## Which of the three it is. Near an end of the band it keeps the word that it had, so that it
	## does not go back and forth: it is not to be worked out from `value`. A word of `PaceWord`.
	var state: String:
		get:
			return raw["state"]

	## What to say of the outer two: "The field waits for you", "Held behind the car". None on the
	## pace, before the first stroke, and while the clock stands. A text, or null.
	var state_text: Variant:
		get:
			return raw["state_text"]


## The rider's own race, now.
class LiveRace:
	extends Read

	## How far it is. A word of `RaceStageWord`.
	var stage: String:
		get:
			return raw["stage"]

	## The neutral roll-out before it, while the field is behind the lead car; none from the flag
	## on, and in a race without one. May be null.
	var roll_out: LiveRollOut:
		get:
			var value: Variant = raw["roll_out"]
			return LiveRollOut.new(value) if value is Dictionary else null

	## The lead car of a roll-out: from the grid on, and after the flag until it has driven out of
	## sight. Never in a race without one. May be null.
	var car: LiveCar:
		get:
			var value: Variant = raw["car"]
			return LiveCar.new(value) if value is Dictionary else null

	## How he is to the pace of that car, to be shown where the shelter is later; none from the flag
	## on, and in a race without a roll-out. What is told of the shelter holds meanwhile all the
	## same. May be null.
	var pace: LivePace:
		get:
			var value: Variant = raw["pace"]
			return LivePace.new(value) if value is Dictionary else null

	## What has just happened to his race, to be read at a glance: the flag, the last kilometre, a
	## lap over. For 10 s of riding; none once he is home. May be null.
	var notice: LiveNotice:
		get:
			var value: Variant = raw["notice"]
			return LiveNotice.new(value) if value is Dictionary else null

	## His place. Before the start and while it is neutral it is only where he is among the others,
	## and counts for nothing: what a screen shows then is `standing_number_text`.
	var rank: int:
		get:
			return int(raw["rank"])

	## That in words: "7th".
	var rank_text: String:
		get:
			return raw["rank_text"]

	## How many take part, with him.
	var rider_count: int:
		get:
			return int(raw["rider_count"])

	## That in words: "of 12".
	var rider_count_text: String:
		get:
			return raw["rider_count_text"]

	## What a screen shows large for where he stands: his place, "7th"; before the start and while
	## it is neutral, when nobody has one, how many there are, "12".
	var standing_number_text: String:
		get:
			return raw["standing_number_text"]

	## The words after it: "of 12"; without a place "riders".
	var standing_word_text: String:
		get:
			return raw["standing_word_text"]

	## How he came to the place he has: none before the first change, and while he has not held it
	## for two seconds. May be null.
	var change: RankChange:
		get:
			var value: Variant = raw["change"]
			return RankChange.new(value) if value is Dictionary else null

	## The lap he is in, from 1; the last one also after the finish.
	var lap: int:
		get:
			return int(raw["lap"])

	## That in words: "Lap 2 of 3"; "Start to finish" if there is one only; "Neutral start" while
	## none has begun.
	var lap_text: String:
		get:
			return raw["lap_text"]

	## Where he is on the course, every lap counted: what profile, map and graph go by. The distance
	## ridden is another number, for the riders line up along the road. While he rolls out before
	## the line of a loop it is below 0: the end of the lap before.
	var place_m: float:
		get:
			return raw["place_m"]

	## How far he has to go, in the race: while it is neutral, from its start.
	var left_m: float:
		get:
			return raw["left_m"]

	## That in words: "14.2 km to go".
	var left_text: String:
		get:
			return raw["left_text"]

	## Its figure alone, to be shown large: "14.2".
	var left_number_text: String:
		get:
			return raw["left_number_text"]

	## The words after the figure: "km to go".
	var left_word_text: String:
		get:
			return raw["left_word_text"]

	## The mark beside the distance in the last kilometre. A word of `DistanceMark`, or null.
	var left_mark: Variant:
		get:
			return raw["left_mark"]

	## The share of the air drag that the others save him, and the lead car of a roll-out; a little
	## below 0 level with one.
	var shelter_percent: float:
		get:
			return raw["shelter_percent"]

	## That in words: "sheltered 35 %", "in the wind", "7 % more wind".
	var shelter_text: String:
		get:
			return raw["shelter_text"]

	## How full the bar that shows it is, 0 to 1: empty in the wind and beside another, full with
	## what the best place behind one wheel saves, and with more than that in a bunch.
	var shelter_fill: float:
		get:
			return raw["shelter_fill"]

	## What he does about the wheel ahead. A word of `StanceWord`.
	var stance: String:
		get:
			return raw["stance"]

	## The wheel that he holds or is lined up behind; none by himself, and none while he passes or
	## rides beside somebody. May be null.
	var wheel: LiveWheel:
		get:
			var value: Variant = raw["wheel"]
			return LiveWheel.new(value) if value is Dictionary else null

	## Who is to be named where the riders are drawn: the wheel he has ahead, then who is attacking.
	## Nobody once he is home.
	var name_tags: Array[NameTag]:
		get:
			var all: Array[NameTag] = []
			for one: Dictionary in raw["name_tags"]:
				all.append(NameTag.new(one))
			return all

	## The groups on the road, the foremost first. Who is home is in none. There are none while it
	## is neutral: no gap counts.
	var groups: Array[LiveGroup]:
		get:
			var all: Array[LiveGroup] = []
			for one: Dictionary in raw["groups"]:
				all.append(LiveGroup.new(one))
			return all

	## What happened last, for as long as it is news: 10 s of riding. May be null.
	var news: LiveNews:
		get:
			var value: Variant = raw["news"]
			return LiveNews.new(value) if value is Dictionary else null

	## How he has done, once he is home. May be null.
	var result: RaceResultLine:
		get:
			var value: Variant = raw["result"]
			return RaceResultLine.new(value) if value is Dictionary else null

	## What to say then: "Finished. Ride on as long as you like." A text, or null.
	var finish_text: Variant:
		get:
			return raw["finish_text"]


## The ride as it is now. What was not measured is not there.
class LiveRide:
	extends Read

	## Whether it advances. A word of `Progress`.
	var progress: String:
		get:
			return raw["progress"]

	## Whether it is a pause, whatever the reason. Old: read `LiveRide.pause`.
	var is_paused: bool:
		get:
			return raw["is_paused"]

	## Why it does not advance, in words; none while it does. May be null.
	var standstill: AlertText:
		get:
			var value: Variant = raw["standstill"]
			return AlertText.new(value) if value is Dictionary else null

	## What stopped the clock, if it is a pause. A word of `PauseWord`, or null.
	var pause: Variant:
		get:
			return raw["pause"]

	## Time ridden.
	var elapsed: Span:
		get:
			return Span.new(raw["elapsed"])

	## Time left in the workout. May be null.
	var remaining: Span:
		get:
			var value: Variant = raw["remaining"]
			return Span.new(value) if value is Dictionary else null

	## How far along the strip of the workout it is, 0 to 1.
	var strip_position: float:
		get:
			return raw["strip_position"]

	## The current step, from 0. An int, or null.
	var step: Variant:
		get:
			var value: Variant = raw["step"]
			return null if value == null else int(value)

	## Which one it is, in words: "Step 3 of 8". A text, or null.
	var step_text: Variant:
		get:
			return raw["step_text"]

	## Its name. A text, or null. Old: read `RideStep.name`.
	var step_name: Variant:
		get:
			return raw["step_name"]

	## What it asks for: "171 W · 90 % FTP". A text, or null. Old: read `RideStep.target_text,
	## RideStep.share_text`.
	var step_target: Variant:
		get:
			return raw["step_target"]

	## Time left in it. May be null.
	var step_left: Span:
		get:
			var value: Variant = raw["step_left"]
			return Span.new(value) if value is Dictionary else null

	## Time ridden in it. May be null.
	var step_elapsed: Span:
		get:
			var value: Variant = raw["step_elapsed"]
			return Span.new(value) if value is Dictionary else null

	## That against its length: "4:01 of 12 min". A text, or null.
	var step_done_text: Variant:
		get:
			return raw["step_done_text"]

	## How long it is, with what was added. May be null.
	var step_length: Span:
		get:
			var value: Variant = raw["step_length"]
			return Span.new(value) if value is Dictionary else null

	## How much of it is done, 0 to 1. A float, or null.
	var step_progress: Variant:
		get:
			return raw["step_progress"]

	## The name of the step after it. A text, or null. Old: read `RideStep.name`.
	var next_name: Variant:
		get:
			return raw["next_name"]

	## Its length and what it asks for: "5 min · 95 W". A text, or null. Old: read `RideStep.length,
	## RideStep.target_text`.
	var next_target: Variant:
		get:
			return raw["next_target"]

	## The first half of that: "5 min". A text, or null. Old: read `RideStep.length`.
	var next_length: Variant:
		get:
			return raw["next_length"]

	## The second: "95 W". A text, or null. Old: read `RideStep.target_text`.
	var next_aim: Variant:
		get:
			return raw["next_aim"]

	## Power averaged over 3 s. An int, or null.
	var power_3s_w: Variant:
		get:
			var value: Variant = raw["power_3s_w"]
			return null if value == null else int(value)

	## Power of the last second. An int, or null.
	var power_w: Variant:
		get:
			var value: Variant = raw["power_w"]
			return null if value == null else int(value)

	## Whose power that is. Old: read `LiveRide.power_from`.
	var power_source: String:
		get:
			return raw["power_source"]

	## Which kind of source that is, whatever it is called. A word of `PowerSource`.
	var power_source_kind: String:
		get:
			return raw["power_source_kind"]

	## That in a word: "Pedals", "Trainer".
	var power_source_text: String:
		get:
			return raw["power_source_text"]

	## The same as `power_source_kind`. A word of `PowerSource`.
	var power_from: String:
		get:
			return raw["power_from"]

	## That in a word: "Pedals", "Trainer".
	var power_from_text: String:
		get:
			return raw["power_from_text"]

	## Power according to the other meter. An int, or null.
	var second_power_w: Variant:
		get:
			var value: Variant = raw["second_power_w"]
			return null if value == null else int(value)

	## Whose that is. A text, or null. Old: read `LiveRide.second_power_from,
	## LiveRide.second_power_from_text`.
	var second_power_source: Variant:
		get:
			return raw["second_power_source"]

	## What kind of source that is. A word of `PowerSource`, or null.
	var second_power_from: Variant:
		get:
			return raw["second_power_from"]

	## That in a word. A text, or null.
	var second_power_from_text: Variant:
		get:
			return raw["second_power_from_text"]

	## Average power of the current step. An int, or null.
	var step_average_w: Variant:
		get:
			var value: Variant = raw["step_average_w"]
			return null if value == null else int(value)

	## The target, intensity applied. An int, or null.
	var target_w: Variant:
		get:
			var value: Variant = raw["target_w"]
			return null if value == null else int(value)

	## How the power compares with it, while there are both. One of "on_target", {"under_w": ...},
	## {"over_w": ...}, or null. Old: read `LiveRide.adherence_state, LiveRide.adherence_w`.
	var adherence: Variant:
		get:
			return raw["adherence"]

	## That in words: "on target", "24 W under". A text, or null.
	var adherence_text: Variant:
		get:
			return raw["adherence_text"]

	## The same in a word. A word of `AdherenceWord`, or null.
	var adherence_state: Variant:
		get:
			return raw["adherence_state"]

	## How many watts it is away from the target; none on it. An int, or null.
	var adherence_w: Variant:
		get:
			var value: Variant = raw["adherence_w"]
			return null if value == null else int(value)

	## The zone ridden in now; none while nobody pedals. An int, or null.
	var power_zone: Variant:
		get:
			var value: Variant = raw["power_zone"]
			return null if value == null else int(value)

	## The zone of the target. An int, or null.
	var target_zone: Variant:
		get:
			var value: Variant = raw["target_zone"]
			return null if value == null else int(value)

	## Where the power of the last 3 s is on the zone bar, 0 to 1. A float, or null.
	var needle: Variant:
		get:
			return raw["needle"]

	## Where the target is on it. In a race, the power that holds the wheel while he holds one. A
	## float, or null.
	var target_mark: Variant:
		get:
			return raw["target_mark"]

	## The other view of the bar: the time spent in each zone so far. Empty without an FTP.
	var zone_times: Array[ZoneTime]:
		get:
			var all: Array[ZoneTime] = []
			for one: Dictionary in raw["zone_times"]:
				all.append(ZoneTime.new(one))
			return all

	## Heart rate. An int, or null.
	var heart_rate: Variant:
		get:
			var value: Variant = raw["heart_rate"]
			return null if value == null else int(value)

	## The zone of that, if the rider's zones are known. An int, or null.
	var heart_rate_zone: Variant:
		get:
			var value: Variant = raw["heart_rate_zone"]
			return null if value == null else int(value)

	## Cadence. A float, or null.
	var cadence_rpm: Variant:
		get:
			return raw["cadence_rpm"]

	## Speed. A float, or null. Old: read `LiveRide.speed_text`.
	var speed_kmh: Variant:
		get:
			return raw["speed_kmh"]

	## The same in metres per second, for whoever moves a scene with it. A float, or null.
	var speed_mps: Variant:
		get:
			return raw["speed_mps"]

	## That in words: "28.3 km/h". A text, or null.
	var speed_text: Variant:
		get:
			return raw["speed_text"]

	## The number of that, where the unit stands apart: "28.3". A text, or null.
	var speed_number_text: Variant:
		get:
			return raw["speed_number_text"]

	## Distance ridden, every lap included. A float, or null.
	var distance_m: Variant:
		get:
			return raw["distance_m"]

	## That in words: "9.4 km". A text, or null.
	var distance_text: Variant:
		get:
			return raw["distance_text"]

	## Its number in kilometres, where the unit stands apart: "9.4". A text, or null.
	var distance_number_text: Variant:
		get:
			return raw["distance_number_text"]

	## Laps completed, on a road that begins again: in a world. An int, or null.
	var lap: Variant:
		get:
			var value: Variant = raw["lap"]
			return null if value == null else int(value)

	## The lap ridden now, in words: "lap 2". A text, or null.
	var lap_text: Variant:
		get:
			return raw["lap_text"]

	## Distance along the course in this lap. A float, or null.
	var lap_distance_m: Variant:
		get:
			return raw["lap_distance_m"]

	## Where the rider is in a world or on a route, in one line: "The Round Hill · lap 2 · 470 m ·
	## 28.3 km/h · 40 m climbed". None elsewhere. A text, or null.
	var place_line: Variant:
		get:
			return raw["place_line"]

	## Temperature. A float, or null.
	var temperature_c: Variant:
		get:
			return raw["temperature_c"]

	## Intensity of the workout.
	var intensity_percent: int:
		get:
			return int(raw["intensity_percent"])

	## What the trainer holds, in words: "171 W", "3.0 %", "level 40 %". None while it is free. A
	## text, or null. Old: read `LiveRide.held_kind, LiveRide.held, LiveRide.held_text`.
	var resistance: Variant:
		get:
			return raw["resistance"]

	## What kind of load that is. A word of `HeldWord`, or null.
	var held_kind: Variant:
		get:
			return raw["held_kind"]

	## How much of it, in the unit of its kind: watts, or percent. A float, or null.
	var held: Variant:
		get:
			return raw["held"]

	## That in words, as `resistance`. A text, or null.
	var held_text: Variant:
		get:
			return raw["held_text"]

	## The virtual gear; none where there are none: in a step with a power target, too. May be null.
	var gears: LiveGears:
		get:
			var value: Variant = raw["gears"]
			return LiveGears.new(value) if value is Dictionary else null

	## Whether the trainer is matched to the power meter; none where that means nothing. A word of
	## `MatchingWord`, or null.
	var matching_state: Variant:
		get:
			return raw["matching_state"]

	## What it is doing, in words. A text, or null.
	var matching_text: Variant:
		get:
			return raw["matching_text"]

	## What the matching of trainer and power meter is doing, in words. A text, or null. Old: read
	## `LiveRide.matching_state, LiveRide.matching_text`.
	var matching: Variant:
		get:
			return raw["matching"]

	## How far along the course it is in this lap, 0 to 1. A float, or null.
	var course_position: Variant:
		get:
			return raw["course_position"]

	## Distance to the end of the course, or of this lap. A float, or null.
	var to_go_m: Variant:
		get:
			return raw["to_go_m"]

	## Metres climbed on it. A float, or null.
	var climbed_m: Variant:
		get:
			return raw["climbed_m"]

	## Altitude on it. A float, or null.
	var altitude_m: Variant:
		get:
			return raw["altitude_m"]

	## Gradient there. A float, or null.
	var gradient_percent: Variant:
		get:
			return raw["gradient_percent"]

	## The next kilometre of it.
	var ahead: Array[Ahead]:
		get:
			var all: Array[Ahead] = []
			for one: Dictionary in raw["ahead"]:
				all.append(Ahead.new(one))
			return all

	## Where on its road the ride is; none in a ride without one. May be null.
	var road: LiveRoad:
		get:
			var value: Variant = raw["road"]
			return LiveRoad.new(value) if value is Dictionary else null

	## The part of the workout or of the road that the graph shows now; none in a ride that has
	## neither. May be null.
	var graph: RideGraph:
		get:
			var value: Variant = raw["graph"]
			return RideGraph.new(value) if value is Dictionary else null

	## The rider's race; none in a ride that is none. Where the others are is in `RaceFieldState`,
	## what has happened in `RideRaceState`. May be null.
	var race: LiveRace:
		get:
			var value: Variant = raw["race"]
			return LiveRace.new(value) if value is Dictionary else null

	## What the rider has to know now, the most important first.
	var alerts: Array[AlertText]:
		get:
			var all: Array[AlertText] = []
			for one: Dictionary in raw["alerts"]:
				all.append(AlertText.new(one))
			return all


## The ride as it is now; nothing without one.
class LiveRideState:
	extends Read

	## The ride. May be null.
	var ride: LiveRide:
		get:
			var value: Variant = raw["ride"]
			return LiveRide.new(value) if value is Dictionary else null


## Where on the road the ride is.
class LiveRoad:
	extends Read

	## Laps completed; none on a road that does not begin again. An int, or null.
	var lap: Variant:
		get:
			var value: Variant = raw["lap"]
			return null if value == null else int(value)

	## The lap ridden now: "lap 2". A text, or null.
	var lap_text: Variant:
		get:
			return raw["lap_text"]

	## Distance in this lap, or on the road.
	var lap_distance_m: float:
		get:
			return raw["lap_distance_m"]

	## That in words.
	var lap_distance_text: String:
		get:
			return raw["lap_distance_text"]

	## What stands beside it: "of lap 2", or "ridden" on a road without laps.
	var lap_distance_word_text: String:
		get:
			return raw["lap_distance_word_text"]

	## Distance to the end of it.
	var to_go_m: float:
		get:
			return raw["to_go_m"]

	## That in words.
	var to_go_text: String:
		get:
			return raw["to_go_text"]

	## What stands beside it: "to the lap's end", or "to go" on a road without laps.
	var to_go_word_text: String:
		get:
			return raw["to_go_word_text"]

	## How far along it is, 0 to 1.
	var position: float:
		get:
			return raw["position"]

	## Altitude.
	var altitude_m: float:
		get:
			return raw["altitude_m"]

	## Gradient.
	var gradient_percent: float:
		get:
			return raw["gradient_percent"]

	## That in words: "7.4 %".
	var gradient_text: String:
		get:
			return raw["gradient_text"]

	## How steep that is. A word of `Steepness`.
	var steepness: String:
		get:
			return raw["steepness"]

	## Metres climbed, every lap included.
	var climbed_m: float:
		get:
			return raw["climbed_m"]

	## That in words: "213 m".
	var climbed_text: String:
		get:
			return raw["climbed_text"]

	## The next kilometre.
	var ahead: Array[Ahead]:
		get:
			var all: Array[Ahead] = []
			for one: Dictionary in raw["ahead"]:
				all.append(Ahead.new(one))
			return all

	## Where the rider is, in one line: "The Round Hill · lap 2 · 470 m · 28.3 km/h · 40 m climbed".
	var line_text: String:
		get:
			return raw["line_text"]

	## The climb that comes, is ridden or was just ridden; none if none is near. May be null.
	var climb: LiveClimb:
		get:
			var value: Variant = raw["climb"]
			return LiveClimb.new(value) if value is Dictionary else null


## The neutral roll-out: the field rides behind a lead car up to kilometre zero, where the flag
## drops.
class LiveRollOut:
	extends Read

	## How far the first of the field still have to go to kilometre zero.
	var left_m: float:
		get:
			return raw["left_m"]

	## What this is called: "Neutral start".
	var title_text: String:
		get:
			return raw["title_text"]

	## That distance's figure alone, to be shown large, in steps of ten metres: "320", "1.2".
	var left_number_text: String:
		get:
			return raw["left_number_text"]

	## The words after the figure: "m to the start".
	var left_word_text: String:
		get:
			return raw["left_word_text"]

	## Whether everybody stands and waits for the rider.
	var waits: bool:
		get:
			return raw["waits"]

	## What to say then: "The field waits for you". None while the field rolls. A text, or null.
	var waits_text: Variant:
		get:
			return raw["waits_text"]


## The wheel ahead.
class LiveWheel:
	extends Read

	## Whose it is.
	var rider_id: String:
		get:
			return raw["rider_id"]

	## His name.
	var name: String:
		get:
			return raw["name"]

	## How far ahead it is.
	var gap_m: float:
		get:
			return raw["gap_m"]

	## That in words: "0.8 m".
	var gap_text: String:
		get:
			return raw["gap_text"]

	## What the rider has to give to stay there; none unless he is held on it and moving, none once
	## he is home, and none where it is more than anybody of his level gives (`rides_away`). An int,
	## or null.
	var hold_power_w: Variant:
		get:
			var value: Variant = raw["hold_power_w"]
			return null if value == null else int(value)

	## That in words: "168 W to hold this wheel". A text, or null.
	var hold_power_text: Variant:
		get:
			return raw["hold_power_text"]

	## Whether staying there takes more than a rider with his FTP gives even for a few seconds, so
	## that no number is told. Never for a rider without an FTP.
	var rides_away: bool:
		get:
			return raw["rides_away"]

	## That in words, for the number's place: "Rides away". A text, or null.
	var rides_away_text: Variant:
		get:
			return raw["rides_away_text"]


## The bar of a week's load, in shares of the highest week that is shown.
class LoadBar:
	extends Read

	## What was ridden.
	var done: float:
		get:
			return raw["done"]

	## What is still planned.
	var to_come: float:
		get:
			return raw["to_come"]


## The map of a world, drawn for it, in a dark and a light picture of the same land.
class MapBackdrop:
	extends Read

	## The path of the dark one.
	var dark_path: String:
		get:
			return raw["dark_path"]

	## The path of the light one.
	var light_path: String:
		get:
			return raw["light_path"]

	## Its left edge, in the scale of the route's map, as all four. They may lie beyond 0 and 1.
	var west: float:
		get:
			return raw["west"]

	## Its right edge.
	var east: float:
		get:
			return raw["east"]

	## Its lower edge.
	var south: float:
		get:
			return raw["south"]

	## Its upper edge.
	var north: float:
		get:
			return raw["north"]

	## The colour around the dark one, where the pane is larger: "#23272b".
	var dark_paper: String:
		get:
			return raw["dark_paper"]

	## The colour around the light one.
	var light_paper: String:
		get:
			return raw["light_paper"]


## Something along the route that has a name, in its place in the picture.
class MapLandmark:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## How far it is from the left edge.
	var left: float:
		get:
			return raw["left"]

	## How far from the upper edge.
	var top: float:
		get:
			return raw["top"]


## A view that is asked for, in terms of a picture that was told: what of that picture is to be
## in the middle, and how much larger it is to be drawn.
class MapLook:
	extends Read

	## The picture: the `view` of a `route_map`.
	var of: MapView:
		get:
			return MapView.new(raw["of"])

	## The place of it that is to be in the middle, from its left edge, 1 being its width.
	var x: float:
		get:
			return raw["x"]

	## The same from its upper edge.
	var y: float:
		get:
			return raw["y"]

	## How many times as large as there: more than 1 is closer.
	var zoom: float:
		get:
			return raw["zoom"]


## How far one can go from a picture, in terms of that picture.
class MapReach:
	extends Read

	## How many times as large it can be drawn.
	var closer: float:
		get:
			return raw["closer"]

	## How small, as a share: at this the whole route is seen.
	var wider: float:
		get:
			return raw["wider"]

	## The leftmost place of it that can be in the middle.
	var left: float:
		get:
			return raw["left"]

	## The highest.
	var top: float:
		get:
			return raw["top"]

	## The rightmost.
	var right: float:
		get:
			return raw["right"]

	## The lowest.
	var bottom: float:
		get:
			return raw["bottom"]

	## The middle of the picture of the whole route, from the left.
	var home_left: float:
		get:
			return raw["home_left"]

	## And from the top.
	var home_top: float:
		get:
			return raw["home_top"]


## A tile of the map, in its place in the picture.
class MapTile:
	extends Read

	## The path of its picture.
	var path: String:
		get:
			return raw["path"]

	## Its left edge.
	var left: float:
		get:
			return raw["left"]

	## Its upper edge.
	var top: float:
		get:
			return raw["top"]

	## Its width.
	var width: float:
		get:
			return raw["width"]

	## Its height.
	var height: float:
		get:
			return raw["height"]


## What a picture shows, as the core tells it. An interface only hands it back.
class MapView:
	extends Read

	## Its middle, from the west, in widths of the world.
	var east: float:
		get:
			return raw["east"]

	## Its middle, from the north.
	var south: float:
		get:
			return raw["south"]

	## Widths of the world to one of its pixels.
	var scale: float:
		get:
			return raw["scale"]

	## Its width.
	var width_px: int:
		get:
			return int(raw["width_px"])

	## Its height.
	var height_px: int:
		get:
			return int(raw["height_px"])


## A route over a map. Places are parts of the picture: from its left and its top edge, 1 being
## its width and its height.
class MappedRoute:
	extends Read

	## Which route.
	var route_id: String:
		get:
			return raw["route_id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## The width the picture was asked for.
	var width_px: int:
		get:
			return int(raw["width_px"])

	## Its height.
	var height_px: int:
		get:
			return int(raw["height_px"])

	## What it shows, to be handed back to ask for another view.
	var view: MapView:
		get:
			return MapView.new(raw["view"])

	## The view that was asked for; none for the whole route. May be null.
	var asked: MapLook:
		get:
			var value: Variant = raw["asked"]
			return MapLook.new(value) if value is Dictionary else null

	## How far one can go from here.
	var reach: MapReach:
		get:
			return MapReach.new(raw["reach"])

	## Whether it is the picture of the whole route.
	var is_whole: bool:
		get:
			return raw["is_whole"]

	## The route, from its start to its end.
	var line: Array:
		get:
			return raw["line"]

	## The places along it that have a name.
	var landmarks: Array[MapLandmark]:
		get:
			var all: Array[MapLandmark] = []
			for one: Dictionary in raw["landmarks"]:
				all.append(MapLandmark.new(one))
			return all

	## The tiles that are there, to be drawn under it. Those at the edges reach beyond the picture.
	var tiles: Array[MapTile]:
		get:
			var all: Array[MapTile] = []
			for one: Dictionary in raw["tiles"]:
				all.append(MapTile.new(one))
			return all

	## Tiles of the picture shown before this one, in their places here, to be drawn under `tiles`
	## while those are on their way. Empty when they are there.
	var under: Array[MapTile]:
		get:
			var all: Array[MapTile] = []
			for one: Dictionary in raw["under"]:
				all.append(MapTile.new(one))
			return all

	## A round distance, to be drawn as a scale: the share of the picture's width it takes.
	var scale_share: float:
		get:
			return raw["scale_share"]

	## How far that is: "2 km".
	var scale_text: String:
		get:
			return raw["scale_text"]

	## Whether more of them are on their way.
	var is_loading: bool:
		get:
			return raw["is_loading"]

	## To be written on the picture, always and behind nothing: the map's licence asks for it. None
	## as long as there are no tiles. A text, or null.
	var attribution_text: Variant:
		get:
			return raw["attribution_text"]

	## Where to report a mistake in the map; none for another server. A text, or null.
	var report_url: Variant:
		get:
			return raw["report_url"]

	## Why there is no map, or not all of it. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## Something to point at on the axis.
class Mark:
	extends Read

	## Where, as a share of the axis.
	var place: float:
		get:
			return raw["place"]

	## "a step of 0 s"
	var text: String:
		get:
			return raw["text"]


## Whether planned sessions go to an account that was just connected.
class MirrorQuestion:
	extends Read

	## The question, with what a yes does at once.
	var text: String:
		get:
			return raw["text"]

	## The answer that turns it on, for a button. Old: read `MirrorQuestion.offers`.
	var yes: String:
		get:
			return raw["yes"]

	## The answer that leaves it off; the one to preselect. Old: read `MirrorQuestion.offers`.
	var no: String:
		get:
			return raw["no"]

	## What becomes of rides, whatever he answers.
	var rides: String:
		get:
			return raw["rides"]

	## The answers. The one that leaves it off is advised.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A day to move a session to.
class MoveDay:
	extends Read

	## Which. A word of `PlanDay`.
	var weekday: String:
		get:
			return raw["weekday"]

	## What the bar of a week that takes this day adds for a session of it held there: "drop to move
	## to its Tuesday".
	var bar_text: String:
		get:
			return raw["bar_text"]


## A rider to be named over where he is drawn.
class NameTag:
	extends Read

	## Who, as in `ride_race`.
	var rider_id: String:
		get:
			return raw["rider_id"]

	## His name.
	var name: String:
		get:
			return raw["name"]

	## How far ahead he is, if his is the wheel, in metres; none of who is only attacking. A float,
	## or null.
	var gap_m: Variant:
		get:
			return raw["gap_m"]

	## That in words, as said after the name: "0.8 m". A text, or null.
	var gap_text: Variant:
		get:
			return raw["gap_text"]

	## Whether he is attacking: for 15 s of riding after he did, unless he is caught, dropped or
	## home before.
	var is_attacking: bool:
		get:
			return raw["is_attacking"]


## A device that was found.
class NearbyDevice:
	extends Read

	## Its address, by which commands name it.
	var address: String:
		get:
			return raw["address"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## As `kind_text`. Old: read `NearbyDevice.kind_text`.
	var kind: String:
		get:
			return raw["kind"]

	## What it seems to be, from what it says about itself.
	var kind_text: String:
		get:
			return raw["kind_text"]

	## How strong it is heard, in dBm. An int, or null.
	var signal_dbm: Variant:
		get:
			var value: Variant = raw["signal_dbm"]
			return null if value == null else int(value)

	## It is made up, for trying the app without devices.
	var is_simulated: bool:
		get:
			return raw["is_simulated"]

	## What it is and how it is heard, in a line: "Power meter · signal -62 dBm".
	var about_text: String:
		get:
			return raw["about_text"]

	## To use it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The session to ride next.
class NextSession:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its day. A day, "2026-12-25".
	var date: String:
		get:
			return raw["date"]

	## Its day in words: "Fri 25 Dec". Old: read `NextSession.date_text`.
	var day: String:
		get:
			return raw["day"]

	## The same.
	var date_text: String:
		get:
			return raw["date_text"]

	## What it is: "Today's session", "Next session · Fri 25 Dec".
	var heading_text: String:
		get:
			return raw["heading_text"]

	## It in a line: its length, the first line of what is said about it, its load.
	var facts_text: String:
		get:
			return raw["facts_text"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## Notes on it.
	var notes: String:
		get:
			return raw["notes"]

	## What to say about it: its notes, or without any its workout in a sentence; of a race with a
	## name of its own what came of it.
	var description: String:
		get:
			return raw["description"]

	## Its planned length. May be null.
	var duration: Span:
		get:
			var value: Variant = raw["duration"]
			return Span.new(value) if value is Dictionary else null

	## Its workout; none for a ride that is up to the rider. May be null.
	var workout: WorkoutPreview:
		get:
			var value: Variant = raw["workout"]
			return WorkoutPreview.new(value) if value is Dictionary else null


## The next FTP test.
class NextTest:
	extends Read

	## The session.
	var session: String:
		get:
			return raw["session"]

	## Its day. A day, "2026-12-25".
	var date: String:
		get:
			return raw["date"]

	## That in words: "Thu 31 Dec". Old: read `NextTest.date_text`.
	var day: String:
		get:
			return raw["day"]

	## The same.
	var date_text: String:
		get:
			return raw["date_text"]

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## Something the rider should know.
class Notice:
	extends Read

	## Its number, to put it away.
	var id: int:
		get:
			return int(raw["id"])

	## When it happened.
	var at_unix_ms: int:
		get:
			return int(raw["at_unix_ms"])

	## That in words: "Fri 25 Dec, 17:31".
	var at_text: String:
		get:
			return raw["at_text"]

	## It matters at once: the trainer may still hold a load.
	var is_urgent: bool:
		get:
			return raw["is_urgent"]

	## What.
	var text: String:
		get:
			return raw["text"]

	## What can be done about it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The notices the rider has not put away, oldest first.
class NoticesState:
	extends Read

	## The notices.
	var notices: Array[Notice]:
		get:
			var all: Array[Notice] = []
			for one: Dictionary in raw["notices"]:
				all.append(Notice.new(one))
			return all

	## How many there have been so far.
	var counted: int:
		get:
			return int(raw["counted"])


## A number that is typed or stepped. The limits are those of the buttons; what is typed beyond
## them is said to be wrong where it is.
class Number:
	extends Read

	## It.
	var value: float:
		get:
			return raw["value"]

	## As it is shown.
	var value_text: String:
		get:
			return raw["value_text"]

	## The least of the buttons.
	var min: float:
		get:
			return raw["min"]

	## The most of the buttons.
	var max: float:
		get:
			return raw["max"]

	## A press of a button changes it by so much.
	var by: float:
		get:
			return raw["by"]

	## "min", "s", "%", "W", "rpm"; empty for a count.
	var unit: String:
		get:
			return raw["unit"]


## One thing that can be done.
class Offer:
	extends Read

	## What it is: for a picture on the button, a key, or the place it is drawn in. A word of
	## `Action`.
	var action: String:
		get:
			return raw["action"]

	## It on a button: "Forget".
	var label: String:
		get:
			return raw["label"]

	## The command to send, as it is. None if the rider has to give something first, such as a name
	## or a day: `action` says what. A dictionary, or null.
	var command: Variant:
		get:
			return raw["command"]

	## Why it cannot be done now, in a sentence; none if it can. The button is there, and cannot be
	## pressed. A text, or null.
	var refused_text: Variant:
		get:
			return raw["refused_text"]

	## What to ask before it is sent; none if it needs no asking. A text, or null.
	var confirm_text: Variant:
		get:
			return raw["confirm_text"]

	## What it does, or when to do it, in a sentence beside the button; none if the label says
	## enough. A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## It leads: what is best done now, and the main button of those it stands among. One at most.
	var is_advised: bool:
		get:
			return raw["is_advised"]

	## Of several of which one always holds, this one does.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]


## The plan that is open.
class OpenPlanState:
	extends Read

	## It; none if none is. May be null.
	var plan: OpenedPlan:
		get:
			var value: Variant = raw["plan"]
			return OpenedPlan.new(value) if value is Dictionary else null


## A plan as a whole, with one of its weeks in full.
class OpenedPlan:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What stands under its name: where it stands and its goal, "Following · week 3 of 17 · Gran
	## Fondo · Sat 3 Apr 2027 · in 101 days"; one that is not followed says its length too: "Not
	## followed · 8 weeks · 5 to 8 h a week · no goal date".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## It is on the calendar.
	var is_followed: bool:
		get:
			return raw["is_followed"]

	## As in the list: see `PlanRow`.
	var state_text: String:
		get:
			return raw["state_text"]

	## How far along it is, while it runs. May be null.
	var progress: PlanProgress:
		get:
			var value: Variant = raw["progress"]
			return PlanProgress.new(value) if value is Dictionary else null

	## "17 weeks".
	var weeks_text: String:
		get:
			return raw["weeks_text"]

	## "2 h 30 to 10 h a week". A text, or null.
	var hours_text: Variant:
		get:
			return raw["hours_text"]

	## Its rules and notes.
	var notes: String:
		get:
			return raw["notes"]

	## The first line of those, where there is no room for all.
	var notes_start_text: String:
		get:
			return raw["notes_start_text"]

	## What can be done with it. Stopping and deleting say what they ask first.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## What to call its file when it is exported.
	var file_name: String:
		get:
			return raw["file_name"]

	## Its phases.
	var phases: Array[PhaseSpan]:
		get:
			var all: Array[PhaseSpan] = []
			for one: Dictionary in raw["phases"]:
				all.append(PhaseSpan.new(one))
			return all

	## Its weeks, from week 1.
	var weeks: Array[PlanWeek]:
		get:
			var all: Array[PlanWeek] = []
			for one: Dictionary in raw["weeks"]:
				all.append(PlanWeek.new(one))
			return all

	## The highest load of a week, planned or done: where its bars reach the top.
	var highest_load: float:
		get:
			return raw["highest_load"]

	## Which of the weeks is now, from 0; none unless the plan runs. An int, or null.
	var current_week: Variant:
		get:
			var value: Variant = raw["current_week"]
			return null if value == null else int(value)

	## The days a session can be moved to.
	var move_days: Array[MoveDay]:
		get:
			var all: Array[MoveDay] = []
			for one: Dictionary in raw["move_days"]:
				all.append(MoveDay.new(one))
			return all

	## The week that is shown.
	var week: ShownWeek:
		get:
			return ShownWeek.new(raw["week"])


## A test that was ridden.
class PastTest:
	extends Read

	## Its ride.
	var ride: String:
		get:
			return raw["ride"]

	## Its day. A day, "2026-12-25".
	var date: String:
		get:
			return raw["date"]

	## That in words: "Thu 31 Dec 2026". Old: read `PastTest.date_text`.
	var day: String:
		get:
			return raw["day"]

	## The same.
	var date_text: String:
		get:
			return raw["date_text"]

	## Which test it was. A word of `FtpProtocol`.
	var protocol: String:
		get:
			return raw["protocol"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it says; none if it was not ridden far enough to say anything. May be null.
	var result: FtpResult:
		get:
			var value: Variant = raw["result"]
			return FtpResult.new(value) if value is Dictionary else null

	## The proposal that came of it; none if it confirmed the FTP, or says nothing. An identifier,
	## or null.
	var proposal: Variant:
		get:
			return raw["proposal"]

	## What its figure is, for a row of a list: "FTP 190 → 194 W proposed" while that waits for an
	## answer, "FTP 190 → 194 W" once accepted, "FTP 190 → 194 W, declined", "FTP 190 W confirmed".
	## The first is the FTP it was ridden with, whatever it is today. None if the test says nothing:
	## `outcome` says so. A text, or null.
	var ftp_text: Variant:
		get:
			return raw["ftp_text"]

	## What was proposed: "FTP 190 → 194 W". As above, that is what it changed then. A text, or
	## null.
	var proposed: Variant:
		get:
			return raw["proposed"]

	## Where that stands. A word of `ProposalStatus`, or null.
	var status: Variant:
		get:
			return raw["status"]

	## What the rider said to it.
	var answer: String:
		get:
			return raw["answer"]

	## What came of the test, in a sentence.
	var outcome: String:
		get:
			return raw["outcome"]

	## It in a line: "20-minute test · FTP 182 → 190 W · Accepted."
	var text: String:
		get:
			return raw["text"]

	## What can be done with it: look at its ride.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A phase of a plan.
class PhaseSpan:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it is for.
	var notes: String:
		get:
			return raw["notes"]

	## Its first week, from 1.
	var first_week: int:
		get:
			return int(raw["first_week"])

	## Its last.
	var last_week: int:
		get:
			return int(raw["last_week"])

	## Its time in words: its days if it has dates, "7 Dec to 31 Jan", else its weeks, "Weeks 1 to
	## 8".
	var span_text: String:
		get:
			return raw["span_text"]


## A plan as a grid of its weeks and their days.
class PlanGrid:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What stands beside it, as on the opened plan.
	var facts_text: String:
		get:
			return raw["facts_text"]

	## It is on the calendar.
	var is_followed: bool:
		get:
			return raw["is_followed"]

	## What can be done with the plan as a whole.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## What to call its file when it is exported.
	var file_name: String:
		get:
			return raw["file_name"]

	## The highest load of a week, planned or done: where its bar reaches the top.
	var highest_load: float:
		get:
			return raw["highest_load"]

	## Its weeks, from week 1.
	var weeks: Array[GridWeek]:
		get:
			var all: Array[GridWeek] = []
			for one: Dictionary in raw["weeks"]:
				all.append(GridWeek.new(one))
			return all

	## Adds a week after the last.
	var add_week: Offer:
		get:
			return Offer.new(raw["add_week"])

	## Takes the last week away, with its sessions.
	var remove_week: Offer:
		get:
			return Offer.new(raw["remove_week"])

	## The last change made here, if it can be taken back. May be null.
	var last_change: LastChange:
		get:
			var value: Variant = raw["last_change"]
			return LastChange.new(value) if value is Dictionary else null


## The plan that is being edited.
class PlanGridState:
	extends Read

	## It; none if none is. May be null.
	var grid: PlanGrid:
		get:
			var value: Variant = raw["grid"]
			return PlanGrid.new(value) if value is Dictionary else null


## A plan by its name.
class PlanName:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]


## How far along a followed plan is.
class PlanProgress:
	extends Read

	## The week of the plan it is in, from 1.
	var week: int:
		get:
			return int(raw["week"])

	## The weeks it has.
	var of_weeks: int:
		get:
			return int(raw["of_weeks"])

	## The share of its weeks that have begun, 0 to 1.
	var share: float:
		get:
			return raw["share"]

	## That in words: "Week 3 of 17".
	var text: String:
		get:
			return raw["text"]


## A plan in the list.
class PlanRow:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it works towards: "Gran Fondo · Sat 3 Apr 2027 · in 101 days". None without a goal. A
	## text, or null.
	var goal_text: Variant:
		get:
			return raw["goal_text"]

	## How many weeks it has.
	var weeks: int:
		get:
			return int(raw["weeks"])

	## That in words: "17 weeks".
	var weeks_text: String:
		get:
			return raw["weeks_text"]

	## The time of its weeks, from the least to the most: "2 h 30 to 10 h a week". None if no
	## session says how long it is. A text, or null.
	var hours_text: Variant:
		get:
			return raw["hours_text"]

	## A bar for each week: its planned load as a share of the highest, 0 to 1.
	var shape: Array:
		get:
			return raw["shape"]

	## It is on the calendar.
	var is_followed: bool:
		get:
			return raw["is_followed"]

	## Where it stands: "Not followed", "Following · week 3 of 17", "Begins Mon 4 Jan", "Finished"
	## or "Stopped after week 5".
	var state_text: String:
		get:
			return raw["state_text"]

	## How far along it is, while it runs. May be null.
	var progress: PlanProgress:
		get:
			var value: Variant = raw["progress"]
			return PlanProgress.new(value) if value is Dictionary else null

	## What to call its file when it is exported: "RVV 2027.json".
	var file_name: String:
		get:
			return raw["file_name"]

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A session of the plan.
class PlanSessionItem:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its week, from 1.
	var week: int:
		get:
			return int(raw["week"])

	## Its day. A word of `PlanDay`.
	var weekday: String:
		get:
			return raw["weekday"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## Notes on it.
	var notes: String:
		get:
			return raw["notes"]

	## Its length. May be null.
	var duration: Span:
		get:
			var value: Variant = raw["duration"]
			return Span.new(value) if value is Dictionary else null

	## Its expected load. A float, or null.
	var load: Variant:
		get:
			return raw["load"]

	## That in words. A text, or null.
	var load_text: Variant:
		get:
			return raw["load_text"]

	## What it is ridden by, as it is shown elsewhere. May be null.
	var workout: WorkoutPreview:
		get:
			var value: Variant = raw["workout"]
			return WorkoutPreview.new(value) if value is Dictionary else null

	## Its length and load in a line: "1 h 10 · estimated load 72".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## Its load as a card names it: "Est. load 72". A text, or null.
	var load_label: Variant:
		get:
			return raw["load_label"]

	## The entry of the calendar that stands for it, with what can be done with that. May be null.
	var card: CalendarCard:
		get:
			var value: Variant = raw["card"]
			return CalendarCard.new(value) if value is Dictionary else null

	## The day that entry stands on; None without one. A day, "2026-12-25", or null.
	var calendar_date: Variant:
		get:
			return raw["calendar_date"]

	## Why it has no entry, or where else it is: "Not on the calendar", "In the calendar on Thu 24
	## Dec". None if it is where the plan says, or the plan is not followed. A text, or null.
	var calendar_text: Variant:
		get:
			return raw["calendar_text"]

	## What can be done with it in the plan.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## It can be dragged to another day or week: it was not ridden and is not being ridden.
	var is_draggable: bool:
		get:
			return raw["is_draggable"]


## The plans.
class PlanState:
	extends Read

	## Every plan, the followed ones first, else in the order they were made.
	var plans: Array[PlanRow]:
		get:
			var all: Array[PlanRow] = []
			for one: Dictionary in raw["plans"]:
				all.append(PlanRow.new(one))
			return all

	## The goals of the followed plans that are not over, the nearest first.
	var goals: Array[GoalLine]:
		get:
			var all: Array[GoalLine] = []
			for one: Dictionary in raw["goals"]:
				all.append(GoalLine.new(one))
			return all

	## What stands over them: "Goal", or "Goals".
	var goals_title_text: String:
		get:
			return raw["goals_title_text"]

	## What is said in place of the list while there is no plan, with the ways to one that work on
	## this computer.
	var empty_text: String:
		get:
			return raw["empty_text"]


## A week of a plan.
class PlanWeek:
	extends Read

	## Which, from 1.
	var week: int:
		get:
			return int(raw["week"])

	## "Week 3". Old: read `PlanWeek.monday_text`.
	var label: String:
		get:
			return raw["label"]

	## Its Monday, if the plan is followed and the week is placed. A day, "2026-12-25", or null.
	var monday_date: Variant:
		get:
			return raw["monday_date"]

	## That in words: "21 Dec". A text, or null.
	var monday_text: Variant:
		get:
			return raw["monday_text"]

	## The time of its sessions.
	var planned_time: Span:
		get:
			return Span.new(raw["planned_time"])

	## Their load.
	var planned_load: float:
		get:
			return raw["planned_load"]

	## That in words.
	var planned_load_text: String:
		get:
			return raw["planned_load_text"]

	## The load of every ride of its days; nothing for a week without dates.
	var done_load: float:
		get:
			return raw["done_load"]

	## That in words.
	var done_load_text: String:
		get:
			return raw["done_load_text"]

	## It in a line: "Week 3 · 21 Dec · load 335 planned · 123 done".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## It is the week it is.
	var is_current: bool:
		get:
			return raw["is_current"]

	## Shows its days.
	var open: Offer:
		get:
			return Offer.new(raw["open"])

	## The days of it that take a session that is dragged: all of a plan that is not followed; of a
	## followed one those from today on.
	var drop_days: Array:
		get:
			return raw["drop_days"]

	## What its bar says to a session held over it: "Hold to open week 6".
	var hold_text: String:
		get:
			return raw["hold_text"]


## A day of the shown week.
class PlanWeekDay:
	extends Read

	## Which. A word of `PlanDay`.
	var weekday: String:
		get:
			return raw["weekday"]

	## "Tuesday".
	var weekday_text: String:
		get:
			return raw["weekday_text"]

	## Its date, if the week is placed. A day, "2026-12-25", or null.
	var date: Variant:
		get:
			return raw["date"]

	## That in words: "Tue 22 Dec". A text, or null.
	var date_text: Variant:
		get:
			return raw["date_text"]

	## It is the day it is.
	var is_today: bool:
		get:
			return raw["is_today"]

	## It is over.
	var is_past: bool:
		get:
			return raw["is_past"]

	## "Rest" for a day without sessions. A text, or null.
	var empty_text: Variant:
		get:
			return raw["empty_text"]

	## What a session of another day held over it says, if it has sessions already: "Sunday will
	## hold both". A text, or null.
	var holds_text: Variant:
		get:
			return raw["holds_text"]

	## The plan's sessions of this day.
	var sessions: Array[PlanSessionItem]:
		get:
			var all: Array[PlanSessionItem] = []
			for one: Dictionary in raw["sessions"]:
				all.append(PlanSessionItem.new(one))
			return all


## Before the ride.
class PreparationState:
	extends Read

	## What is chosen; nothing at first. May be null.
	var ride: ChosenRide:
		get:
			var value: Variant = raw["ride"]
			return ChosenRide.new(value) if value is Dictionary else null

	## Where it goes. One of "numbers", {"world": ...}, {"course": ...}. Old: read
	## `PreparationState.chosen_place, RouteChoice.is_chosen`.
	var place: Variant:
		get:
			return raw["place"]

	## That by name: the world and the route. None if they are not there any more. What there is to
	## choose from is in `RoutePickerState`. May be null.
	var chosen_place: ChosenPlace:
		get:
			var value: Variant = raw["chosen_place"]
			return ChosenPlace.new(value) if value is Dictionary else null

	## The course, if it goes along one, in an older shape: the area `chosen_route` has it with
	## everything to draw. May be null.
	var course: CourseView:
		get:
			var value: Variant = raw["course"]
			return CourseView.new(value) if value is Dictionary else null

	## Whose power counts. A word of `PowerSource`.
	var power_source: String:
		get:
			return raw["power_source"]

	## The sources to choose from, with their words. Old: read `PreparationState.power_offers`.
	var power_sources: Array[ChoiceItem]:
		get:
			var all: Array[ChoiceItem] = []
			for one: Dictionary in raw["power_sources"]:
				all.append(ChoiceItem.new(one))
			return all

	## Whose power counts. A word of `PowerSource`.
	var power_from: String:
		get:
			return raw["power_from"]

	## That in a word: "Pedals", "Trainer".
	var power_from_text: String:
		get:
			return raw["power_from_text"]

	## The sources to choose from, each to be pressed.
	var power_offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["power_offers"]:
				all.append(Offer.new(one))
			return all

	## The page of the FTP tests, with those to choose from; none before any other ride. May be
	## null.
	var test_page: TestPage:
		get:
			var value: Variant = raw["test_page"]
			return TestPage.new(value) if value is Dictionary else null

	## The ways into a ride, for any screen: the session that is next, a free ride, an FTP test, a
	## workout to choose.
	var ride_offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["ride_offers"]:
				all.append(Offer.new(one))
			return all

	## Starts the ride. While something is missing it says what. May be null.
	var start_offer: Offer:
		get:
			var value: Variant = raw["start_offer"]
			return Offer.new(value) if value is Dictionary else null

	## Why the last start failed. A text, or null.
	var failure_text: Variant:
		get:
			return raw["failure_text"]

	## The intensity in percent.
	var intensity_percent: int:
		get:
			return int(raw["intensity_percent"])

	## The devices the ride would use.
	var devices: Array[DeviceReadiness]:
		get:
			var all: Array[DeviceReadiness] = []
			for one: Dictionary in raw["devices"]:
				all.append(DeviceReadiness.new(one))
			return all

	## Whether the ride can start now. Old: read `PreparationState.start_offer`.
	var can_start: bool:
		get:
			return raw["can_start"]

	## What keeps the ride from starting, a sentence each. Nothing: it can start.
	var missing: Array:
		get:
			return raw["missing"]

	## What is good to know before starting, a sentence each.
	var remarks: Array:
		get:
			return raw["remarks"]

	## Why the last start failed. A text, or null. Old: read `PreparationState.failure_text`.
	var failure: Variant:
		get:
			return raw["failure"]

	## With the pedals chosen and no power meter: that the trainer's power counts. A text, or null.
	var stand_in_text: Variant:
		get:
			return raw["stand_in_text"]

	## Whether what is missing or remarked asks for the FTP, which is set on the Rider page.
	var is_ftp_asked: bool:
		get:
			return raw["is_ftp_asked"]

	## What the loading screen of a world says it is doing.
	var loading_text: String:
		get:
			return raw["loading_text"]

	## And what the rider does once the world is there.
	var set_off_text: String:
		get:
			return raw["set_off_text"]

	## And in its place once the start is asked, until it is answered.
	var starting_text: String:
		get:
			return raw["starting_text"]


## A step of a workout as it is laid out on the strip.
class PreviewStep:
	extends Read

	## Its name, as the rider counts: "Sweet spot 1 of 3".
	var name: String:
		get:
			return raw["name"]

	## How long it is.
	var length: Span:
		get:
			return Span.new(raw["length"])

	## Its target in words: "171 W", or "90 % FTP" without an FTP.
	var target_text: String:
		get:
			return raw["target_text"]

	## Which of the lines it is of, from 0.
	var line: int:
		get:
			return int(raw["line"])


## Altitudes along a road.
class Profile:
	extends Read

	## Metres from one to the next.
	var spacing_m: float:
		get:
			return raw["spacing_m"]

	## The altitudes, from the start to the end. The last one is at the end, even if that is less
	## than a whole space away.
	var altitudes_m: Array:
		get:
			return raw["altitudes_m"]


## A coloured piece of a profile.
class ProfileBand:
	extends Read

	## Where it begins, as a share of the way.
	var from: float:
		get:
			return raw["from"]

	## Where it ends.
	var to: float:
		get:
			return raw["to"]

	## Its colour. A dip in a climb has that of an easy road. A word of `Steepness`.
	var steepness: String:
		get:
			return raw["steepness"]

	## Its mean gradient: "8 %".
	var text: String:
		get:
			return raw["text"]


## A value of the profile and the day it holds from.
class ProfileEntry:
	extends Read

	## First day. A day, "2026-12-25". Old: read `Figure.from_date, HistoryLine.from_date`.
	var from: String:
		get:
			return raw["from"]

	## The value. One of {"weight_kg": ...}, {"height_cm": ...}, {"birth_year": ...}, {"sex": ...},
	## {"ftp_w": ...}, {"indoor_ftp_w": ...}, {"max_heart_rate": ...}, {"threshold_heart_rate":
	## ...}, {"resting_heart_rate": ...}, {"power_zones": ...}, {"heart_rate_zones": ...}. Old: read
	## `Figure.value, Figure.value_text`.
	var value: Variant:
		get:
			return raw["value"]

	## Where it comes from: "ramp test", "morning scales".
	var note: Variant:
		get:
			return raw.get("note")


## A proposal as it is put to the rider.
class ProposalCard:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Who makes it. A word of `Source`.
	var source: String:
		get:
			return raw["source"]

	## When it was made. Old: read `ProposalCard.made_unix_ms`.
	var made_at_unix_ms: int:
		get:
			return int(raw["made_at_unix_ms"])

	## Each change in a line: "Maximum heart rate 198 → 201 bpm". Old: read `ProposalCard.lines`.
	var changes: Array:
		get:
			return raw["changes"]

	## The same with the day of each apart from its text.
	var lines: Array[ChangeLine]:
		get:
			var all: Array[ChangeLine] = []
			for one: Dictionary in raw["lines"]:
				all.append(ChangeLine.new(one))
			return all

	## What has fallen out of it while it waited, because a newer proposal has decided it: to be
	## shown struck through. Accepting the proposal does nothing of it.
	var fallen: Array[FallenLine]:
		get:
			var all: Array[FallenLine] = []
			for one: Dictionary in raw["fallen"]:
				all.append(FallenLine.new(one))
			return all

	## Why.
	var reason: String:
		get:
			return raw["reason"]

	## What it rests on.
	var evidence: Array:
		get:
			return raw["evidence"]

	## What gave rise to it, such as a ride. One of {"workout": ...}, {"plan": ...}, {"session":
	## ...}, {"plan_session": ...}, {"ride": ...}, {"course": ...}, {"proposal": ...},
	## {"conversation": ...}, or null. Old: read `ProposalCard.about_kind, ProposalCard.about_id`.
	var about: Variant:
		get:
			return raw["about"]

	## What a new FTP would mean for some targets.
	var examples: Array[TargetExample]:
		get:
			var all: Array[TargetExample] = []
			for one: Dictionary in raw["examples"]:
				all.append(TargetExample.new(one))
			return all

	## The power zones as they would be with a new FTP, in the rows of `RiderState::power_zones`;
	## empty if it changes none.
	var power_zones_after: Array[ZoneRange]:
		get:
			var all: Array[ZoneRange] = []
			for one: Dictionary in raw["power_zones_after"]:
				all.append(ZoneRange.new(one))
			return all

	## What those are, which depends on what became of the proposal: "Zones if you apply it". None
	## without any. A text, or null.
	var power_zones_after_text: Variant:
		get:
			return raw["power_zones_after_text"]

	## When it is no longer worth deciding on. An int, or null. Old: read
	## `ProposalCard.expires_unix_ms`.
	var expires_at_unix_ms: Variant:
		get:
			var value: Variant = raw["expires_at_unix_ms"]
			return null if value == null else int(value)

	## Where it stands. A word of `ProposalStatus`.
	var status: String:
		get:
			return raw["status"]

	## That in a sentence: "Declined. Nothing changed."
	var status_text: String:
		get:
			return raw["status_text"]

	## What is left to show of one he declined with words, in one line: "Declined · Not Saturday".
	## None of any other. A text, or null.
	var closed_text: Variant:
		get:
			return raw["closed_text"]

	## What it is about, each once.
	var topics: Array:
		get:
			return raw["topics"]

	## The plans it concerns: those it makes, changes or removes, and those whose sessions or
	## workouts it does.
	var plans: Array:
		get:
			return raw["plans"]

	## What the rider said to it.
	var answer: String:
		get:
			return raw["answer"]

	## Why the app closed it before the rider answered, such as "replaced by a newer proposal". Its
	## status is then expired. A text, or null.
	var closed_because: Variant:
		get:
			return raw["closed_because"]

	## When it was decided on. An int, or null. Old: read `ProposalCard.decided_unix_ms`.
	var decided_at_unix_ms: Variant:
		get:
			var value: Variant = raw["decided_at_unix_ms"]
			return null if value == null else int(value)

	## The coach had the freedom for it, so it was carried out without asking: "the coach moved",
	## and not "you accepted".
	var applied_without_asking: bool:
		get:
			return raw["applied_without_asking"]

	## Whether it can be taken back: it was carried out, nobody has taken it back, and what it
	## changed is as it left it. Old: read `ProposalCard.offers`.
	var can_undo: bool:
		get:
			return raw["can_undo"]

	## Why it cannot be, though it was carried out: what of it has changed since. A text, or null.
	## Old: read `ProposalCard.offers`.
	var cannot_undo: Variant:
		get:
			return raw["cannot_undo"]

	## What to know before accepting it: that it would add something in the past, or that an earlier
	## proposal gave way to it, with everything else that one said.
	var warnings: Array:
		get:
			return raw["warnings"]

	## When it was taken back. It still counts as accepted. An int, or null. Old: read
	## `ProposalCard.undone_unix_ms`.
	var undone_at_unix_ms: Variant:
		get:
			var value: Variant = raw["undone_at_unix_ms"]
			return null if value == null else int(value)

	## When it was made.
	var made_unix_ms: int:
		get:
			return int(raw["made_unix_ms"])

	## That in words: "Tue 22 Dec, 18:41".
	var made_text: String:
		get:
			return raw["made_text"]

	## When it is no longer worth deciding on. An int, or null.
	var expires_unix_ms: Variant:
		get:
			var value: Variant = raw["expires_unix_ms"]
			return null if value == null else int(value)

	## That in words. A text, or null.
	var expires_text: Variant:
		get:
			return raw["expires_text"]

	## When it was decided on. An int, or null.
	var decided_unix_ms: Variant:
		get:
			var value: Variant = raw["decided_unix_ms"]
			return null if value == null else int(value)

	## That in words. A text, or null.
	var decided_text: Variant:
		get:
			return raw["decided_text"]

	## When it was taken back. An int, or null.
	var undone_unix_ms: Variant:
		get:
			var value: Variant = raw["undone_unix_ms"]
			return null if value == null else int(value)

	## That in words. A text, or null.
	var undone_text: Variant:
		get:
			return raw["undone_text"]

	## What gave rise to it, in a word; none if nothing did. A word of `AboutKind`, or null.
	var about_kind: Variant:
		get:
			return raw["about_kind"]

	## Which one of them. A text, or null.
	var about_id: Variant:
		get:
			return raw["about_id"]

	## What can be done with it: answer it, or take it back.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The proposals.
class ProposalsState:
	extends Read

	## Those the rider has not decided on, oldest first.
	var pending: Array[ProposalCard]:
		get:
			var all: Array[ProposalCard] = []
			for one: Dictionary in raw["pending"]:
				all.append(ProposalCard.new(one))
			return all

	## Those decided on lately, the latest first.
	var recent: Array[ProposalCard]:
		get:
			var all: Array[ProposalCard] = []
			for one: Dictionary in raw["recent"]:
				all.append(ProposalCard.new(one))
			return all


## What is asked once a ride is saved.
class PublicationQuestion:
	extends Read

	## The question: "Publish to Strava?"
	var text: String:
		get:
			return raw["text"]

	## The answers. No is chosen already: going on without a word means it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A way into a ride with what was chosen last.
class QuickStart:
	extends Read

	## Which. A word of `QuickKind`.
	var kind: String:
		get:
			return raw["kind"]

	## That in words: "Free ride".
	var label: String:
		get:
			return raw["label"]

	## The world, route or workout.
	var title: String:
		get:
			return raw["title"]

	## Its figures in a line: "14.4 km · 429 m ↑".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## Where it comes from: "Last ridden Wed 23 Dec", "Saved race". A text, or null.
	var note_text: Variant:
		get:
			return raw["note_text"]

	## A still picture of the world; none for a route without a world and for a workout. A text, or
	## null.
	var picture_path: Variant:
		get:
			return raw["picture_path"]

	## The road, for its map; none for the flat road and for a workout. May be null.
	var preview: RoutePreview:
		get:
			var value: Variant = raw["preview"]
			return RoutePreview.new(value) if value is Dictionary else null

	## The shape of the workout; empty for the others.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## Chooses it for a ride; none if there is nothing to ride. May be null.
	var ride: Offer:
		get:
			var value: Variant = raw["ride"]
			return Offer.new(value) if value is Dictionary else null

	## Another one.
	var choose: Offer:
		get:
			return Offer.new(raw["choose"])


## An attack that is planned.
class RaceAttack:
	extends Read

	## What commands name it by. It stays when the attack is moved or changed, and no other one ever
	## has it.
	var id: String:
		get:
			return raw["id"]

	## Where it starts, in metres from the beginning of the course; none if this road has no such
	## place. A float, or null.
	var at_m: Variant:
		get:
			return raw["at_m"]

	## That in words: "Lap 2, climb 1", "2.4 km to go".
	var at_text: String:
		get:
			return raw["at_text"]

	## How long it lasts.
	var duration: Span:
		get:
			return Span.new(raw["duration"])

	## The lengths to choose from.
	var durations: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["durations"]:
				all.append(Offer.new(one))
			return all

	## How hard it is, in percent of the FTP of the one who attacks.
	var strength_percent: float:
		get:
			return raw["strength_percent"]

	## That in words: "160 % of Anna's own FTP".
	var strength_text: String:
		get:
			return raw["strength_text"]

	## How hard it can be, to choose from.
	var strengths: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["strengths"]:
				all.append(Offer.new(one))
			return all

	## It on a button: "Lap 2, climb 1 · 1 min".
	var text: String:
		get:
			return raw["text"]

	## Why it is left out of the race. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## What can be done with it: take it out.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A simulated rider before the race.
class RaceBot:
	extends Read

	## What commands name him by, whatever he is called. Nobody else ever has it.
	var id: String:
		get:
			return raw["id"]

	## His name.
	var name: String:
		get:
			return raw["name"]

	## How he rides. A word of `Style`.
	var style: String:
		get:
			return raw["style"]

	## That in words: "Wheel sucker".
	var style_text: String:
		get:
			return raw["style_text"]

	## The styles to choose from.
	var styles: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["styles"]:
				all.append(Offer.new(one))
			return all

	## How strong he is, in percent of the rider's FTP, and beside it for his own mass, if that is
	## known: "98 % · 4.1 W/kg".
	var level: Amount:
		get:
			return Amount.new(raw["level"])

	## His FTP; none as long as the rider has none. A float, or null.
	var ftp_w: Variant:
		get:
			return raw["ftp_w"]

	## His body mass in kg: "55 kg", or "as you". If the rider has not said his own, that is the
	## usual one that every ride takes then, as `preparation.remarks` says.
	var mass: Amount:
		get:
			return Amount.new(raw["mass"])

	## Gives him the body mass of the rider; chosen as long as he has none of his own.
	var mass_as_you: Offer:
		get:
			return Offer.new(raw["mass_as_you"])

	## The attacks planned for him, in the order of the road, and those that have no place on it
	## last; none is shown as long as the road cannot be read.
	var attacks: Array[RaceAttack]:
		get:
			var all: Array[RaceAttack] = []
			for one: Dictionary in raw["attacks"]:
				all.append(RaceAttack.new(one))
			return all

	## What can be done with him: one more attack, another name, take him out.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## Where everybody is; nobody without a race.
class RaceFieldState:
	extends Read

	## They, the first of the race first.
	var riders: Array[FieldRider]:
		get:
			var all: Array[FieldRider] = []
			for one: Dictionary in raw["riders"]:
				all.append(FieldRider.new(one))
			return all

	## How wide the road is that the race is ridden on, in metres; none without a race. A float, or
	## null.
	var road_width_m: Variant:
		get:
			return raw["road_width_m"]


## Something along the profile of a race.
class RaceMark:
	extends Read

	## Which; that of an attack is its own.
	var id: String:
		get:
			return raw["id"]

	## Where it is, in metres from the beginning of the course.
	var at_m: float:
		get:
			return raw["at_m"]

	## That in words.
	var at_text: String:
		get:
			return raw["at_text"]

	## What stands beside it: "Anna", "Lap 2".
	var label: String:
		get:
			return raw["label"]

	## What it is. A word of `MarkKind`.
	var kind: String:
		get:
			return raw["kind"]

	## Whether it can be put elsewhere: `move_race_attack`.
	var is_movable: bool:
		get:
			return raw["is_movable"]


## Something that happened.
class RaceNews:
	extends Read

	## Which, counted from 0 in the order of time.
	var number: int:
		get:
			return int(raw["number"])

	## When, in the time of the race: of riding since its start, which is the flag after a neutral
	## roll-out.
	var at: Span:
		get:
			return Span.new(raw["at"])

	## Who.
	var rider_id: String:
		get:
			return raw["rider_id"]

	## What. A word of `RaceNewsKind`.
	var kind: String:
		get:
			return raw["kind"]

	## It in words: "Anna attacks", "You are away".
	var text: String:
		get:
			return raw["text"]


## How somebody has done.
class RaceResultLine:
	extends Read

	## Who.
	var rider_id: String:
		get:
			return raw["rider_id"]

	## His name.
	var name: String:
		get:
			return raw["name"]

	## Whether he is the rider.
	var is_me: bool:
		get:
			return raw["is_me"]

	## Which jersey he has, as in `Racer`.
	var colour: int:
		get:
			return int(raw["colour"])

	## His place.
	var rank: int:
		get:
			return int(raw["rank"])

	## That in words: "7th".
	var rank_text: String:
		get:
			return raw["rank_text"]

	## The place as a column of places shows it: "7".
	var rank_number_text: String:
		get:
			return raw["rank_number_text"]

	## His time; none if he did not finish. May be null.
	var time: Span:
		get:
			var value: Variant = raw["time"]
			return Span.new(value) if value is Dictionary else null

	## How far behind the winner he was, in seconds; none of the winner, and of who did not finish.
	## A float, or null.
	var gap_s: Variant:
		get:
			return raw["gap_s"]

	## That in words: "+11 s". A text, or null.
	var gap_text: Variant:
		get:
			return raw["gap_text"]

	## What stands in the place of a time: "Not finished". A text, or null.
	var unfinished_text: Variant:
		get:
			return raw["unfinished_text"]

	## His own time, or what stands in its place: "8:40", "Not finished".
	var clock_text: String:
		get:
			return raw["clock_text"]

	## What a list of results says of him: the winner's time, how far behind him the others were, or
	## that he did not finish: "8:40", "+11 s", "Not finished".
	var result_text: String:
		get:
			return raw["result_text"]


## A race that was ridden.
class RaceReview:
	extends Read

	## What came of it: "Race, 7th of 12", "Race, not finished".
	var about_text: String:
		get:
			return raw["about_text"]

	## The rider's place; when he ended the ride, if he did not come to the finish.
	var rank: int:
		get:
			return int(raw["rank"])

	## That in words: "7th".
	var rank_text: String:
		get:
			return raw["rank_text"]

	## What heads the card of the race, where "Race" stands above it already: "7th of 12", "Not
	## finished".
	var placing_text: String:
		get:
			return raw["placing_text"]

	## Whether he came to the finish.
	var is_finished: bool:
		get:
			return raw["is_finished"]

	## Who was there, and how far it went: "11 riders at 90 to 105 % of your FTP · 2 laps · 10 km",
	## with "500 m neutral before it" after a roll-out.
	var setup_text: String:
		get:
			return raw["setup_text"]

	## Who took part, what happened, and the result.
	var race: RideRace:
		get:
			return RideRace.new(raw["race"])


## The neutral roll-out before a race: the field behind a lead car, up to kilometre zero.
class RaceRollOut:
	extends Read

	## How long it can be, to choose from: none, 250 m, 500 m, 1 km, 2 km.
	var lengths: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["lengths"]:
				all.append(Offer.new(one))
			return all

	## How long it is on this road, in metres; 0 for none. It can be shorter than what is chosen, on
	## a road that is no loop.
	var length_m: float:
		get:
			return raw["length_m"]

	## That in words: "500 m", "None".
	var length_text: String:
		get:
			return raw["length_text"]

	## What it means for this race, in a few sentences: how long it takes, that the race's figures
	## count from the flag, and where it is steep.
	var about_text: String:
		get:
			return raw["about_text"]

	## Whether that is to be written out: a roll-out is chosen and there is a road to say it of.
	var is_told: bool:
		get:
			return raw["is_told"]

	## Where the race begins, in metres from the beginning of the course, as the marks and the
	## profile count: 0 on a loop, whose roll-out is before its line, and without one. None if the
	## road cannot be read. A float, or null.
	var start_m: Variant:
		get:
			return raw["start_m"]


## A race before it is ridden, on the road that is chosen.
class RaceSetup:
	extends Read

	## It in a line: "Race against 11 riders at 90 to 105 % of your FTP, a few planned attacks".
	var about_text: String:
		get:
			return raw["about_text"]

	## The laps. On a road that is no loop there is one, "Start to finish"; none if the road cannot
	## be read. May be null.
	var laps: Amount:
		get:
			var value: Variant = raw["laps"]
			return Amount.new(value) if value is Dictionary else null

	## Whether the end of the road is its start, so that the laps can be chosen.
	var is_loop: bool:
		get:
			return raw["is_loop"]

	## From the beginning of the course to the finish, over all laps: what the profile and its marks
	## go by. After a roll-out on a road that is no loop the race itself is shorter; that is the
	## `distance` among the figures. None if the road cannot be read. A float, or null.
	var length_m: Variant:
		get:
			return raw["length_m"]

	## About how long it takes the rider; none as long as that is not known. May be null.
	var duration: Span:
		get:
			var value: Variant = raw["duration"]
			return Span.new(value) if value is Dictionary else null

	## The figures of the whole race, in the order they are shown: distance, climbing, time,
	## steepest 100 m, climbs. As long as the time is not known its words say so, and it has no
	## value. There are none if the road cannot be read.
	var figures: Array[FigureLine]:
		get:
			var all: Array[FigureLine] = []
			for one: Dictionary in raw["figures"]:
				all.append(FigureLine.new(one))
			return all

	## What stands at the start of its profile: "0 km"; none if the road cannot be read. A text, or
	## null.
	var start_text: Variant:
		get:
			return raw["start_text"]

	## What stands at its end: "28.8 km". A text, or null.
	var end_text: Variant:
		get:
			return raw["end_text"]

	## How many riders there are besides the rider.
	var bot_count: Amount:
		get:
			return Amount.new(raw["bot_count"])

	## How strong they are, to choose from. None is chosen once they were changed by hand.
	var levels: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["levels"]:
				all.append(Offer.new(one))
			return all

	## How strong the weakest is, in percent of the rider's FTP.
	var level_min_percent: float:
		get:
			return raw["level_min_percent"]

	## How strong the strongest is.
	var level_max_percent: float:
		get:
			return raw["level_max_percent"]

	## Both in words: "90 to 105 % of your FTP".
	var level_text: String:
		get:
			return raw["level_text"]

	## How lively the racing is, to choose from. None is chosen once it was changed by hand.
	var tempers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["tempers"]:
				all.append(Offer.new(one))
			return all

	## How many attacks are planned that take place on this road; none if it cannot be read. An int,
	## or null.
	var attack_count: Variant:
		get:
			var value: Variant = raw["attack_count"]
			return null if value == null else int(value)

	## That in words: "2 planned". A text, or null.
	var attack_count_text: Variant:
		get:
			return raw["attack_count_text"]

	## The riders.
	var bots: Array[RaceBot]:
		get:
			var all: Array[RaceBot] = []
			for one: Dictionary in raw["bots"]:
				all.append(RaceBot.new(one))
			return all

	## What stands along the profile, in the order of the road: where a lap begins, and where an
	## attack does.
	var marks: Array[RaceMark]:
		get:
			var all: Array[RaceMark] = []
			for one: Dictionary in raw["marks"]:
				all.append(RaceMark.new(one))
			return all

	## The neutral metres before the race.
	var roll_out: RaceRollOut:
		get:
			return RaceRollOut.new(raw["roll_out"])

	## Whether the riders or their attacks were changed by hand.
	var is_customized: bool:
		get:
			return raw["is_customized"]

	## What can be done: one more rider, the same race with other events.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## What is wrong with it on this road. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## The race that is prepared.
class RaceSetupState:
	extends Read

	## It; none unless a race is chosen as the next ride. May be null.
	var race: RaceSetup:
		get:
			var value: Variant = raw["race"]
			return RaceSetup.new(value) if value is Dictionary else null


## Somebody who takes part.
class Racer:
	extends Read

	## What he is known by in this race.
	var id: String:
		get:
			return raw["id"]

	## His name; "You" is the rider.
	var name: String:
		get:
			return raw["name"]

	## Whether he is the rider.
	var is_me: bool:
		get:
			return raw["is_me"]

	## How he rides; none of the rider. A word of `Style`, or null.
	var style: Variant:
		get:
			return raw["style"]

	## That in words. A text, or null.
	var style_text: Variant:
		get:
			return raw["style_text"]

	## Which jersey he has, counted from 0, which is the rider's. The colours are the interface's
	## own.
	var colour: int:
		get:
			return int(raw["colour"])


## A change of place.
class RankChange:
	extends Read

	## The place before.
	var from_rank: int:
		get:
			return int(raw["from_rank"])

	## That in words: "8th".
	var from_rank_text: String:
		get:
			return raw["from_rank_text"]

	## Whether it is a better one now.
	var is_gain: bool:
		get:
			return raw["is_gain"]

	## The places gained or lost: "▲ 1", "▼ 3".
	var text: String:
		get:
			return raw["text"]

	## How long ago it was, in seconds of riding.
	var age_s: float:
		get:
			return raw["age_s"]


## How far the workout that is chosen gets on a route.
class Reach:
	extends Read

	## Metres, about.
	var distance_m: float:
		get:
			return raw["distance_m"]

	## The same in laps; none on a road that does not begin again. A float, or null.
	var laps: Variant:
		get:
			return raw["laps"]

	## It gets to the end of the route.
	var is_whole: bool:
		get:
			return raw["is_whole"]

	## It in words: "This workout gets about 1.9 laps far, 21 km".
	var text: String:
		get:
			return raw["text"]


## What the devices measure now. Apart from what else there is to say about them, because it
## changes every second.
class ReadingsState:
	extends Read

	## One for each device that says something.
	var devices: Array[DeviceReading]:
		get:
			var all: Array[DeviceReading] = []
			for one: Dictionary in raw["devices"]:
				all.append(DeviceReading.new(one))
			return all


## Taking the load off a trainer by hand, between rides.
class ReleaseOffer:
	extends Read

	## It on a button. Old: read `DeviceCard.offers`.
	var label: String:
		get:
			return raw["label"]

	## When to do it, for the rider.
	var text: String:
		get:
			return raw["text"]

	## The trainer may still hold a load: nothing has confirmed that it was released.
	var is_advised: bool:
		get:
			return raw["is_advised"]


## The fields of a repeat.
class RepeatFields:
	extends Read

	## How often it is ridden.
	var times: Number:
		get:
			return Number.new(raw["times"])

	## What is wrong with it. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## What the rider adds to a ride. Kept when its numbers are made again.
class RideAnnotations:
	extends Read

	## A name of its own, in place of the workout's. A text, or null.
	var title: Variant:
		get:
			return raw.get("title")

	## Perceived exertion, 1 (nothing at all) to 10 (everything). An int, or null.
	var rpe: Variant:
		get:
			return raw.get("rpe")

	## How it felt, 1 (the best) to 5 (the worst): the scale of intervals.icu and its direction. In
	## words: `feel_word`. An int, or null.
	var feel: Variant:
		get:
			return raw.get("feel")

	## Whatever there is to say about it.
	var note: Variant:
		get:
			return raw.get("note")

	## The course ridden. An identifier, or null.
	var course: Variant:
		get:
			return raw.get("course")

	## The virtual world ridden in, by its name. A text, or null.
	var world: Variant:
		get:
			return raw.get("world")


## What was ridden so far, as far as it is drawn. It is told again when another place of the
## line is full, and at least every ten seconds.
class RideCurve:
	extends Read

	## The mean power in each of the places the strip is divided into, all equally wide. Heights are
	## those of the strip: 1 is its top, and a sprint may be above. None: nothing was ridden there,
	## because it is still to come or was skipped. A part that was ridden again has what was ridden
	## last. Empty without a workout.
	var heights: Array:
		get:
			return raw["heights"]

	## How far along the strip the ride was when this was told, 0 to 1.
	var until: float:
		get:
			return raw["until"]

	## The time spent in each zone so far. Empty without an FTP.
	var zone_times: Array[ZoneTime]:
		get:
			var all: Array[ZoneTime] = []
			for one: Dictionary in raw["zone_times"]:
				all.append(ZoneTime.new(one))
			return all


## What was ridden so far, for the graph; nothing without a ride.
class RideCurveState:
	extends Read

	## The ride. May be null.
	var ride: RideCurve:
		get:
			var value: Variant = raw["ride"]
			return RideCurve.new(value) if value is Dictionary else null


## How a ride ended.
class RideEnd:
	extends Read

	## The ride, if it was kept: `App::review` shows it. An identifier, or null.
	var ride: Variant:
		get:
			return raw["ride"]

	## The path of its directory, if there is one. A text, or null. Old: read
	## `RideEnd.directory_path`.
	var directory: Variant:
		get:
			return raw["directory"]

	## What became of the trainer. One of {"released_by": ...}, "was_free", "not_released". Old:
	## read `RideEnd.trainer_state`.
	var trainer: Variant:
		get:
			return raw["trainer"]

	## What went wrong, the most important first. Also among the notices.
	var problems: Array:
		get:
			return raw["problems"]

	## Why there is no ride, in a sentence, if the rider did not discard it: it ended within its
	## first second. Also among the notices. A text, or null.
	var nothing_kept: Variant:
		get:
			return raw["nothing_kept"]

	## What became of the ride, in two words: "Ride saved".
	var title: String:
		get:
			return raw["title"]

	## What to do about the trainer, if it may still hold a load. A text, or null.
	var trainer_warning: Variant:
		get:
			return raw["trainer_warning"]

	## What became of the ride, in a word. A word of `RideResult`.
	var result: String:
		get:
			return raw["result"]

	## That in words: "Ride saved".
	var result_text: String:
		get:
			return raw["result_text"]

	## The path of its directory, if there is one. A text, or null.
	var directory_path: Variant:
		get:
			return raw["directory_path"]

	## What became of the trainer, in a word. A word of `TrainerState`.
	var trainer_state: String:
		get:
			return raw["trainer_state"]

	## What can be done now: make the file that is missing.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The numbers of a ride; each only if it was measured.
class RideFigures:
	extends Read

	## Time ridden.
	var duration: Span:
		get:
			return Span.new(raw["duration"])

	## Time from start to end.
	var elapsed: Span:
		get:
			return Span.new(raw["elapsed"])

	## Distance in metres. A float, or null.
	var distance_m: Variant:
		get:
			return raw["distance_m"]

	## Metres climbed, on a course. A float, or null.
	var ascent_m: Variant:
		get:
			return raw["ascent_m"]

	## Average speed in km/h. A float, or null. Old: read `RideReview.figure_list`.
	var speed_kmh: Variant:
		get:
			return raw["speed_kmh"]

	## Average power in watts. A float, or null.
	var average_power_w: Variant:
		get:
			return raw["average_power_w"]

	## Normalized power in watts. A float, or null.
	var normalized_power_w: Variant:
		get:
			return raw["normalized_power_w"]

	## Highest power of one second, in watts. A float, or null.
	var max_power_w: Variant:
		get:
			return raw["max_power_w"]

	## Best average over a minute, in watts. A float, or null.
	var best_minute_w: Variant:
		get:
			return raw["best_minute_w"]

	## Best average over 20 minutes, in watts. A float, or null.
	var best_20_minutes_w: Variant:
		get:
			return raw["best_20_minutes_w"]

	## Normalized power over FTP: 0.8 is 80 %. A float, or null.
	var intensity: Variant:
		get:
			return raw["intensity"]

	## That in words: "80 % of FTP". A text, or null.
	var intensity_text: Variant:
		get:
			return raw["intensity_text"]

	## Load. A float, or null.
	var load: Variant:
		get:
			return raw["load"]

	## Work in kJ.
	var work_kj: float:
		get:
			return raw["work_kj"]

	## Average cadence while pedalling, in rpm. A float, or null.
	var cadence_rpm: Variant:
		get:
			return raw["cadence_rpm"]

	## Average heart rate in bpm. A float, or null.
	var average_heart_rate: Variant:
		get:
			return raw["average_heart_rate"]

	## Highest heart rate in bpm. A float, or null.
	var max_heart_rate: Variant:
		get:
			return raw["max_heart_rate"]

	## Average temperature in °C. A float, or null.
	var temperature_c: Variant:
		get:
			return raw["temperature_c"]

	## The FTP it is judged by, in watts; none if there was none when it was ridden. An int, or
	## null.
	var ftp_w: Variant:
		get:
			var value: Variant = raw["ftp_w"]
			return null if value == null else int(value)

	## What it lacks for that, in a sentence; none if there was one. A text, or null.
	var no_ftp_text: Variant:
		get:
			return raw["no_ftp_text"]

	## Share of the efforts' time that was on target, 0 to 1. A float, or null.
	var on_target: Variant:
		get:
			return raw["on_target"]


## What the graph shows now.
class RideGraph:
	extends Read

	## Whether it is the workout or the road. A ride with a workout shows the workout, on a climb as
	## well. A word of `GraphShows`.
	var shows: String:
		get:
			return raw["shows"]

	## Why this part of it. A word of `GraphReason`.
	var reason: String:
		get:
			return raw["reason"]

	## Where it begins: seconds of the workout, or metres since the beginning of the road. On a road
	## that repeats the place in the lap is what is left after whole laps.
	var from: float:
		get:
			return raw["from"]

	## Where it ends, in the same.
	var to: float:
		get:
			return raw["to"]

	## The altitude at the bottom of the graph; none for a workout. A float, or null.
	var low_m: Variant:
		get:
			return raw["low_m"]

	## The altitude at its top; none for a workout. A float, or null.
	var high_m: Variant:
		get:
			return raw["high_m"]

	## It is the whole workout, or the whole road or lap. If not, a line of the whole with this part
	## marked helps.
	var is_whole: bool:
		get:
			return raw["is_whole"]

	## What to say at its left edge: "Climb in 670 m", "1.5 km into the climb". A text, or null.
	var left_text: Variant:
		get:
			return raw["left_text"]

	## What to say at its right edge: "2.7 km at 8 % · 213 m", "1.2 km · 104 m to the top". A text,
	## or null.
	var right_text: Variant:
		get:
			return raw["right_text"]


## A race: who takes part, what has happened, who is home.
class RideRace:
	extends Read

	## How many laps it has.
	var laps: int:
		get:
			return int(raw["laps"])

	## From the beginning of the course to the finish, every lap counted.
	var length_m: float:
		get:
			return raw["length_m"]

	## Where the race begins, counted the same way: 0, but after a neutral roll-out on a road that
	## is no loop.
	var start_m: float:
		get:
			return raw["start_m"]

	## Where the last kilometre begins and the flamme rouge stands, counted the same way; none in a
	## race shorter than 1.2 km. The finish is at `length_m`. A float, or null.
	var flamme_m: Variant:
		get:
			return raw["flamme_m"]

	## Kilometre zero, counted the same way: where the flag drops after a neutral roll-out; none in
	## a race without one. A float, or null.
	var zero_m: Variant:
		get:
			return raw["zero_m"]

	## How long the race is, in words: "28.8 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## How far it is. A word of `RaceStageWord`.
	var stage: String:
		get:
			return raw["stage"]

	## Everybody, the rider first.
	var riders: Array[Racer]:
		get:
			var all: Array[Racer] = []
			for one: Dictionary in raw["riders"]:
				all.append(Racer.new(one))
			return all

	## What has happened, in the order of time; the latest 50.
	var events: Array[RaceNews]:
		get:
			var all: Array[RaceNews] = []
			for one: Dictionary in raw["events"]:
				all.append(RaceNews.new(one))
			return all

	## Who is home, the first one first. After the ride everybody, also who did not finish.
	var result: Array[RaceResultLine]:
		get:
			var all: Array[RaceResultLine] = []
			for one: Dictionary in raw["result"]:
				all.append(RaceResultLine.new(one))
			return all

	## How many are not home.
	var riding_count: int:
		get:
			return int(raw["riding_count"])

	## That in words: "7 still riding"; none once everybody is home, and after the ride. A text, or
	## null.
	var riding_count_text: Variant:
		get:
			return raw["riding_count_text"]


## The race of the ride; nothing without one.
class RideRaceState:
	extends Read

	## It. May be null.
	var race: RideRace:
		get:
			var value: Variant = raw["race"]
			return RideRace.new(value) if value is Dictionary else null


## Everything there is to show about a ride.
class RideReview:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## What it was, in the words of the page before a ride: that of a test has a page of its own
	## after the ride as well. A word of `RidePage`.
	var page: String:
		get:
			return raw["page"]

	## When it began, where the rider was. A time where the rider was, "2026-12-25T17:31:00".
	var started_at: String:
		get:
			return raw["started_at"]

	## When it ended. A time where the rider was, "2026-12-25T17:31:00".
	var ended_at: String:
		get:
			return raw["ended_at"]

	## That in words: "Fri 25 Dec 2026, 17:31 to 18:41". Old: read `RideReview.when_text`.
	var when: String:
		get:
			return raw["when"]

	## Whether it was recorded elsewhere and taken in.
	var is_imported: bool:
		get:
			return raw["is_imported"]

	## The session it fulfilled, and how it met it. May be null.
	var planned: AgainstPlan:
		get:
			var value: Variant = raw["planned"]
			return AgainstPlan.new(value) if value is Dictionary else null

	## What the file it came from called it, where it goes by the session's name. A text, or null.
	var file_title_text: Variant:
		get:
			return raw["file_title_text"]

	## Says that it was not that session after all. May be null.
	var unlink: Offer:
		get:
			var value: Variant = raw["unlink"]
			return Offer.new(value) if value is Dictionary else null

	## Chooses the same ride again; none if it cannot be ridden again. May be null.
	var again: Offer:
		get:
			var value: Variant = raw["again"]
			return Offer.new(value) if value is Dictionary else null

	## Its numbers.
	var figures: RideFigures:
		get:
			return RideFigures.new(raw["figures"])

	## The efforts of its workout, none without one.
	var efforts: Array[Effort]:
		get:
			var all: Array[Effort] = []
			for one: Dictionary in raw["efforts"]:
				all.append(Effort.new(one))
			return all

	## What the rider did besides: a sprint in the cool-down. See `crate::efforts`.
	var unplanned_efforts: Array[UnplannedEffort]:
		get:
			var all: Array[UnplannedEffort] = []
			for one: Dictionary in raw["unplanned_efforts"]:
				all.append(UnplannedEffort.new(one))
			return all

	## Its course over time.
	var series: RideSeries:
		get:
			return RideSeries.new(raw["series"])

	## Time in each power zone of the rider that day, easiest first.
	var power_zones: Array[ZoneTime]:
		get:
			var all: Array[ZoneTime] = []
			for one: Dictionary in raw["power_zones"]:
				all.append(ZoneTime.new(one))
			return all

	## Time in each heart-rate zone of the rider that day; none if his zones are not known.
	var heart_rate_zones: Array[ZoneTime]:
		get:
			var all: Array[ZoneTime] = []
			for one: Dictionary in raw["heart_rate_zones"]:
				all.append(ZoneTime.new(one))
			return all

	## What the rider says about it. How it felt goes from 1, the best, to 5.
	var annotations: RideAnnotations:
		get:
			return RideAnnotations.new(raw["annotations"])

	## How it felt, in a word: "Good". None if he has not said. A text, or null.
	var feel_text: Variant:
		get:
			return raw["feel_text"]

	## The words there are for that, the best first; the one he gave is chosen.
	var feel_offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["feel_offers"]:
				all.append(Offer.new(one))
			return all

	## How hard it was: "6 of 10". None if he has not said. A text, or null.
	var effort_text: Variant:
		get:
			return raw["effort_text"]

	## The scale of that, one offer for each step; the one he gave is chosen.
	var effort_offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["effort_offers"]:
				all.append(Offer.new(one))
			return all

	## What the scale means: "Effort, 1 (very easy) to 10 (maximal)".
	var effort_scale_text: String:
		get:
			return raw["effort_scale_text"]

	## His note; empty if there is none.
	var note_text: String:
		get:
			return raw["note_text"]

	## To write one, or another. The text is to be asked for.
	var note_offer: Offer:
		get:
			return Offer.new(raw["note_offer"])

	## The race it was: what came of it, who took part and what happened. None of any other ride.
	## May be null.
	var race: RaceReview:
		get:
			var value: Variant = raw["race"]
			return RaceReview.new(value) if value is Dictionary else null

	## The strip of its workout, or of the ride without one, as in the calendar.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## What an FTP test says, if it was one. May be null.
	var test: FtpResult:
		get:
			var value: Variant = raw["test"]
			return FtpResult.new(value) if value is Dictionary else null

	## What that rests on: "Your best 20 minutes: 200 W, from 15:00"; of a test that was not ridden
	## far enough, that. None if it was no test. A text, or null.
	var test_text: Variant:
		get:
			return raw["test_text"]

	## Where in the ride that is, to be marked on the chart; none without a result. May be null.
	var test_stretch: TestStretch:
		get:
			var value: Variant = raw["test_stretch"]
			return TestStretch.new(value) if value is Dictionary else null

	## The proposals it gave rise to, whatever became of them; they are among `App::proposals`.
	var proposals: Array:
		get:
			return raw["proposals"]

	## Where it stands with the platform the app synchronises with. One of "not_sent", {"sent":
	## ...}, {"waiting": ...}, {"refused": ...}. Old: read `RideReview.upload_state`.
	var upload: Variant:
		get:
			return raw["upload"]

	## That in words: "Uploaded to intervals.icu · 18:42", or "Taken in from intervals.icu" of one
	## that came from there. None if it is not there and not meant to be. A text, or null.
	var upload_text: Variant:
		get:
			return raw["upload_text"]

	## Its page at intervals.icu, to open in the browser; none before it is there. A text, or null.
	var upload_page: Variant:
		get:
			return raw["upload_page"]

	## Where what he says of it (its `feel`, effort and note) stands with intervals.icu. None if
	## there is nothing to say: he has said nothing, or the ride is not there. A word of
	## `AnnotationWord`, or null.
	var annotation_state: Variant:
		get:
			return raw["annotation_state"]

	## That in words: "How it felt is on intervals.icu". A text, or null.
	var annotation_text: Variant:
		get:
			return raw["annotation_text"]

	## Whether the rider is to be asked to send it there (`App::answer_upload`). Old: read
	## `RideReview.offers`.
	var asks_to_upload: bool:
		get:
			return raw["asks_to_upload"]

	## When it was saved here. Old: read `RideReview.saved_unix_ms`.
	var saved_at_unix_ms: int:
		get:
			return int(raw["saved_at_unix_ms"])

	## That in words: "Saved on this computer · 18:41".
	var saved_text: String:
		get:
			return raw["saved_text"]

	## Where it stands with Strava. One of {"open": ...}, {"not_available": ...}, "declined",
	## {"wanted": ...}. Old: read `RideReview.publication_state`.
	var publication: Variant:
		get:
			return raw["publication"]

	## That in words: "Published to Strava".
	var publication_text: String:
		get:
			return raw["publication_text"]

	## Whether the app can send it there now that he presses the offer to: Strava is linked. Without
	## a link he makes it ready with that offer, and uploads it himself. Old: read
	## `RideReview.offers`.
	var can_publish: bool:
		get:
			return raw["can_publish"]

	## Its page on Strava ("View on Strava"), to open in the browser; none before the app has sent
	## it. A text, or null.
	var publication_url: Variant:
		get:
			return raw["publication_url"]

	## What to ask him about it now that it has been saved; none once he has answered or gone on, or
	## if he does not want to be asked. May be null.
	var publication_question: PublicationQuestion:
		get:
			var value: Variant = raw["publication_question"]
			return PublicationQuestion.new(value) if value is Dictionary else null

	## The coach's look at it, which he takes by himself; none if the setting is off, the ride was
	## not recorded here or nothing was ever tried. May be null.
	var coach_look: CoachLook:
		get:
			var value: Variant = raw["coach_look"]
			return CoachLook.new(value) if value is Dictionary else null

	## The line under its name: when, where, and how it met the plan: "Mon 21 Dec 2026, 17:31 to
	## 18:36 · indoor · done as planned".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## When it was: "Fri 25 Dec 2026, 17:31 to 18:41".
	var when_text: String:
		get:
			return raw["when_text"]

	## Its numbers in words, in the order they are shown; what was not measured is not among them.
	var figure_list: Array[FigureLine]:
		get:
			var all: Array[FigureLine] = []
			for one: Dictionary in raw["figure_list"]:
				all.append(FigureLine.new(one))
			return all

	## Whether its FIT file is there. A word of `FitFile`.
	var fit_file: String:
		get:
			return raw["fit_file"]

	## Where it stands with intervals.icu, in a word. A word of `TransferWord`.
	var upload_state: String:
		get:
			return raw["upload_state"]

	## Its page there, to open in the browser; none before it is there. A text, or null.
	var upload_page_url: Variant:
		get:
			return raw["upload_page_url"]

	## Where it stands with Strava, in a word. A word of `PublicationWord`.
	var publication_state: String:
		get:
			return raw["publication_state"]

	## When it was saved here.
	var saved_unix_ms: int:
		get:
			return int(raw["saved_unix_ms"])

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## Where it stands with each service it goes to: intervals.icu, then Strava. One that rides
	## never go to has no row.
	var services: Array[ServiceRow]:
		get:
			var all: Array[ServiceRow] = []
			for one: Dictionary in raw["services"]:
				all.append(ServiceRow.new(one))
			return all

	## The same of this computer, for the summary after a ride.
	var local_row: ServiceRow:
		get:
			return ServiceRow.new(raw["local_row"])


## The ride that is open, or why it cannot be shown.
class RideReviewState:
	extends Read

	## Whether one is open. A word of `ReviewStage`.
	var stage: String:
		get:
			return raw["stage"]

	## It; none if none is open, or it cannot be shown. May be null.
	var ride: RideReview:
		get:
			var value: Variant = raw["ride"]
			return RideReview.new(value) if value is Dictionary else null

	## Why it cannot be shown. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## The road a ride goes along, a world's or a route's. It does not change.
class RideRoad:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## The world it is in, by its identifier; none on a route of its own. A text, or null.
	var world_id: Variant:
		get:
			return raw["world_id"]

	## How long it is, or one lap of it.
	var length_m: float:
		get:
			return raw["length_m"]

	## That in words: "11 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## What it climbs.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## That in words: "166 m".
	var ascent_text: String:
		get:
			return raw["ascent_text"]

	## Its lowest altitude.
	var lowest_m: float:
		get:
			return raw["lowest_m"]

	## Its highest altitude.
	var highest_m: float:
		get:
			return raw["highest_m"]

	## Whether it begins again when it is over.
	var is_repeating: bool:
		get:
			return raw["is_repeating"]

	## Whether its end is its start.
	var is_loop: bool:
		get:
			return raw["is_loop"]

	## The road seen from above: x to the east and y to the north, both from 0 to 1 in the same
	## scale. Empty if it has no places.
	var map: Array:
		get:
			return raw["map"]

	## Its whole profile.
	var profile: Profile:
		get:
			return Profile.new(raw["profile"])

	## Its climbs, in order.
	var climbs: Array[RoadClimb]:
		get:
			var all: Array[RoadClimb] = []
			for one: Dictionary in raw["climbs"]:
				all.append(RoadClimb.new(one))
			return all

	## What along it has a name.
	var landmarks: Array[Landmark]:
		get:
			var all: Array[Landmark] = []
			for one: Dictionary in raw["landmarks"]:
				all.append(Landmark.new(one))
			return all


## The road of the ride; nothing without a ride, or without a road.
class RideRoadState:
	extends Read

	## The road. May be null.
	var road: RideRoad:
		get:
			var value: Variant = raw["road"]
			return RideRoad.new(value) if value is Dictionary else null


## A ride over time, evenly sampled: each value is the mean of `step_s` seconds ridden, pauses
## cut out; the last one may be of fewer.
class RideSeries:
	extends Read

	## Seconds from one value to the next.
	var step_s: int:
		get:
			return int(raw["step_s"])

	## Power in watts.
	var power_w: Array:
		get:
			return raw["power_w"]

	## Power asked for, in watts.
	var target_w: Array:
		get:
			return raw["target_w"]

	## Heart rate in bpm.
	var heart_rate: Array:
		get:
			return raw["heart_rate"]

	## Cadence in rpm.
	var cadence_rpm: Array:
		get:
			return raw["cadence_rpm"]

	## Altitude in metres, on a course.
	var altitude_m: Array:
		get:
			return raw["altitude_m"]

	## Where the power scale of the chart ends, from 0 on.
	var power_scale_w: float:
		get:
			return raw["power_scale_w"]

	## The least and the most of the chart's scale of heart rates.
	var heart_rate_scale: Variant:
		get:
			return raw["heart_rate_scale"]

	## What the power of the chart is, for its legend: "Power, 0–200 W".
	var power_legend_text: String:
		get:
			return raw["power_legend_text"]

	## The same of the heart rate: "Heart rate, 80–180 bpm".
	var heart_rate_legend_text: String:
		get:
			return raw["heart_rate_legend_text"]

	## The time it covers: "0:00 – 1:05:21".
	var time_legend_text: String:
		get:
			return raw["time_legend_text"]


## Steps that are ridden several times over. Where one repeat holds another, the outer one.
class RideSet:
	extends Read

	## Its first step, from 0.
	var first_step: int:
		get:
			return int(raw["first_step"])

	## Its last step.
	var last_step: int:
		get:
			return int(raw["last_step"])

	## How often it is ridden.
	var rounds: int:
		get:
			return int(raw["rounds"])

	## Where it begins in the workout, in seconds.
	var from_s: float:
		get:
			return raw["from_s"]

	## Where it ends.
	var to_s: float:
		get:
			return raw["to_s"]

	## It in words: "3 × 10 / 5 min".
	var text: String:
		get:
			return raw["text"]


## What the ride screen draws, but for the numbers. It is told again when a step begins, the
## rider changes something, or the ride pauses.
class RideSetup:
	extends Read

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## What kind it is. One of "workout", {"ftp_test": ...}, {"slope": ...}, {"level": ...},
	## "course". Old: read `RideSetup.ride_kind, RideSetup.protocol`.
	var kind: Variant:
		get:
			return raw["kind"]

	## The same in a word. A word of `KindWord`.
	var ride_kind: String:
		get:
			return raw["ride_kind"]

	## The FTP test it is; none if it is none. A word of `FtpProtocol`, or null.
	var protocol: Variant:
		get:
			return raw["protocol"]

	## The rider's FTP in this ride; none if it is not known. An int, or null.
	var ftp_w: Variant:
		get:
			var value: Variant = raw["ftp_w"]
			return null if value == null else int(value)

	## What is missing without it, and what to do: in the place of the zones. None if it is known. A
	## text, or null.
	var no_ftp_text: Variant:
		get:
			return raw["no_ftp_text"]

	## Its workout as it is now, if it has one. May be null.
	var workout: RideWorkout:
		get:
			var value: Variant = raw["workout"]
			return RideWorkout.new(value) if value is Dictionary else null

	## What the rider can do now.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all

	## What to ask him once before the ride is ended now, above the offers `save` and `discard`.
	var end_question: EndQuestion:
		get:
			return EndQuestion.new(raw["end_question"])

	## Whether the offer `skip` ends the ride and saves it, as on the last step: then the same is
	## asked before it is sent, and saving means to send it.
	var skip_ends_ride: bool:
		get:
			return raw["skip_ends_ride"]

	## As `workout.length`. May be null. Old: read `RideWorkout.length`.
	var planned: Span:
		get:
			var value: Variant = raw["planned"]
			return Span.new(value) if value is Dictionary else null

	## That as it is said after the time ridden: "of 1 h 05". A text, or null.
	var planned_of_text: Variant:
		get:
			return raw["planned_of_text"]

	## As `workout.steps`: the strip, a block for each step; empty without one. Old: read
	## `RideWorkout.steps`.
	var strip: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["strip"]:
				all.append(Block.new(one))
			return all

	## As `workout.steps`: their names. Old: read `RideStep.name`.
	var steps: Array:
		get:
			return raw["steps"]

	## The zone bar: the rider's zones on a scale of power. Empty without an FTP.
	var zone_bar: Array[Segment]:
		get:
			var all: Array[Segment] = []
			for one: Dictionary in raw["zone_bar"]:
				all.append(Segment.new(one))
			return all

	## Whether the bar starts as the time in each zone instead: the setting "Zone bar" as it was
	## when the ride started. A click on the bar switches it for this ride.
	var zone_bar_by_time: bool:
		get:
			return raw["zone_bar_by_time"]

	## The course, if it goes along one. May be null.
	var course: CourseView:
		get:
			var value: Variant = raw["course"]
			return CourseView.new(value) if value is Dictionary else null

	## The virtual world, by its name. A text, or null.
	var world: Variant:
		get:
			return raw["world"]


## What of the ride changes only with what the rider does and with the steps of its workout;
## nothing without one.
class RideSetupState:
	extends Read

	## The ride. May be null.
	var ride: RideSetup:
		get:
			var value: Variant = raw["ride"]
			return RideSetup.new(value) if value is Dictionary else null


## Where the ride is, in a word, and how it ended.
class RideStageState:
	extends Read

	## Where it is. A word of `StageWord`.
	var stage: String:
		get:
			return raw["stage"]

	## How it ended; none before that. May be null.
	var over: RideEnd:
		get:
			var value: Variant = raw["over"]
			return RideEnd.new(value) if value is Dictionary else null


## A step of the workout as it is ridden. Places are fractions of the strip.
class RideStep:
	extends Read

	## Its name, as the rider counts: "Sweet spot 1 of 3".
	var name: String:
		get:
			return raw["name"]

	## How long it is, with what was added.
	var length: Span:
		get:
			return Span.new(raw["length"])

	## Its target at the start, intensity applied; none if the power is up to the rider. An int, or
	## null.
	var from_w: Variant:
		get:
			var value: Variant = raw["from_w"]
			return null if value == null else int(value)

	## Its target at the end: another one in a ramp. Of a range, both have the middle, which is what
	## the trainer aims at. An int, or null.
	var to_w: Variant:
		get:
			var value: Variant = raw["to_w"]
			return null if value == null else int(value)

	## Its target in words: "171 W", "95 → 133 W", "165–175 W", "your choice".
	var target_text: String:
		get:
			return raw["target_text"]

	## The same against the FTP: "90 % FTP"; none without a target. A text, or null.
	var share_text: Variant:
		get:
			return raw["share_text"]

	## The zone of its middle; none without a target. An int, or null.
	var zone: Variant:
		get:
			var value: Variant = raw["zone"]
			return null if value == null else int(value)

	## Left edge on the strip.
	var left: float:
		get:
			return raw["left"]

	## Right edge.
	var right: float:
		get:
			return raw["right"]

	## Height of the left side: the tallest step, or the FTP, is 1.
	var left_height: float:
		get:
			return raw["left_height"]

	## Height of the right side.
	var right_height: float:
		get:
			return raw["right_height"]

	## It has no target on purpose: the rider chooses his power, and its height is the power it is
	## meant for, if there is one.
	var is_free: bool:
		get:
			return raw["is_free"]

	## Its height means something; if not, there is none to draw.
	var has_height: bool:
		get:
			return raw["has_height"]

	## Which of the sets it belongs to, from 0; none if it is not repeated. An int, or null.
	var set: Variant:
		get:
			var value: Variant = raw["set"]
			return null if value == null else int(value)

	## In which round of the set it is, from 1. An int, or null.
	var round: Variant:
		get:
			var value: Variant = raw["round"]
			return null if value == null else int(value)

	## It is behind the rider, ridden or skipped.
	var is_done: bool:
		get:
			return raw["is_done"]


## The workout of a ride.
class RideWorkout:
	extends Read

	## How long it is, with what the rider has added.
	var length: Span:
		get:
			return Span.new(raw["length"])

	## How long it was planned to be.
	var planned_length: Span:
		get:
			return Span.new(raw["planned_length"])

	## Its steps, repeats laid out. `LiveRide::step` counts them from 0.
	var steps: Array[RideStep]:
		get:
			var all: Array[RideStep] = []
			for one: Dictionary in raw["steps"]:
				all.append(RideStep.new(one))
			return all

	## Its sets, in order: what is repeated.
	var sets: Array[RideSet]:
		get:
			var all: Array[RideSet] = []
			for one: Dictionary in raw["sets"]:
				all.append(RideSet.new(one))
			return all


## The rider.
class RiderState:
	extends Read

	## Each figure with its history.
	var figures: Array[Figure]:
		get:
			var all: Array[Figure] = []
			for one: Dictionary in raw["figures"]:
				all.append(Figure.new(one))
			return all

	## FTP over body mass, if both are known. A float, or null.
	var watts_per_kg: Variant:
		get:
			return raw["watts_per_kg"]

	## That in words: "3.2 W/kg". A text, or null.
	var watts_per_kg_text: Variant:
		get:
			return raw["watts_per_kg_text"]

	## The power zones in watts; none without an FTP.
	var power_zones: Array[ZoneRange]:
		get:
			var all: Array[ZoneRange] = []
			for one: Dictionary in raw["power_zones"]:
				all.append(ZoneRange.new(one))
			return all

	## The heart-rate zones in bpm; none without the heart rate they rest on.
	var heart_rate_zones: Array[ZoneRange]:
		get:
			var all: Array[ZoneRange] = []
			for one: Dictionary in raw["heart_rate_zones"]:
				all.append(ZoneRange.new(one))
			return all

	## The heart rate they rest on, while it is not known and there are none. A word of `ZoneBasis`,
	## or null.
	var heart_rate_zones_missing: Variant:
		get:
			return raw["heart_rate_zones_missing"]

	## That in words, with what to do. A text, or null.
	var heart_rate_zones_missing_text: Variant:
		get:
			return raw["heart_rate_zones_missing_text"]

	## Every change of every figure, the latest first.
	var history: Array[HistoryLine]:
		get:
			var all: Array[HistoryLine] = []
			for one: Dictionary in raw["history"]:
				all.append(HistoryLine.new(one))
			return all

	## The bicycle that gives speed and distance. Until the rider has set one it is the plain road
	## bicycle that is assumed: changing a figure of it and giving it back (`App::set_bike`) makes
	## it his. May be null.
	var bike: Bike:
		get:
			var value: Variant = raw["bike"]
			return Bike.new(value) if value is Dictionary else null

	## Whether that is only assumed.
	var bike_is_assumed: bool:
		get:
			return raw["bike_is_assumed"]

	## Since when the FTP holds, and when it is tested next: "Set on Mon 7 Dec 2026. Next test
	## planned Thu 31 Dec." None without an FTP. A text, or null.
	var ftp_text: Variant:
		get:
			return raw["ftp_text"]

	## The way to the page of the FTP tests: to the one he prefers. May be null.
	var test_offer: Offer:
		get:
			var value: Variant = raw["test_offer"]
			return Offer.new(value) if value is Dictionary else null

	## The next FTP test in the calendar. May be null.
	var next_test: NextTest:
		get:
			var value: Variant = raw["next_test"]
			return NextTest.new(value) if value is Dictionary else null

	## The FTP tests there are, and which of them can be ridden.
	var tests: Array[TestOffer]:
		get:
			var all: Array[TestOffer] = []
			for one: Dictionary in raw["tests"]:
				all.append(TestOffer.new(one))
			return all

	## The tests that were ridden, the latest first. Old: read `TestPage::past_tests`.
	var past_tests: Array[PastTest]:
		get:
			var all: Array[PastTest] = []
			for one: Dictionary in raw["past_tests"]:
				all.append(PastTest.new(one))
			return all


## A climb of the road.
class RoadClimb:
	extends Read

	## Its foot, in metres from the start of the lap.
	var start_m: float:
		get:
			return raw["start_m"]

	## Its top. Past the length of the road if it goes on in the next lap.
	var end_m: float:
		get:
			return raw["end_m"]

	## What it gains.
	var gain_m: float:
		get:
			return raw["gain_m"]

	## Its mean gradient.
	var average_percent: float:
		get:
			return raw["average_percent"]

	## The steepest 100 m of it.
	var steepest_percent: float:
		get:
			return raw["steepest_percent"]

	## It in words: "2.7 km at 8 % · 213 m".
	var text: String:
		get:
			return raw["text"]

	## "14 % at its steepest".
	var steepest_text: String:
		get:
			return raw["steepest_text"]

	## Both in a line: "2.7 km at 8 % · 213 m · 14 % at its steepest".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## It in pieces, counted like the climb.
	var stretches: Array[ClimbStretch]:
		get:
			var all: Array[ClimbStretch] = []
			for one: Dictionary in raw["stretches"]:
				all.append(ClimbStretch.new(one))
			return all


## An imported route in a list.
class RouteCard:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Its length.
	var length_m: float:
		get:
			return raw["length_m"]

	## That in words: "31 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## What it climbs.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## That in words: "272 m".
	var ascent_text: String:
		get:
			return raw["ascent_text"]

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A route of a world, or without one.
class RouteChoice:
	extends Read

	## What it is chosen by, within its world.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Where it comes from: "Imported GPX", "Virtual road".
	var source_text: String:
		get:
			return raw["source_text"]

	## It in a sentence, if there is something to say that is not in the preview. A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## What to show of it; none for the flat road, and for a file that cannot be read. May be null.
	var preview: RoutePreview:
		get:
			var value: Variant = raw["preview"]
			return RoutePreview.new(value) if value is Dictionary else null

	## How far the workout that is chosen gets on it; none without a workout. May be null.
	var reach: Reach:
		get:
			var value: Variant = raw["reach"]
			return Reach.new(value) if value is Dictionary else null

	## Whether the ride goes along it.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]

	## Chooses it, and its world.
	var choose: Offer:
		get:
			return Offer.new(raw["choose"])

	## Takes it out of the routes; none for one that is not the rider's. May be null.
	var remove: Offer:
		get:
			var value: Variant = raw["remove"]
			return Offer.new(value) if value is Dictionary else null


## The route that is open large; nothing without one.
class RouteMapState:
	extends Read

	## Its map. May be null.
	var map: MappedRoute:
		get:
			var value: Variant = raw["map"]
			return MappedRoute.new(value) if value is Dictionary else null


## The worlds and routes to choose from, while somebody looks at them: with their previews they
## are large, and nobody else needs them.
class RoutePickerState:
	extends Read

	## "No world" first; none while the picker is closed.
	var worlds: Variant:
		get:
			return raw["worlds"]


## A route as it is shown before a ride, wherever that is: in the pickers and on the page before
## the ride. It is one lap of a road that has laps; whoever shows several, repeats it.
class RoutePreview:
	extends Read

	## Its length.
	var length_m: float:
		get:
			return raw["length_m"]

	## That in words: "11 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## What it climbs.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## That in words: "166 m".
	var ascent_text: String:
		get:
			return raw["ascent_text"]

	## Its length and its climb in a line: "14 km · 429 m ↑".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## Its lowest altitude.
	var lowest_m: float:
		get:
			return raw["lowest_m"]

	## That in words.
	var lowest_text: String:
		get:
			return raw["lowest_text"]

	## Its highest altitude.
	var highest_m: float:
		get:
			return raw["highest_m"]

	## That in words.
	var highest_text: String:
		get:
			return raw["highest_text"]

	## The gradient of its steepest 100 m.
	var steepest_percent: float:
		get:
			return raw["steepest_percent"]

	## That in words: "14 % at its steepest".
	var steepest_text: String:
		get:
			return raw["steepest_text"]

	## Its figures as they stand in a row, each with its name: "14.4 km", "distance a lap".
	var figures: Array[FigureLine]:
		get:
			var all: Array[FigureLine] = []
			for one: Dictionary in raw["figures"]:
				all.append(FigureLine.new(one))
			return all

	## What stands at the start of its profile: "0 km".
	var start_text: String:
		get:
			return raw["start_text"]

	## What stands at its end: "14.4 km".
	var end_text: String:
		get:
			return raw["end_text"]

	## How many climbs it has.
	var climb_count: int:
		get:
			return int(raw["climb_count"])

	## That in words: "7 climbs".
	var climbs_text: String:
		get:
			return raw["climbs_text"]

	## They themselves, in order.
	var climbs: Array[RoadClimb]:
		get:
			var all: Array[RoadClimb] = []
			for one: Dictionary in raw["climbs"]:
				all.append(RoadClimb.new(one))
			return all

	## What along it has a name, to be written on its map.
	var landmarks: Array[Landmark]:
		get:
			var all: Array[Landmark] = []
			for one: Dictionary in raw["landmarks"]:
				all.append(Landmark.new(one))
			return all

	## Whether its end is its start.
	var is_loop: bool:
		get:
			return raw["is_loop"]

	## The coloured pieces of its profile: the climbs, by their gradient, in their order. Between
	## them it has no colour.
	var bands: Array[ProfileBand]:
		get:
			var all: Array[ProfileBand] = []
			for one: Dictionary in raw["bands"]:
				all.append(ProfileBand.new(one))
			return all

	## Its profile in slices of equal length.
	var slices: Array[Slice]:
		get:
			var all: Array[Slice] = []
			for one: Dictionary in raw["slices"]:
				all.append(Slice.new(one))
			return all

	## The road seen from above, as in `CourseView::map`.
	var map: Array:
		get:
			return raw["map"]

	## How many metres one unit of that is, for a scale.
	var map_unit_m: float:
		get:
			return raw["map_unit_m"]

	## The picture that lies under it; none without one. The line is then drawn on the plain ground.
	## May be null.
	var backdrop: MapBackdrop:
		get:
			var value: Variant = raw["backdrop"]
			return MapBackdrop.new(value) if value is Dictionary else null

	## Where on Earth it is; none for a road that is nowhere, or only laid somewhere. Such a route
	## can be shown over a map of the streets: `open_route_map`. May be null.
	var track: Track:
		get:
			var value: Variant = raw["track"]
			return Track.new(value) if value is Dictionary else null


## A line of the list.
class Row:
	extends Read

	## Which.
	var id: int:
		get:
			return int(raw["id"])

	## What it is. A word of `RowKind`.
	var kind: String:
		get:
			return raw["kind"]

	## The repeat that holds it. An int, or null.
	var parent_id: Variant:
		get:
			var value: Variant = raw["parent_id"]
			return null if value == null else int(value)

	## How many repeats hold it.
	var depth: int:
		get:
			return int(raw["depth"])

	## How many repeats end with it.
	var closes: int:
		get:
			return int(raw["closes"])

	## What to call it in a sentence: its cue, or "the 10 min step".
	var name_text: String:
		get:
			return raw["name_text"]

	## How long a step is, "3 ×" for a repeat.
	var length_text: String:
		get:
			return raw["length_text"]

	## The target of a step, "repeat · 45 min in all" for a repeat.
	var target_text: String:
		get:
			return raw["target_text"]

	## The cue of a step.
	var cue: String:
		get:
			return raw["cue"]

	## The cadence of a step. A text, or null.
	var cadence_text: Variant:
		get:
			return raw["cadence_text"]

	## The zone of a step's power; none for a free ride and a repeat. An int, or null.
	var zone: Variant:
		get:
			var value: Variant = raw["zone"]
			return null if value == null else int(value)

	## A step without a target.
	var is_free: bool:
		get:
			return raw["is_free"]

	## It is the chosen one.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]

	## Its length is wrong.
	var is_length_wrong: bool:
		get:
			return raw["is_length_wrong"]

	## Its target is wrong.
	var is_target_wrong: bool:
		get:
			return raw["is_target_wrong"]

	## Something of it is wrong.
	var is_wrong: bool:
		get:
			return raw["is_wrong"]

	## What its menu offers.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## Saving a workout that sessions to come ride: what becomes of them.
class SaveQuestion:
	extends Read

	## How many sessions ride it, and of what: "Used by 6 sessions of Spring".
	var title_text: String:
		get:
			return raw["title_text"]

	## The two answers, told.
	var text: String:
		get:
			return raw["text"]

	## Keep the sessions as they are and save this as a new workout.
	var copy: Offer:
		get:
			return Offer.new(raw["copy"])

	## Change it in the sessions still to come too.
	var change: Offer:
		get:
			return Offer.new(raw["change"])

	## Back to the editor, nothing saved.
	var dismiss: Offer:
		get:
			return Offer.new(raw["dismiss"])


## One zone on the bar. Positions are fractions of the bar's width.
class Segment:
	extends Read

	## The zone.
	var zone: int:
		get:
			return int(raw["zone"])

	## Left edge.
	var start: float:
		get:
			return raw["start"]

	## Right edge.
	var end: float:
		get:
			return raw["end"]

	## Highest power of the zone; `None` for the open-ended top one. An int, or null.
	var upper_w: Variant:
		get:
			var value: Variant = raw["upper_w"]
			return null if value == null else int(value)


## A part of the app beside the rides that does not work.
class ServiceFailure:
	extends Read

	## Which, by the name its host gives it.
	var service: String:
		get:
			return raw["service"]

	## What the rider calls it: "The coach". Old: read `ServiceFailure.name`.
	var called: String:
		get:
			return raw["called"]

	## The same.
	var name: String:
		get:
			return raw["name"]

	## Why it does not work. Old: read `ServiceFailure.text`.
	var why: String:
		get:
			return raw["why"]

	## It in a sentence: "The coach is unavailable: its chat did not start."
	var text: String:
		get:
			return raw["text"]


## Where a ride stands with one service.
class ServiceRow:
	extends Read

	## Which. A word of `ServiceId`.
	var service: String:
		get:
			return raw["service"]

	## Its name on the screen.
	var name: String:
		get:
			return raw["name"]

	## How it stands, in a word. A word of `RowStatus`.
	var status: String:
		get:
			return raw["status"]

	## That in words: "Sent".
	var state_text: String:
		get:
			return raw["state_text"]

	## What can be done about it; none with nothing to do, or with a page to open. May be null.
	var offer: Offer:
		get:
			var value: Variant = raw["offer"]
			return Offer.new(value) if value is Dictionary else null

	## The words of the link to a page; none if there is none. A text, or null.
	var link_text: Variant:
		get:
			return raw["link_text"]

	## The page to open in the rider's browser. A text, or null.
	var link_url: Variant:
		get:
			return raw["link_url"]


## A setting as the screen shows it.
class SettingItem:
	extends Read

	## What commands name it by.
	var key: String:
		get:
			return raw["key"]

	## The group it stands in on the screen.
	var group: String:
		get:
			return raw["group"]

	## The heading it stands under: "Riding". Several groups may share one.
	var section: String:
		get:
			return raw["section"]

	## Its name on the screen.
	var label: String:
		get:
			return raw["label"]

	## What it does, in a sentence or two; empty if there is nothing to add to its label.
	var help: String:
		get:
			return raw["help"]

	## What values it takes. One of "toggle", {"integer": ...}, {"number": ...}, {"choice": ...},
	## "text", "folder". Old: read `SettingItem.form_kind, SettingItem.options, SettingItem.min,
	## SettingItem.max, SettingItem.unit`.
	var form: Variant:
		get:
			return raw["form"]

	## The value until it is set. Anything.
	var default: Variant:
		get:
			return raw["default"]

	## Its value. Anything.
	var value: Variant:
		get:
			return raw["value"]

	## Whether that was chosen, or is only the default.
	var is_set: bool:
		get:
			return raw["is_set"]

	## What values it takes, in a word: which of the fields below matter. A word of `FormKind`.
	var form_kind: String:
		get:
			return raw["form_kind"]

	## The values of a choice, each to be pressed; empty for any other.
	var options: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["options"]:
				all.append(Offer.new(one))
			return all

	## The lowest value of a number. A float, or null.
	var min: Variant:
		get:
			return raw["min"]

	## The highest value of a number. A float, or null.
	var max: Variant:
		get:
			return raw["max"]

	## The unit of a number; empty if it has none.
	var unit: String:
		get:
			return raw["unit"]

	## Its value in words: "Sonnet", "5 min", "On".
	var value_text: String:
		get:
			return raw["value_text"]

	## Why it has no effect yet; none if it has. A text, or null.
	var unavailable_text: Variant:
		get:
			return raw["unavailable_text"]

	## What to ask before it is turned on. A text, or null.
	var confirm_text: Variant:
		get:
			return raw["confirm_text"]

	## Why it has no effect yet, in words; none if it has. A text, or null. Old: read
	## `SettingItem.unavailable_text`.
	var unavailable: Variant:
		get:
			return raw["unavailable"]

	## What to ask before it is turned on: how many sessions go to intervals.icu at once. A text, or
	## null. Old: read `SettingItem.confirm_text`.
	var confirm: Variant:
		get:
			return raw["confirm"]


## Every setting with its value.
class SettingsState:
	extends Read

	## In the order of the settings screen.
	var items: Array[SettingItem]:
		get:
			var all: Array[SettingItem] = []
			for one: Dictionary in raw["items"]:
				all.append(SettingItem.new(one))
			return all


## The shape of the workout, drawn large.
class Shape:
	extends Read

	## A block for each step as it is ridden.
	var blocks: Array[ShapeBlock]:
		get:
			var all: Array[ShapeBlock] = []
			for one: Dictionary in raw["blocks"]:
				all.append(ShapeBlock.new(one))
			return all

	## The repeats.
	var brackets: Array[Bracket]:
		get:
			var all: Array[Bracket] = []
			for one: Dictionary in raw["brackets"]:
				all.append(Bracket.new(one))
			return all

	## Marks of the time axis.
	var ticks: Array[Tick]:
		get:
			var all: Array[Tick] = []
			for one: Dictionary in raw["ticks"]:
				all.append(Tick.new(one))
			return all

	## Where FTP stands, as a share of the plot's height.
	var ftp_height: float:
		get:
			return raw["ftp_height"]

	## Where a step of no length is.
	var marks: Array[Mark]:
		get:
			var all: Array[Mark] = []
			for one: Dictionary in raw["marks"]:
				all.append(Mark.new(one))
			return all


## A step of the shape. Positions and heights are shares of the plot: its width is the time
## axis.
class ShapeBlock:
	extends Read

	## Which step it is.
	var id: int:
		get:
			return int(raw["id"])

	## How it is drawn.
	var block: Block:
		get:
			return Block.new(raw["block"])

	## It is the chosen step, or in the chosen repeat.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]

	## Its step is ridden for the first time.
	var is_first: bool:
		get:
			return raw["is_first"]

	## It rises or falls: the two ends of its top are pulled apart.
	var is_ramp: bool:
		get:
			return raw["is_ramp"]


## The route that is chosen, with the world it goes through.
class ShownRoute:
	extends Read

	## The world; none for the plain screen. A text, or null.
	var world_id: Variant:
		get:
			return raw["world_id"]

	## The route, within its world.
	var route_id: String:
		get:
			return raw["route_id"]

	## Its title: the name of the world, or of the route without one.
	var title: String:
		get:
			return raw["title"]

	## It in a line: "A high pass at first light: eight hairpins to the col".
	var about_text: String:
		get:
			return raw["about_text"]

	## The path of the world's picture; none without one. A text, or null.
	var picture_path: Variant:
		get:
			return raw["picture_path"]

	## What to draw of it; none for the flat road, and for a file that cannot be read. May be null.
	var preview: RoutePreview:
		get:
			var value: Variant = raw["preview"]
			return RoutePreview.new(value) if value is Dictionary else null

	## Why it cannot be shown, if so. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## The week that is shown, with its days.
class ShownWeek:
	extends Read

	## Which, from 1.
	var week: int:
		get:
			return int(raw["week"])

	## The week, with its days if it has dates: "Week 3 · 21 Dec to 27 Dec", "Week 6".
	var heading_text: String:
		get:
			return raw["heading_text"]

	## What is planned in it and, once ridden in, what was done: "2 h 20 of 7 h 20 · load 123", "7 h
	## 20 · load 308". None for a week without a length. A text, or null.
	var totals_text: Variant:
		get:
			return raw["totals_text"]

	## Its phase and what that is for: "Restart: Back to riding." A text, or null.
	var about_text: Variant:
		get:
			return raw["about_text"]

	## Its seven days, Monday first.
	var days: Array[PlanWeekDay]:
		get:
			var all: Array[PlanWeekDay] = []
			for one: Dictionary in raw["days"]:
				all.append(PlanWeekDay.new(one))
			return all


## A slice of the profile, from one height to another.
class Slice:
	extends Read

	## Height at its start, 0 at the lowest place of the course and 1 at the highest.
	var from: float:
		get:
			return raw["from"]

	## Height at its end.
	var to: float:
		get:
			return raw["to"]

	## How steep it is. A word of `Steepness`.
	var steepness: String:
		get:
			return raw["steepness"]


## A length of time: the number, and the text to show for it.
class Span:
	extends Read

	## In seconds.
	var s: float:
		get:
			return raw["s"]

	## As it is shown: "1:10:12" for what was ridden, "1 h 10" for what is planned.
	var text: String:
		get:
			return raw["text"]


## One entry of the status bar.
class StatusItem:
	extends Read

	## What for. A word of `DeviceRole`.
	var role: String:
		get:
			return raw["role"]

	## That in words: "Heart rate".
	var role_text: String:
		get:
			return raw["role_text"]

	## The whole entry in words: "Heart rate · Polar H10, not seen yet".
	var text: String:
		get:
			return raw["text"]

	## The device that fills the role; none if there is none. A text, or null.
	var device: Variant:
		get:
			return raw["device"]

	## How that is connected. A word of `Connection`, or null.
	var connection: Variant:
		get:
			return raw["connection"]

	## That in words. A text, or null.
	var connection_text: Variant:
		get:
			return raw["connection_text"]


## The fields of a step.
class StepFields:
	extends Read

	## The whole minutes of its length.
	var minutes: Number:
		get:
			return Number.new(raw["minutes"])

	## The seconds beside them.
	var seconds: Number:
		get:
			return Number.new(raw["seconds"])

	## What is wrong with the length. A text, or null.
	var length_problem_text: Variant:
		get:
			return raw["length_problem_text"]

	## The kinds of target, one chosen.
	var kinds: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["kinds"]:
				all.append(Offer.new(one))
			return all

	## The kind chosen. A word of `TargetKind`.
	var kind: String:
		get:
			return raw["kind"]

	## The target's values: one, two, or none.
	var values: Array[Number]:
		get:
			var all: Array[Number] = []
			for one: Dictionary in raw["values"]:
				all.append(Number.new(one))
			return all

	## The units, one chosen; none for a free ride.
	var units: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["units"]:
				all.append(Offer.new(one))
			return all

	## What it amounts to in the other unit, with the FTP. A text, or null.
	var other_text: Variant:
		get:
			return raw["other_text"]

	## What is wrong with the target. A text, or null.
	var target_problem_text: Variant:
		get:
			return raw["target_problem_text"]

	## The lower and upper cadence; empty if none is asked for.
	var cadence: Array[Number]:
		get:
			var all: Array[Number] = []
			for one: Dictionary in raw["cadence"]:
				all.append(Number.new(one))
			return all

	## Gives it a cadence, or takes it away.
	var cadence_offer: Offer:
		get:
			return Offer.new(raw["cadence_offer"])

	## What is wrong with the cadence. A text, or null.
	var cadence_problem_text: Variant:
		get:
			return raw["cadence_problem_text"]

	## What the rider reads while riding it.
	var cue: String:
		get:
			return raw["cue"]

	## What is wrong with the cue. A text, or null.
	var cue_problem_text: Variant:
		get:
			return raw["cue_problem_text"]


## A line of the list of steps: "3 × 12 min", "Sweet spot", "167–175 W".
class StepLine:
	extends Read

	## How long, and how often.
	var length: String:
		get:
			return raw["length"]

	## What to do, in the workout's words; may be empty.
	var cue: String:
		get:
			return raw["cue"]

	## The power asked for.
	var target: String:
		get:
			return raw["target"]

	## The cadence suggested, if any. A text, or null.
	var cadence: Variant:
		get:
			return raw["cadence"]


## Something of the store with what is needed to change it.
class Stored:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its revision, for whoever wants to change what he has seen.
	var revision: int:
		get:
			return int(raw["revision"])

	## Who made it. A word of `Source`.
	var source: String:
		get:
			return raw["source"]

	## Its content.
	var data: CourseInfo:
		get:
			return CourseInfo.new(raw["data"])


## What there is to upload, and to paste.
class StravaPost:
	extends Read

	## Which ride.
	var ride_id: String:
		get:
			return raw["ride_id"]

	## The title: "The Hairpins · Sweet spot 3 × 12".
	var title: String:
		get:
			return raw["title"]

	## The description, in a few lines.
	var description: String:
		get:
			return raw["description"]

	## The path of the file.
	var file_path: String:
		get:
			return raw["file_path"]

	## Its name.
	var file_name: String:
		get:
			return raw["file_name"]

	## The path of its folder.
	var folder_path: String:
		get:
			return raw["folder_path"]

	## The page to upload it on, to open in the browser.
	var upload_url: String:
		get:
			return raw["upload_url"]

	## What to know before, each in a sentence or two.
	var notes: Array:
		get:
			return raw["notes"]

	## The road as he rode it, every lap one after the other, in the shape routes have everywhere.
	## It is what is in the file: its map is empty if that has no positions. None without a road.
	## May be null.
	var preview: RoutePreview:
		get:
			var value: Variant = raw["preview"]
			return RoutePreview.new(value) if value is Dictionary else null

	## What he says of it afterwards: it is there, or it is not. One of them holds.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The ride that is made ready for Strava.
class StravaPostState:
	extends Read

	## It; none if none is. May be null.
	var post: StravaPost:
		get:
			var value: Variant = raw["post"]
			return StravaPost.new(value) if value is Dictionary else null


## The link to Strava, for Settings.
class StravaState:
	extends Read

	## How it stands. A word of `LinkState`.
	var link: String:
		get:
			return raw["link"]

	## That in words: "Linked".
	var link_text: String:
		get:
			return raw["link_text"]

	## What is in the way, in a sentence or two; none if nothing is. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## While signing in: the page to open in the rider's browser. A text, or null.
	var sign_in_url: Variant:
		get:
			return raw["sign_in_url"]

	## What the link would do, in a line; none unless not linked. A text, or null.
	var intro: Variant:
		get:
			return raw["intro"]

	## While signing in: the words for opening `sign_in_url` once more. A text, or null.
	var open_again: Variant:
		get:
			return raw["open_again"]

	## The heading of how to set it up; none unless not linked, as for the three below. A text, or
	## null.
	var help_title: Variant:
		get:
			return raw["help_title"]

	## The steps, in order; empty unless not linked.
	var help_steps: Array:
		get:
			return raw["help_steps"]

	## What else to know. A text, or null.
	var help_note: Variant:
		get:
			return raw["help_note"]

	## The words for opening `application_url`. A text, or null.
	var application_text: Variant:
		get:
			return raw["application_text"]

	## Where the two codes are found, to open in the browser; none once linked. A text, or null.
	var application_url: Variant:
		get:
			return raw["application_url"]

	## Where it is decided who sees a ride, in a line; none unless linked. A text, or null.
	var visibility_note: Variant:
		get:
			return raw["visibility_note"]

	## What can be done. To link, the two codes are asked for: `link_strava`.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A day of the strip.
class StripDay:
	extends Read

	## What stands over it: "Mon 21", today's "Fri 25 · Today" where a plan leads.
	var label: String:
		get:
			return raw["label"]

	## What stands over its pop-up: "Friday 25 December".
	var heading_text: String:
		get:
			return raw["heading_text"]

	## Whether it is today.
	var is_today: bool:
		get:
			return raw["is_today"]

	## The name of what is on it; none for an empty day. A text, or null.
	var title_text: Variant:
		get:
			return raw["title_text"]

	## Its length and load: "1 h 05 · load 66", "1 h 10 · est. 72"; of a session that was skipped or
	## missed its length alone, beside `Self::status_text`. A text, or null.
	var facts_text: Variant:
		get:
			return raw["facts_text"]

	## What the calendar says of a session that was not ridden when it should: "Skipped", "Missed",
	## "1 skipped". A text, or null.
	var status_text: Variant:
		get:
			return raw["status_text"]

	## The day as the calendar has it: what a click on it opens.
	var calendar_day: Day:
		get:
			return Day.new(raw["calendar_day"])

	## What the pop-up of a day of several says of each of `Day::cards`, in their order.
	var entries: Array[StripEntry]:
		get:
			var all: Array[StripEntry] = []
			for one: Dictionary in raw["entries"]:
				all.append(StripEntry.new(one))
			return all


## One of a day of several, in its pop-up.
class StripEntry:
	extends Read

	## Its length and load, and where it stands unless it is planned and to come; without the day,
	## which stands over the pop-up: "1 h 00 · estimated load 60".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## The plan it is of, if more than one plan is followed. A text, or null.
	var plan_name: Variant:
		get:
			return raw["plan_name"]

	## For a ride: chooses the same again; none if it cannot be ridden again. May be null.
	var again: Offer:
		get:
			var value: Variant = raw["again"]
			return Offer.new(value) if value is Dictionary else null


## Something that is not the same at intervals.icu and here.
class SyncDifference:
	extends Read

	## What commands name it by.
	var id: String:
		get:
			return raw["id"]

	## What is asked, as far as an answer to it goes: of its kind and of what is there. An answer
	## gives it back, and counts only for the question that has the same.
	var mark: String:
		get:
			return raw["mark"]

	## What it is about. A word of `DifferenceKind`.
	var kind: String:
		get:
			return raw["kind"]

	## What differs, by its name: "Endurance", "4 sessions", "FTP".
	var name: String:
		get:
			return raw["name"]

	## Its day or days, if it has one: "Fri 25 Dec", "Sun 20 Dec, 09:00". A text, or null.
	var day_text: Variant:
		get:
			return raw["day_text"]

	## What happened, in a few words: "moved there".
	var what_text: String:
		get:
			return raw["what_text"]

	## How it is here, and the choice that keeps that.
	var here: DifferenceSide:
		get:
			return DifferenceSide.new(raw["here"])

	## How it is at intervals.icu, and the choice that keeps that.
	var there: DifferenceSide:
		get:
			return DifferenceSide.new(raw["there"])

	## The planned session of the calendar it is of, if it is of one that is there. An identifier,
	## or null.
	var session: Variant:
		get:
			return raw["session"]

	## What to say of that session where it is looked at. A text, or null.
	var session_text: Variant:
		get:
			return raw["session_text"]

	## Why what was chosen of it is not chosen any more, or was not done; none otherwise. A text, or
	## null.
	var note_text: Variant:
		get:
			return raw["note_text"]


## The connection to intervals.icu.
class SyncOverview:
	extends Read

	## The account. A word of `AccountState`.
	var account: String:
		get:
			return raw["account"]

	## How that stands, in words: "Connected · in sync". While differences wait, which
	## `differences_text` tells, only "Connected", and how many were refused if any.
	var account_text: String:
		get:
			return raw["account_text"]

	## How many differences there are, in words: "3 differences with intervals.icu". None if there
	## are none. A text, or null.
	var differences_text: Variant:
		get:
			return raw["differences_text"]

	## Something is being sent now.
	var is_busy: bool:
		get:
			return raw["is_busy"]

	## How many things wait to be sent.
	var waiting: int:
		get:
			return int(raw["waiting"])

	## How many it has refused, of those that have no row among the differences, and of those whose
	## replacement it refused, which have one.
	var refused: int:
		get:
			return int(raw["refused"])

	## Why what waits has not been sent; none if it was not tried, or nothing waits. A text, or
	## null. Old: read `SyncOverview.problem_text`.
	var problem: Variant:
		get:
			return raw["problem"]

	## The same. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]

	## All of it in a few words, for the status bar: "in sync", or "7 to settle" while differences
	## wait.
	var state_text: String:
		get:
			return raw["state_text"]

	## When something was sent last. An int, or null.
	var last_sent_unix_ms: Variant:
		get:
			var value: Variant = raw["last_sent_unix_ms"]
			return null if value == null else int(value)

	## That in words: "today 18:42". A text, or null.
	var last_sent_text: Variant:
		get:
			return raw["last_sent_text"]

	## When it was looked last what is different there, in words. A text, or null.
	var compared_text: Variant:
		get:
			return raw["compared_text"]

	## Why that could not be looked at; none if it could, or was not tried. A text, or null.
	var compare_problem_text: Variant:
		get:
			return raw["compare_problem_text"]

	## How many planned sessions would be sent at once if the calendar were mirrored now; none if it
	## is, or without an account. An int, or null.
	var would_mirror: Variant:
		get:
			var value: Variant = raw["would_mirror"]
			return null if value == null else int(value)

	## To be asked as soon as an account is connected, and until it is answered: whether the
	## calendar goes there. The answer is the setting `sync.calendar`. May be null.
	var question: MirrorQuestion:
		get:
			var value: Variant = raw["question"]
			return MirrorQuestion.new(value) if value is Dictionary else null

	## When something was sent last. An int, or null.
	var last_sync_unix_ms: Variant:
		get:
			var value: Variant = raw["last_sync_unix_ms"]
			return null if value == null else int(value)

	## That in words: "today 18:42". A text, or null. Old: read `SyncOverview.last_sent_text`.
	var last_sync: Variant:
		get:
			return raw["last_sync"]

	## All of it in a few words, for the status bar: "in sync". Old: read `SyncOverview.state_text`.
	var status: String:
		get:
			return raw["status"]

	## What is different there and waits for the rider, and what can be done about each. Nothing of
	## it changes anything by itself.
	var differences: Array[SyncDifference]:
		get:
			var all: Array[SyncDifference] = []
			for one: Dictionary in raw["differences"]:
				all.append(SyncDifference.new(one))
			return all

	## Reads the rider's figures there once and proposes those that differ; none without an account.
	## May be null.
	var take_profile: Offer:
		get:
			var value: Variant = raw["take_profile"]
			return Offer.new(value) if value is Dictionary else null

	## What is there that cannot be read, and so cannot be answered; none if nothing is. A text, or
	## null.
	var held_back_text: Variant:
		get:
			return raw["held_back_text"]

	## How many it has refused, as a sentence; none if none. A text, or null.
	var refused_text: Variant:
		get:
			return raw["refused_text"]

	## What settling would do, and the button that does it.
	var foot: DifferencesFoot:
		get:
			return DifferencesFoot.new(raw["foot"])

	## What to say of a difference that was shown and is gone without his answer.
	var gone_text: String:
		get:
			return raw["gone_text"]

	## When that was looked at last. An int, or null.
	var compared_unix_ms: Variant:
		get:
			var value: Variant = raw["compared_unix_ms"]
			return null if value == null else int(value)

	## Why it could not be looked at; none if it could, or was not tried. A text, or null. Old: read
	## `SyncOverview.compare_problem_text`.
	var compare_problem: Variant:
		get:
			return raw["compare_problem"]


## Why something has not been done on a platform: the kind of failure, which the app words for
## the rider, and beside it what was said of it.
class SyncProblem:
	extends Read

	## Which. A word of `ProblemKind`.
	var kind: String:
		get:
			return raw["kind"]

	## The service's own words, or for a developer what lies under the kind.
	var said: Variant:
		get:
			return raw.get("said")

	## It was given up after this many attempts. An int, or null.
	var attempts: Variant:
		get:
			return raw.get("attempts")


## The app on this computer.
class SystemState:
	extends Read

	## The directory with everything the app keeps. Old: read `SystemState.data_directory_path`.
	var data_directory: String:
		get:
			return raw["data_directory"]

	## The same.
	var data_directory_path: String:
		get:
			return raw["data_directory_path"]

	## The size of what is in it, in bytes; none until it was looked at. An int, or null.
	var data_size_bytes: Variant:
		get:
			var value: Variant = raw["data_size_bytes"]
			return null if value == null else int(value)

	## That as text: "48 MB". A text, or null. Old: read `SystemState.data_size_text`.
	var data_size: Variant:
		get:
			return raw["data_size"]

	## The same. A text, or null.
	var data_size_text: Variant:
		get:
			return raw["data_size_text"]

	## When the latest copy of the database was made; none if there is none. An int, or null. Old:
	## read `SystemState.backed_up_unix_ms`.
	var backed_up_at_unix_ms: Variant:
		get:
			var value: Variant = raw["backed_up_at_unix_ms"]
			return null if value == null else int(value)

	## The same. An int, or null.
	var backed_up_unix_ms: Variant:
		get:
			var value: Variant = raw["backed_up_unix_ms"]
			return null if value == null else int(value)

	## How it stands with the copies, in a sentence.
	var backup_text: String:
		get:
			return raw["backup_text"]

	## Whether the coach can be reached. One of "unknown", "not_installed", "not_signed_in",
	## "ready", {"failed": ...}. Old: read `SystemState.coach_state`.
	var coach: Variant:
		get:
			return raw["coach"]

	## What is wrong with that, in the sentence the rider reads; none if nothing is, or nobody has
	## looked. A text, or null.
	var coach_text: Variant:
		get:
			return raw["coach_text"]

	## How the coach stands, in a sentence, whether anything is wrong or not. Old: read
	## `SystemState.coach_state_text`.
	var coach_status: String:
		get:
			return raw["coach_status"]

	## Whether the coach can be reached, in a word. A word of `CoachState`.
	var coach_state: String:
		get:
			return raw["coach_state"]

	## That in a sentence, whether anything is wrong or not.
	var coach_state_text: String:
		get:
			return raw["coach_state_text"]

	## Something is wrong with it that the rider should know.
	var coach_is_trouble: bool:
		get:
			return raw["coach_is_trouble"]

	## The parts of the app that do not work, and why. Empty: all do. Old: read
	## `SystemState.services_down`.
	var unavailable: Array[ServiceFailure]:
		get:
			var all: Array[ServiceFailure] = []
			for one: Dictionary in raw["unavailable"]:
				all.append(ServiceFailure.new(one))
			return all

	## The same.
	var services_down: Array[ServiceFailure]:
		get:
			var all: Array[ServiceFailure] = []
			for one: Dictionary in raw["services_down"]:
				all.append(ServiceFailure.new(one))
			return all

	## The size of the interface.
	var zoom_percent: int:
		get:
			return int(raw["zoom_percent"])

	## The colours of the interface: "system", "dark" or "light".
	var theme: String:
		get:
			return raw["theme"]


## A target now and after a change of the FTP.
class TargetExample:
	extends Read

	## What kind of riding: "Sweet spot, 90 %".
	var name: String:
		get:
			return raw["name"]

	## In watts now.
	var now_w: int:
		get:
			return int(raw["now_w"])

	## That in words: "171 W".
	var now_text: String:
		get:
			return raw["now_text"]

	## In watts with the new FTP.
	var then_w: int:
		get:
			return int(raw["then_w"])

	## That in words.
	var then_text: String:
		get:
			return raw["then_text"]


## A test to choose, with what it looks like.
class TestCard:
	extends Read

	## Which. A word of `FtpProtocol`.
	var protocol: String:
		get:
			return raw["protocol"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## How long it takes at most: "35 min".
	var duration_text: String:
		get:
			return raw["duration_text"]

	## Its workout as it would be ridden, drawn and in words.
	var workout: WorkoutPreview:
		get:
			return WorkoutPreview.new(raw["workout"])

	## Takes it. What it is like is its `about_text`, and why it cannot be ridden its
	## `refused_text`.
	var offer: Offer:
		get:
			return Offer.new(raw["offer"])


## A test as it is put to the rider.
class TestOffer:
	extends Read

	## Which. A word of `FtpProtocol`.
	var protocol: String:
		get:
			return raw["protocol"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it is like, and how the result is found.
	var description: String:
		get:
			return raw["description"]

	## How long it takes at most.
	var duration: Span:
		get:
			return Span.new(raw["duration"])

	## Why it cannot be ridden, in words; none if it can. A text, or null. Old: read
	## `TestOffer.offers`.
	var unavailable: Variant:
		get:
			return raw["unavailable"]

	## What can be done with it: ride it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## The page of the FTP tests.
class TestPage:
	extends Read

	## Where the rider stands: "Planned for Thu 31 Dec · FTP 190 W, set on Mon 7 Dec 2026".
	var head_text: String:
		get:
			return raw["head_text"]

	## The tests to choose from.
	var tests: Array[TestCard]:
		get:
			var all: Array[TestCard] = []
			for one: Dictionary in raw["tests"]:
				all.append(TestCard.new(one))
			return all

	## Those that were ridden, the latest first, each with the offer that opens its ride.
	var past_tests: Array[PastTest]:
		get:
			var all: Array[PastTest] = []
			for one: Dictionary in raw["past_tests"]:
				all.append(PastTest.new(one))
			return all


## The part of a ride that a test counts, to be marked on its chart.
class TestStretch:
	extends Read

	## When it began, in ride time.
	var start_s: float:
		get:
			return raw["start_s"]

	## How long it is.
	var length_s: float:
		get:
			return raw["length_s"]

	## Where it begins along the chart, 0 to 1.
	var from: float:
		get:
			return raw["from"]

	## Where it ends.
	var to: float:
		get:
			return raw["to"]

	## What it is: "Best 20 minutes · 200 W".
	var text: String:
		get:
			return raw["text"]


## A mark of the time axis.
class Tick:
	extends Read

	## Where, as a share of the axis.
	var place: float:
		get:
			return raw["place"]

	## "20", at the ends "0 min".
	var text: String:
		get:
			return raw["text"]


## Where on Earth a route is, to be drawn over a map. All in degrees.
class Track:
	extends Read

	## Latitude and longitude along it, from its start to its end.
	var points: Array:
		get:
			return raw["points"]

	## Its southernmost latitude.
	var south: float:
		get:
			return raw["south"]

	## Its westernmost longitude.
	var west: float:
		get:
			return raw["west"]

	## Its northernmost latitude.
	var north: float:
		get:
			return raw["north"]

	## Its easternmost longitude.
	var east: float:
		get:
			return raw["east"]


## A ride that was interrupted.
class UnfinishedRide:
	extends Read

	## What commands name it by.
	var id: String:
		get:
			return raw["id"]

	## When it was, in words: "Fri 25 Dec 2026, 17:31 to 18:41".
	var when_text: String:
		get:
			return raw["when_text"]

	## How far along the strip the ride had come, 0 to 1.
	var strip_position: float:
		get:
			return raw["strip_position"]

	## Its directory, by which commands name it. Old: read `UnfinishedRide.id`.
	var directory: String:
		get:
			return raw["directory"]

	## Its name.
	var title: String:
		get:
			return raw["title"]

	## When it began, where the rider was. A time where the rider was, "2026-12-25T17:31:00".
	var started_at: String:
		get:
			return raw["started_at"]

	## When the recording stops. A time where the rider was, "2026-12-25T17:31:00".
	var interrupted_at: String:
		get:
			return raw["interrupted_at"]

	## That in words: "Fri 25 Dec, 17:31 to 18:12". Old: read `UnfinishedRide.when_text`.
	var when: String:
		get:
			return raw["when"]

	## Time ridden.
	var ridden: Span:
		get:
			return Span.new(raw["ridden"])

	## Length of its workout, if it has one. May be null.
	var planned: Span:
		get:
			var value: Variant = raw["planned"]
			return Span.new(value) if value is Dictionary else null

	## Distance in metres. A float, or null.
	var distance_m: Variant:
		get:
			return raw["distance_m"]

	## That in words: "9.4 km". A text, or null.
	var distance_text: Variant:
		get:
			return raw["distance_text"]

	## Average power in watts. A float, or null.
	var average_power_w: Variant:
		get:
			return raw["average_power_w"]

	## That in words: "171 W". A text, or null.
	var average_power_text: Variant:
		get:
			return raw["average_power_text"]

	## What stands beside the time ridden: "of 1 h 05". None without a workout. A text, or null.
	var planned_text: Variant:
		get:
			return raw["planned_text"]

	## How many efforts of the workout were completed.
	var efforts_done: int:
		get:
			return int(raw["efforts_done"])

	## How many it has.
	var efforts_planned: int:
		get:
			return int(raw["efforts_planned"])

	## The strip of the workout; empty without one.
	var strip: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["strip"]:
				all.append(Block.new(one))
			return all

	## How far along the strip the ride had come, 0 to 1.
	var reached: float:
		get:
			return raw["reached"]

	## The efforts in words: "2 of 3, the third not started". None without any. A text, or null.
	var efforts_text: Variant:
		get:
			return raw["efforts_text"]

	## Why it cannot be carried on; none if it can. A text, or null. Old: read `Offer.refused_text`.
	var cannot_carry_on: Variant:
		get:
			return raw["cannot_carry_on"]

	## What carrying it on means; none if it cannot be. May be null.
	var carrying_on: CarryingOn:
		get:
			var value: Variant = raw["carrying_on"]
			return CarryingOn.new(value) if value is Dictionary else null

	## What to ask before it is discarded: "Discard 41 minutes of riding? This cannot be undone."
	## Old: read `Offer.confirm_text`.
	var discard_question: String:
		get:
			return raw["discard_question"]

	## What can be done with it: carry on from one place or another, save it, discard it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## An effort that was not planned.
class UnplannedEffort:
	extends Read

	## "Sprint" up to a minute, else "Effort", counted if there are several.
	var name: String:
		get:
			return raw["name"]

	## When it began, in ride time.
	var start_s: float:
		get:
			return raw["start_s"]

	## How long it was.
	var ridden: Span:
		get:
			return Span.new(raw["ridden"])

	## What the workout asked for meanwhile, on average.
	var target_w: float:
		get:
			return raw["target_w"]

	## Average power.
	var average_power_w: float:
		get:
			return raw["average_power_w"]

	## Highest power of a second.
	var max_power_w: float:
		get:
			return raw["max_power_w"]

	## Highest heart rate, up to half a minute after it: the heart follows late. A float, or null.
	var max_heart_rate: Variant:
		get:
			return raw["max_heart_rate"]

	## Average cadence. A float, or null.
	var average_cadence: Variant:
		get:
			return raw["average_cadence"]

	## Its name and its length: "Sprint · 0:14".
	var head_text: String:
		get:
			return raw["head_text"]

	## Its average power in words: "320 W".
	var average_power_text: String:
		get:
			return raw["average_power_text"]

	## Its highest power: "max 410 W".
	var max_power_text: String:
		get:
			return raw["max_power_text"]

	## What was asked meanwhile, and the highest heart rate: "asked: 95 W · 171 bpm".
	var facts_text: String:
		get:
			return raw["facts_text"]


## A use of a device to choose.
class UseItem:
	extends Read

	## What the command takes. A word of `DeviceUse`.
	var used_as: String:
		get:
			return raw["used_as"]

	## What is shown. Old: read `DeviceCard.use_offers`.
	var label: String:
		get:
			return raw["label"]


## A week, from Monday to Sunday.
class Week:
	extends Read

	## Its Monday. A day, "2026-12-25". Old: read `Week.monday_date`.
	var monday: String:
		get:
			return raw["monday"]

	## The same. A day, "2026-12-25".
	var monday_date: String:
		get:
			return raw["monday_date"]

	## Its days.
	var days: Array[Day]:
		get:
			var all: Array[Day] = []
			for one: Dictionary in raw["days"]:
				all.append(Day.new(one))
			return all

	## What it adds up to.
	var totals: WeekTotals:
		get:
			return WeekTotals.new(raw["totals"])


## The week of today.
class WeekStrip:
	extends Read

	## What it adds up to: "2 h 20 of 6 h 00 planned · load 123 of 373"; none without anything. A
	## text, or null.
	var totals_text: Variant:
		get:
			return raw["totals_text"]

	## Its days, from Monday.
	var days: Array[StripDay]:
		get:
			var all: Array[StripDay] = []
			for one: Dictionary in raw["days"]:
				all.append(StripDay.new(one))
			return all


## What a week adds up to.
class WeekTotals:
	extends Read

	## Time ridden.
	var done_time: Span:
		get:
			return Span.new(raw["done_time"])

	## Load of the rides.
	var done_load: float:
		get:
			return raw["done_load"]

	## That in words: "212".
	var done_load_text: String:
		get:
			return raw["done_load_text"]

	## Distance ridden, in metres.
	var done_distance_m: float:
		get:
			return raw["done_distance_m"]

	## That in words: "87 km".
	var done_distance_text: String:
		get:
			return raw["done_distance_text"]

	## Time planned at first, of all sessions but those skipped.
	var planned_time: Span:
		get:
			return Span.new(raw["planned_time"])

	## Load of those sessions, as far as their workouts tell it.
	var planned_load: float:
		get:
			return raw["planned_load"]

	## That in words.
	var planned_load_text: String:
		get:
			return raw["planned_load_text"]

	## Estimated load of the sessions of today and later that are not ridden.
	var to_come_load: float:
		get:
			return raw["to_come_load"]

	## The week's load, ridden and still planned: "Load 222", "Load 123 of 373". None for a week
	## without any. A text, or null.
	var load_text: Variant:
		get:
			return raw["load_text"]

	## The bar under it; none for a week without any. May be null.
	var load_bar: LoadBar:
		get:
			var value: Variant = raw["load_bar"]
			return LoadBar.new(value) if value is Dictionary else null

	## What stands first beside the week: the time ridden, or before that the time planned. None for
	## a week with neither. A text, or null.
	var headline_text: Variant:
		get:
			return raw["headline_text"]

	## What stands under it, a line each: "87 km"; in the week of today how much was planned instead
	## of the distance: "of 6 h 00 planned".
	var detail_texts: Array:
		get:
			return raw["detail_texts"]


## A workout of the library as a card.
class WorkoutCard:
	extends Read

	## Which.
	var id: String:
		get:
			return raw["id"]

	## Its revision, for whoever wants to change what he has seen.
	var revision: int:
		get:
			return int(raw["revision"])

	## Its short name, such as "SS1". A text, or null.
	var code: Variant:
		get:
			return raw["code"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## What it is for.
	var description: String:
		get:
			return raw["description"]

	## Words to find it by.
	var tags: Array:
		get:
			return raw["tags"]

	## Where it came from: made by hand, by the coach, from a file. A word of `Source`.
	var source: String:
		get:
			return raw["source"]

	## The plan it belongs to, with its name. May be null.
	var plan: PlanName:
		get:
			var value: Variant = raw["plan"]
			return PlanName.new(value) if value is Dictionary else null

	## The group it is listed in. A word of `WorkoutGroup`.
	var group: String:
		get:
			return raw["group"]

	## The heading of that group: "Your own", "Starter workouts" or the plan's name.
	var group_text: String:
		get:
			return raw["group_text"]

	## What it amounts to at the rider's FTP of today.
	var preview: WorkoutPreview:
		get:
			return WorkoutPreview.new(raw["preview"])

	## What can be done with it.
	var offers: Array[Offer]:
		get:
			var all: Array[Offer] = []
			for one: Dictionary in raw["offers"]:
				all.append(Offer.new(one))
			return all


## A workout that changes, as it is shown elsewhere: with its strip and its steps.
class WorkoutChange:
	extends Read

	## As it is; none if there is none. May be null.
	var before: WorkoutPreview:
		get:
			var value: Variant = raw["before"]
			return WorkoutPreview.new(value) if value is Dictionary else null

	## As it would be; none if there would be none. May be null.
	var after: WorkoutPreview:
		get:
			var value: Variant = raw["after"]
			return WorkoutPreview.new(value) if value is Dictionary else null


## The draft that is open.
class WorkoutEditorState:
	extends Read

	## It; none if none is. May be null.
	var editor: EditorView:
		get:
			var value: Variant = raw["editor"]
			return EditorView.new(value) if value is Dictionary else null


## A workout as it is shown.
class WorkoutPreview:
	extends Read

	## How long it takes.
	var duration: Span:
		get:
			return Span.new(raw["duration"])

	## The load to expect: that of its targets, without its free-ride steps. None if it depends on
	## an FTP that is not known. A float, or null.
	var load: Variant:
		get:
			return raw["load"]

	## Time its targets spend in each power zone.
	var power_zones: Array[ZoneTime]:
		get:
			var all: Array[ZoneTime] = []
			for one: Dictionary in raw["power_zones"]:
				all.append(ZoneTime.new(one))
			return all

	## The strip.
	var blocks: Array[Block]:
		get:
			var all: Array[Block] = []
			for one: Dictionary in raw["blocks"]:
				all.append(Block.new(one))
			return all

	## The steps in words.
	var lines: Array[StepLine]:
		get:
			var all: Array[StepLine] = []
			for one: Dictionary in raw["lines"]:
				all.append(StepLine.new(one))
			return all

	## Its length and its load in a line: "1 h 10 · estimated load 72".
	var facts_text: String:
		get:
			return raw["facts_text"]

	## What it is about in a sentence: "3 × 12 min at 167–175 W with 5 min easy between". Empty if
	## it has no steps.
	var sentence: String:
		get:
			return raw["sentence"]

	## Its steps, repeats laid out: one for each block of the strip, in its order.
	var steps: Array[PreviewStep]:
		get:
			var all: Array[PreviewStep] = []
			for one: Dictionary in raw["steps"]:
				all.append(PreviewStep.new(one))
			return all

	## Why it cannot be ridden by this rider, if so. A text, or null. Old: read
	## `WorkoutPreview.problem_text`.
	var problem: Variant:
		get:
			return raw["problem"]

	## The same. A text, or null.
	var problem_text: Variant:
		get:
			return raw["problem_text"]


## A world to choose.
class WorldCard:
	extends Read

	## What it is chosen by.
	var id: String:
		get:
			return raw["id"]

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## It in a line.
	var description: String:
		get:
			return raw["description"]

	## Length of its road, of one lap.
	var length_m: float:
		get:
			return raw["length_m"]

	## Metres climbed on it, in one lap.
	var climb_m: float:
		get:
			return raw["climb_m"]

	## Whether it leads back to its start; otherwise it begins again there.
	var is_loop: bool:
		get:
			return raw["is_loop"]

	## The length in words: "11 km".
	var length_text: String:
		get:
			return raw["length_text"]

	## Metres climbed on it, in one lap.
	var ascent_m: float:
		get:
			return raw["ascent_m"]

	## That in words: "166 m".
	var ascent_text: String:
		get:
			return raw["ascent_text"]

	## How many climbs it has, in words: "7 climbs".
	var climbs_text: String:
		get:
			return raw["climbs_text"]

	## The path of its route file.
	var route: String:
		get:
			return raw["route"]

	## The same.
	var route_path: String:
		get:
			return raw["route_path"]

	## The path of a still picture of it; none if it has none. A text, or null.
	var picture: Variant:
		get:
			return raw["picture"]

	## The real place it is laid at: "Lac de Roselend, Beaufortain"; none if it has none. A text, or
	## null.
	var place_text: Variant:
		get:
			return raw["place_text"]


## A world to ride in, or none.
class WorldChoice:
	extends Read

	## What it is chosen by; none for the plain screen. A text, or null.
	var id: Variant:
		get:
			return raw["id"]

	## Its name; "No world" for the plain screen.
	var name: String:
		get:
			return raw["name"]

	## It in a line.
	var about_text: String:
		get:
			return raw["about_text"]

	## The path of a still picture of it; none if it has none. A text, or null.
	var picture_path: Variant:
		get:
			return raw["picture_path"]

	## Whether the ride goes there.
	var is_chosen: bool:
		get:
			return raw["is_chosen"]

	## The routes through it, one at least.
	var routes: Array[RouteChoice]:
		get:
			var all: Array[RouteChoice] = []
			for one: Dictionary in raw["routes"]:
				all.append(RouteChoice.new(one))
			return all


## The worlds there are.
class WorldsState:
	extends Read

	## Where they were looked for; none if nothing says where. A text, or null. Old: read
	## `WorldsState.directory_path`.
	var directory: Variant:
		get:
			return raw["directory"]

	## The same. A text, or null.
	var directory_path: Variant:
		get:
			return raw["directory_path"]

	## Why there; none if nothing says where. A word of `WorldsFrom`, or null.
	var directory_from: Variant:
		get:
			return raw["directory_from"]

	## That in a sentence: "The app's own, installed with it."
	var directory_text: String:
		get:
			return raw["directory_text"]

	## How well they are to be drawn now: a tier of the renderer, as the setting `worlds.quality`
	## has it, or had it while a change waits for the next start (`graphics`).
	var quality: String:
		get:
			return raw["quality"]

	## The worlds, by name.
	var worlds: Array[WorldCard]:
		get:
			var all: Array[WorldCard] = []
			for one: Dictionary in raw["worlds"]:
				all.append(WorldCard.new(one))
			return all

	## What is wrong with those that are not among them, or not as they say.
	var problems: Array:
		get:
			return raw["problems"]


## A zone of form as a band behind the line.
class ZoneBand:
	extends Read

	## Its name.
	var name: String:
		get:
			return raw["name"]

	## Its colour token.
	var colour: String:
		get:
			return raw["colour"]

	## Its lower limit; none for the lowest. A float, or null.
	var from: Variant:
		get:
			return raw["from"]

	## Its upper limit; none for the highest. A float, or null.
	var to: Variant:
		get:
			return raw["to"]


## A zone and what it covers. The bounds belong to it; the first zone begins at 0, the last has
## no end.
class ZoneRange:
	extends Read

	## Its number, from 1.
	var zone: int:
		get:
			return int(raw["zone"])

	## Its name; empty if it has none.
	var name: String:
		get:
			return raw["name"]

	## Lowest whole value.
	var low: int:
		get:
			return int(raw["low"])

	## Highest whole value. An int, or null.
	var high: Variant:
		get:
			var value: Variant = raw["high"]
			return null if value == null else int(value)

	## The bounds in words: "under 106 W", "106–143 W", "over 285 W".
	var text: String:
		get:
			return raw["text"]


## A stretch of the line of form in one zone.
class ZoneRun:
	extends Read

	## The zone's colour token.
	var colour: String:
		get:
			return raw["colour"]

	## Its points: their places, which fall between days where a limit is crossed.
	var at: Array:
		get:
			return raw["at"]

	## The form at each.
	var form: Array:
		get:
			return raw["form"]


## Time in one zone.
class ZoneTime:
	extends Read

	## Its number, from 1.
	var zone: int:
		get:
			return int(raw["zone"])

	## Time spent in it.
	var time: Span:
		get:
			return Span.new(raw["time"])

	## Its share of the time in all zones, 0 to 1: the width of its bar.
	var share: float:
		get:
			return raw["share"]
