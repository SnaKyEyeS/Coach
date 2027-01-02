extends Node
## Saves a picture of every screen and state at every size, theme and zoom, from
## inside the engine. Run by `godot/capture.sh`.
##   --out=DIR        where (needed)
##   --only=A,B       only the shots whose name contains one of these
##   --sizes=1440x900,1920x1080  --themes=dark,light  --zooms=100,150

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const LinkStates := preload("res://ui/dev/link_states.gd")
const DayPopup := preload("res://ui/components/day_popup.gd")
const SIZES := [Vector2i(1440, 900), Vector2i(1920, 1080)]
const THEMES := ["dark", "light"]
const ZOOMS := [100, 150]

## name → [scenario, status, what brings the stage there]
var _shots := {
	"home": ["mockup", "ready", _home.bind("plan")],
	"home-done": ["mockup", "ready", _home.bind("done")],
	"home-two": ["mockup", "ready", _home.bind("two")],
	"home-rest": ["mockup", "ready", _home.bind("rest")],
	"home-none": ["mockup", "ready", _home.bind("none")],
	"home-first": ["mockup", "ready", _home.bind("first")],
	"home-two-popup": ["mockup", "ready", _home_day.bind("popup")],
	"ride-again-day": ["mockup", "ready", _ridden_day],
	"home-skipped": ["mockup", "ready", _home_day.bind("skipped")],
	"home-dragging": ["mockup", "ready", _home_day.bind("held")],
	"home-moved": ["mockup", "ready", _home_day.bind("moved")],
	"home-fitness-no-rides": ["mockup", "ready", _fitness.bind("home", "no_rides", -1)],
	"home-fitness-no-ftp": ["mockup", "ready", _fitness.bind("home", "no_ftp", -1)],
	"home-rest-fitness-no-rides": ["mockup", "ready", _fitness.bind("home-rest", "no_rides", -1)],
	"calendar-fitness-no-rides": ["mockup", "ready", _fitness.bind("calendar", "no_rides", -1)],
	"fitness-6-weeks": ["mockup", "ready", _fitness.bind("home", "plan", 0)],
	"fitness-3-months": ["mockup", "ready", _fitness.bind("home", "plan", 1)],
	"fitness-1-year": ["mockup", "ready", _fitness.bind("home", "plan", 2)],
	"fitness-6-weeks-no-plan": ["mockup", "ready", _fitness.bind("home", "no_plan", 0)],
	"fitness-3-months-no-plan": ["mockup", "ready", _fitness.bind("home", "no_plan", 1)],
	"fitness-1-year-no-plan": ["mockup", "ready", _fitness.bind("home", "no_plan", 2)],
	"fitness-recent": ["mockup", "ready", _fitness.bind("calendar", "recent", 1)],
	"home-interrupted": ["mockup", "ready", _recover.bind(false)],
	"calendar": ["mockup", "ready", _page.bind("calendar")],
	"differences-bar": ["mockup", "ready", _differ.bind("bar")],
	"differences-untouched": ["mockup", "ready", _differ.bind("seven")],
	"differences-chosen": ["mockup", "ready", _differ.bind("chosen")],
	"differences-settled": ["mockup", "ready", _differ.bind("settled")],
	"differences-none-left": ["mockup", "ready", _differ.bind("none")],
	"differences-one": ["mockup", "ready", _differ.bind("one")],
	"differences-refused": ["mockup", "ready", _differ.bind("refused")],
	"differences-changed": ["mockup", "ready", _differ.bind("changed")],
	"differences-gone": ["mockup", "ready", _differ.bind("gone")],
	"differences-turned-down": ["mockup", "ready", _differ.bind("turned-down")],
	"import-bar": ["mockup", "ready", _imported],
	"differences-at-row": ["mockup", "ready", _differ.bind("at")],
	"differences-calendar": ["mockup", "ready", _differ.bind("calendar")],
	"differences-popup": ["mockup", "ready", _differ.bind("popup")],
	"differences-settings": ["mockup", "ready", _differ.bind("settings")],
	"calendar-popover": ["mockup", "ready", _popover],
	"popover-menu": ["mockup", "ready", _popover_more.bind("menu")],
	"popover-rename": ["mockup", "ready", _popover_more.bind("rename")],
	"popover-delete": ["mockup", "ready", _popover_more.bind("delete")],
	"rider-take": ["mockup", "ready", _take_profile.bind("offered")],
	"rider-taking": ["mockup", "ready", _take_profile.bind("working")],
	"rider-taken": ["mockup", "ready", _take_profile.bind("proposal")],
	"rider-take-same": ["mockup", "ready", _take_profile.bind("same")],
	"rider-take-both": ["mockup", "ready", _take_profile.bind("both")],
	"popover-long-title": ["mockup", "ready", _popover_ride.bind("long")],
	"popover-delete-copy": ["mockup", "ready", _popover_ride.bind("copy")],
	"popover-no-file": ["mockup", "ready", _popover_ride.bind("no file")],
	"picker-found": ["mockup", "ready", _found.bind(false)],
	"picker-found-list": ["mockup", "ready", _found.bind(true)],
	"ride-again-popover": ["mockup", "ready", _popover],
	"calendar-planned": ["mockup", "ready", _planned],
	"calendar-popover-upload": ["mockup", "ready", _popover_upload],
	"calendar-strava-post": ["mockup", "ready", _strava_post],
	"link-question": ["mockup", "ready", _link.bind("question")],
	"link-linked": ["mockup", "ready", _link.bind("linked")],
	"link-several": ["mockup", "ready", _link.bind("several")],
	"link-unticked": ["mockup", "ready", _link.bind("unticked")],
	"link-drawer": ["mockup", "ready", _link.bind("drawer")],
	"link-drag": ["mockup", "ready", _link.bind("drag")],
	"link-unlink": ["mockup", "ready", _link.bind("unlink")],
	"recover": ["mockup", "ready", _recover.bind(false)],
	"recover-discard": ["mockup", "ready", _recover.bind(true)],
	"rider-applied": ["mockup", "ready", _rider_applied],
	"plans": ["mockup", "ready", _plans.bind("", "")],
	"plans-menu": ["mockup", "ready", _plans.bind("Base, 8 weeks", "")],
	"plans-empty": ["mockup", "ready", _no_plans],
	"plans-follow-no-goal": ["mockup", "ready", _plans.bind("Base, 8 weeks", "Follow…")],
	"plans-follow-with-goal": ["mockup", "ready", _plans.bind("Spring build", "Follow…")],
	"plans-follow-stopped": ["mockup", "ready", _follow_stopped],
	"plans-follow-goal-passed": ["mockup", "ready", _follow_passed],
	"plan-not-followed": ["mockup", "ready", _plan.bind("Base, 8 weeks", "")],
	"plan": ["mockup", "ready", _plan.bind("Ronde van Vlaanderen 160 km", "")],
	"plan-menu": ["mockup", "ready", _plan.bind("Ronde van Vlaanderen 160 km", "menu")],
	"plan-card": ["mockup", "ready", _plan.bind("Base, 8 weeks", "card")],
	"plan-grid": ["mockup", "ready", _plan_grid.bind("Base, 8 weeks", "")],
	"plan-grid-folded": ["mockup", "ready", _plan_grid.bind("Base, 8 weeks", "folded")],
	"plan-grid-drag": ["mockup", "ready", _plan_grid.bind("Base, 8 weeks", "drag")],
	"plan-grid-add": ["mockup", "ready", _plan_grid.bind("Base, 8 weeks", "add")],
	"plan-grid-17-weeks": ["mockup", "ready", _plan_grid.bind("Ronde van Vlaanderen 160 km", "")],
	"plan-grid-empty": ["mockup", "ready", _plan_grid.bind("", "")],
	"plan-grid-new": ["mockup", "ready", _new_plan],
	"ride-summary": ["mockup", "ready", _saved.bind(false)],
	"ride-summary-test": ["mockup", "ready", _saved.bind(true)],
	"start-ftp-test": ["mockup", "ready", _ftp_tests],
	"home-coach": ["mockup", "ready", _coach.bind("answer")],
	"home-coach-open": ["mockup", "ready", _coach.bind("open")],
	"home-coach-ride-menu": ["mockup", "ready", _ride_menu],
	"home-coach-missing": ["mockup", "ready", _coach.bind("not_installed")],
	"home-coach-signed-out": ["mockup", "ready", _coach.bind("not_logged_in")],
	"home-coach-connecting": ["mockup", "ready", _coach.bind("connecting")],
	"home-coach-streaming": ["mockup", "ready", _coach.bind("streaming")],
	"home-coach-waiting": ["mockup", "ready", _coach.bind("waiting")],
	"home-coach-freely": ["mockup", "ready", _coach.bind("free")],
	"home-coach-stopped": ["mockup", "ready", _coach.bind("stopped")],
	"home-coach-error": ["mockup", "ready", _coach.bind("usage_limit")],
	"home-coach-model": ["mockup", "ready", _coach.bind("no_model")],
	"home-coach-preview": ["mockup", "ready", _coach.bind("preview")],
	"home-coach-gone": ["mockup", "ready", _coach.bind("gone")],
	"home-coach-signing-in": ["mockup", "ready", _coach.bind("signing-in")],
	"drawer-calendar": ["mockup", "ready", _drawer.bind(_page.bind("calendar"))],
	"drawer-plans": ["mockup", "ready", _drawer.bind(_plans.bind("", ""))],
	"drawer-plan": ["mockup", "ready", _drawer.bind(_plan.bind("Ronde van Vlaanderen 160 km", ""))],
	"drawer-plan-grid": ["mockup", "ready", _drawer.bind(_plan_grid.bind("Base, 8 weeks", ""))],
	"drawer-workouts": ["mockup", "ready", _drawer.bind(_workouts)],
	"drawer-home": ["mockup", "ready", _drawer.bind(_home.bind("plan"))],
	"drawer-field-empty": ["mockup", "ready", _drawer_field.bind("", false)],
	"drawer-field-three": ["mockup", "ready", _drawer_field.bind("three", false)],
	"drawer-field-twelve": ["mockup", "ready", _drawer_field.bind("twelve", false)],
	"drawer-field-answer": ["mockup", "ready", _drawer_field.bind("answer", false)],
	"drawer-field-default": ["mockup", "ready", _drawer_field.bind("three", true)],
	"drawer-field-widest": ["mockup", "ready", _drawer_field.bind("three", true, true)],
	"drawer-button-working": ["mockup", "ready", _drawer_closed.bind("quiet")],
	"drawer-button-unread": ["mockup", "ready", _drawer_closed.bind("answer")],
	"drawer-button-states": ["mockup", "ready", _button_states],
	"coach-earlier": ["mockup", "ready", _earlier.bind("")],
	"coach-earlier-bin": ["mockup", "ready", _earlier.bind("bin")],
	"coach-earlier-question": ["mockup", "ready", _earlier.bind("question")],
	"devices-none": ["mockup", "ready", _devices.bind("none")],
	"devices-found": ["mockup", "ready", _devices.bind("found")],
	"devices-off": ["mockup", "ready", _devices.bind("off")],
	"devices-connected": ["mockup", "ready", _devices.bind("connected")],
	"devices-lost": ["mockup", "ready", _devices.bind("lost")],
	"devices-held": ["mockup", "ready", _devices.bind("held")],
	"settings": ["mockup", "ready", _settings.bind("connected")],
	"settings-high-next-start": ["mockup", "ready", _high.bind("Applies the next time you open Coach.")],
	"settings-high-no-card": ["mockup", "ready",
		_high.bind("No dedicated graphics card found. High may not run smoothly.")],
	"settings-no-account": ["mockup", "ready", _settings.bind("not_connected")],
	"settings-coach": ["mockup", "ready", _page.bind("coach_settings")],
	"coach-card-ready": ["mockup", "ready", _coach_card.bind("ready")],
	"coach-card-ready-signed-in": ["mockup", "ready", _coach_card.bind("ready_signed_in")],
	"coach-card-looking": ["mockup", "ready", _coach_card.bind("looking")],
	"coach-card-not-installed": ["mockup", "ready", _coach_card.bind("not_installed")],
	"coach-card-not-installed-by-hand": ["mockup", "ready", _coach_card.bind("not_installed_by_hand")],
	"coach-card-not-installed-other": ["mockup", "ready", _coach_card.bind("not_installed_other_installing")],
	"coach-card-downloading": ["mockup", "ready", _coach_card.bind("downloading")],
	"coach-card-checking-download": ["mockup", "ready", _coach_card.bind("checking_download")],
	"coach-card-does-not-run": ["mockup", "ready", _coach_card.bind("does_not_run")],
	"coach-card-failed-download": ["mockup", "ready", _coach_card.bind("failed_download")],
	"coach-card-failed": ["mockup", "ready", _coach_card.bind("failed")],
	"coach-card-sign-in": ["mockup", "ready", _coach_card.bind("sign_in")],
	"coach-card-sign-in-did-not-work": ["mockup", "ready", _coach_card.bind("sign_in_did_not_work")],
	"coach-card-signing-in": ["mockup", "ready", _coach_card.bind("signing_in")],
	"coach-card-signing-in-page": ["mockup", "ready", _coach_card.bind("signing_in+page")],
	"coach-card-list": ["mockup", "ready", _coach_card.bind("list")],
	"settings-gearing": ["mockup", "ready", _gearing],
	"settings-title-focus": ["mockup", "ready", _title_focus],
	"home-connecting": ["mockup", "connecting", _nothing],
	"home-lost": ["mockup", "lost", _nothing],
	"home-empty": ["golden:empty", "ready", _nothing],
	"home-golden": ["golden:after the ride", "ready", _nothing],
	"gears-free-world": ["mockup", "ready", _free.bind(true)],
	"gears-free-plain": ["mockup", "ready", _free.bind(false)],
	"gears-world": ["mockup", "ready", _gears.bind(true, "")],
	"gears-world-controls": ["mockup", "ready", _gears.bind(true, "controls")],
	"gears-world-limit": ["mockup", "ready", _gears.bind(true, "limit")],
	"gears-plain": ["mockup", "ready", _gears.bind(false, "")],
	"gears-plain-limit": ["mockup", "ready", _gears.bind(false, "limit")],
	"gears-paused": ["mockup", "ready", _gears.bind(true, "paused")],
	"start": ["mockup", "ready", _page.bind("start")],
	"start-empty": ["golden:empty", "ready", _page.bind("start")],
	"start-road-route": ["mockup", "ready", _road.bind("chosen-route")],
	"start-road-world": ["mockup", "ready", _road.bind("chosen-world")],
	"race": ["replay:race", "ready", _race.bind("loop", "")],
	"race-laps": ["replay:race", "ready", _race.bind("eight", "")],
	"race-one-way": ["replay:race", "ready", _race.bind("oneway", "")],
	"race-flat": ["replay:race", "ready", _race.bind("flat", "")],
	"race-device": ["replay:race", "ready", _race.bind("away", "")],
	"race-question": ["replay:race", "ready", _race.bind("loop", "question")],
	"race-riders": ["replay:race", "ready", _race.bind("loop", "riders")],
	"race-riders-20": ["replay:race", "ready", _race.bind("twenty", "riders")],
	"race-attack": ["replay:race", "ready", _race.bind("loop", "attack")],
	"race-unreadable": ["replay:race", "ready", _race.bind("unreadable", "")],
	"race-unreadable-riders": ["replay:race", "ready", _race.bind("unreadable", "riders")],
	"race-customized": ["replay:race", "ready", _race.bind("custom", "")],
	"race-refused": ["replay:race", "ready", _race.bind("refused", "")],
	"race-laps-20": ["replay:race", "ready", _race.bind("most", "")],
	"race-riders-row": ["replay:race", "ready", _race.bind("loop", "row")],
	"race-riders-refusal": ["replay:race", "ready", _race.bind("loop", "refusal")],
	"race-flat-holding": ["replay:race_ride@3396", "ready", _nothing],
	"race-flat-attack": ["replay:race_ride@18000", "ready", _nothing],
	"race-flat-paused": ["replay:race_ride@19750", "ready", _nothing],
	"race-flat-finish": ["replay:race_finish", "ready", _nothing],
	"race-saved": ["replay:race_saved", "ready", _nothing],
	"race-world-holding": ["replay:race_ride@3500", "ready", _race_world.bind("holloway")],
	"race-world-attack": ["replay:race_ride@33500", "ready", _race_world.bind("hairpins")],
	"race-world-finish": ["replay:race_finish", "ready", _race_world.bind("flemish_sky")],
	"small-above-home": ["replay:race_ride@8000", "ready", _small.bind("home")],
	"small-above-behind": ["replay:race_ride@8000", "ready", _small.bind("behind")],
	"small-above-abreast": ["replay:race_ride@8000", "ready", _small.bind("abreast")],
	"small-above-bunch": ["replay:race_ride@8000", "ready", _small.bind("bunch")],
	"small-first-state": ["replay:race_ride@8000", "ready", _small.bind("first")],
	"small-world-car": ["replay:race_ride@3500", "ready", _small.bind("car")],
	"small-saved-world": ["replay:race_saved", "ready", _small_saved.bind(11, "white_rim", false)],
	"small-saved-21": ["replay:race_saved", "ready", _small_saved.bind(20, "", false)],
	"small-popover-21": ["replay:race_saved", "ready", _small_saved.bind(20, "", true)],
	"small-popover-world": ["replay:race_saved", "ready", _small_saved.bind(11, "white_rim", true)],
	"small-long-30": ["replay:race", "ready", _small_long.bind(30, true, "")],
	"small-long-60": ["replay:race", "ready", _small_long.bind(60, true, "")],
	"small-long-60-word": ["replay:race", "ready", _small_long.bind(60, false, "")],
	"small-long-60-riders": ["replay:race", "ready", _small_long.bind(60, false, "riders")],
	"small-long-60-attack": ["replay:race", "ready", _small_long.bind(60, false, "attack")],
	"small-long-100-attack": ["replay:race", "ready", _small_long.bind(100, false, "attack")],
	"picker-world": ["mockup", "ready", _road.bind("world")],
	"picker-route": ["mockup", "ready", _road.bind("route")],
	"picker-route-flat": ["mockup", "ready", _road.bind("flat")],
	"picker-route-world": ["mockup", "ready", _road.bind("in-world")],
	"picker-route-remove": ["mockup", "ready", _road.bind("remove")],
	"rider": ["mockup", "ready", _page.bind("rider")],
	"rider-golden": ["golden:after the ride", "ready", _page.bind("rider")],
	"rider-heart-missing": ["mockup", "ready", _rider_heart.bind([], true)],
	"rider-zones-three": ["mockup", "ready",
		_rider_heart.bind(["under 114 bpm", "115–152 bpm", "over 152 bpm"], false)],
	"workouts": ["mockup", "ready", _workouts],
	"workouts-menu": ["mockup", "ready", _workouts.bind(true)],
	"workout-editor": ["mockup", "ready", _editor.bind("sweet spot")],
	"workout-editor-repeat": ["mockup", "ready", _editor.bind("repeat chosen")],
	"workout-editor-problem": ["mockup", "ready", _editor.bind("problem")],
	"workout-editor-empty": ["mockup", "ready", _editor.bind("empty")],
	"workout-editor-leave": ["mockup", "ready", _editor_leave],
	"workout-editor-used": ["mockup", "ready", _editor.bind("used")],
	"b2-riding": ["replay:ride", "ready", _over.bind("flemish_sky", "")],
	"b2-controls": ["replay:ride", "ready", _over.bind("holloway", "controls")],
	"b2-zone-time": ["replay:ride", "ready", _over.bind("larch_climb", "time")],
	"b2-steps": ["replay:steps", "ready", _over.bind("hairpins", "controls")],
	"b2-paused": ["replay:pause", "ready", _over.bind("high_pasture", "paused")],
	"b2-short": ["replay:short_steps", "ready", _over.bind("larch_climb", "")],
	"b2-last10": ["replay:ride", "ready", _over.bind("flemish_sky", "last10")],
	"b2-sprint": ["replay:ride", "ready", _over.bind("larch_climb", "sprint")],
	"b3-climb": ["replay:world", "ready", _over.bind("holloway", "")],
	"b3-lap": ["replay:world", "ready", _over.bind("holloway", "lap")],
	"b3-announced": ["replay:world", "ready", _over.bind("holloway", "announced")],
	"b3-stretch": ["replay:world", "ready", _over.bind("holloway", "stretch")],
	"b3-on-climb": ["replay:ride", "ready", _over.bind("holloway", "on-climb")],
	"b3-plain": ["replay:world", "ready", _over.bind("", "announced")],
	"ride": ["mockup", "ready", _ride.bind(false, "")],
	"ride-bar-by-time": ["mockup", "ready", _by_time],
	"ride-time": ["mockup", "ready", _ride.bind(false, "time")],
	"ride-ready": ["mockup", "ready", _ride.bind(false, "ready")],
	"ride-paused": ["mockup", "ready", _ride.bind(false, "paused")],
	"ride-end": ["mockup", "ready", _ride.bind(false, "end")],
	"ride-skip-asked": ["mockup", "ready", _ride.bind(false, "skip")],
	"ride-lost": ["mockup", "ready", _ride.bind(false, "lost")],
	"ride-saved": ["mockup", "ready", _ride.bind(false, "saved")],
	"ride-world": ["mockup", "ready", _ride.bind(true, "")],
	"ride-world-time": ["mockup", "ready", _ride.bind(true, "time")],
	"ride-world-paused": ["mockup", "ready", _ride.bind(true, "paused")],
	"ride-no-ftp": ["mockup", "ready", _no_ftp.bind(false)],
	"ride-world-skip-asked": ["mockup", "ready", _ride.bind(true, "skip")],
	"ride-world-no-ftp": ["mockup", "ready", _no_ftp.bind(true)],
}

## The tiles in each of their states over a bright world and a dark one, to judge
## their legibility. Taken only when asked for: `--only=tiles*`. One ride a world
## gives all the states, since a world takes some seconds to build.
const TILE_WORLDS := ["flemish_sky", "high_pasture", "hairpins", "old_forest"]
const TILE_STATES := {
	"on": {}, "under": {"adherence": {"under_w": 24.0}, "power_3s_w": 147.0},
	"over": {"adherence": {"over_w": 31.0}, "power_3s_w": 202.0, "power_zone": 5},
	"paused": {"progress": "paused"},
}

var _out := ""


func _devices(stage: Stage, state: String) -> void:
	stage.shell.go("devices")
	await stage.frames(3)
	var devices := DeviceStates.of(state)
	if state == "none":
		devices.remembered = []
	stage.fixture.set_area("devices", devices)


func _settings(stage: Stage, account: String) -> void:
	var sync := stage.fixture.object_of("sync").duplicate(true)
	sync.account = account
	sync.status = "in sync" if account == "connected" else "not connected"
	sync.account_text = "Connected" if account == "connected" else "Not connected"
	stage.fixture.set_area("sync", sync)
	stage.shell.go("settings")


## Just after files were dropped on the Calendar.
func _imported(stage: Stage) -> void:
	stage.shell.go("calendar")
	await stage.frames(6)
	stage.shell.drop_files(PackedStringArray(["/made/up/openers.zwo"]))


## The differences with intervals.icu: in the bar, in their list and its
## states, and on the calendar's cards.
func _differ(stage: Stage, state: String) -> void:
	stage.fixture.differ(["ride:i56"] if state == "one" else [], state == "seven" or state == "chosen")
	await stage.frames(3)
	if state == "bar":
		return
	if state == "settings":
		stage.shell.go("settings")
		return
	if state in ["calendar", "popup", "at"]:
		stage.shell.go("calendar")
		await stage.frames(6)
		if state == "calendar":
			return
		var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
			func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).differs)[0]
		if state == "at":
			card.on_mark = true
		card.pressed.emit()
		return
	stage.shell.open_differences()
	await stage.frames(5)
	var rows: Array = stage.fixture.object_of("sync").differences
	# One of each kind of choice, a deletion among them.
	match state:
		"chosen", "settled", "refused":
			var chosen := ["deleted_here here", "%s there" % rows[1].id, "%s here" % rows[2].id,
				"ride:i55 there"]
			if state == "refused":
				stage.fixture.refused_answers = {str(rows[1].id): "Finish or discard the current ride first."}
			for key: String in chosen:
				_press_in(stage, "differences " + key)
				await stage.frames(3)
			if state != "chosen":
				_press_in(stage, "differences settle")
		"none":
			for row: Dictionary in rows:
				_press_in(stage, "differences %s there" % row.id)
				await stage.frames(2)
			_press_in(stage, "differences settle")
		"one":
			_press_in(stage, "differences ride:i56 there")
		"changed":
			_press_in(stage, "differences %s there" % rows[1].id)
			await stage.frames(3)
			var told: Array = stage.fixture.object_of("sync").differences.duplicate(true)
			for row: Dictionary in told:
				if str(row.id) == str(rows[1].id):
					row.mark = "another"
					row.note_text = "This changed meanwhile. Look again."
					for side: Dictionary in [row.here, row.there]:
						side.chosen = false
			stage.fixture._set_differences(told)
		"gone":
			stage.fixture._set_differences(rows.filter(
				func(row: Dictionary) -> bool: return str(row.id) != "deleted_here").duplicate(true))
		"turned-down":
			# What the service refused, told under the list.
			var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
			sync.refused_text = "1 refused by intervals.icu."
			sync.held_back_text = stage.fixture._data.differences.held_back_text
			stage.fixture.set_area("sync", sync)


func _press_in(stage: Stage, key: String) -> void:
	for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == key and not button.is_queued_for_deletion():
			button.pressed.emit()
			return
	push_error("no button " + key)


## "High" chosen, with the line the core says under it.
func _high(stage: Stage, line: String) -> void:
	_settings(stage, "connected")
	var settings := stage.fixture.object_of("settings").duplicate(true)
	for item: Dictionary in settings.items:
		if item.key == "worlds.quality":
			item.value = "high"
			item.help = line
			for offer: Dictionary in item.options:
				offer.is_chosen = offer.command.set_setting.value == "high"
	stage.fixture.set_area("settings", settings)


## The keyboard on one of the names that switch between the pages.
func _title_focus(stage: Stage) -> void:
	_settings(stage, "connected")
	await stage.frames(5)
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "title rider":
			button.grab_focus()


## The pop-up of the bicycle's gears.
func _gearing(stage: Stage) -> void:
	stage.shell.go("settings")
	await stage.frames(5)
	stage.shell.screen.open_gearing()


func _ready() -> void:
	var options := {}
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--") and argument.contains("="):
			options[argument.get_slice("=", 0).substr(2)] = argument.get_slice("=", 1)
	var out: String = options.get("out", "")
	if out.is_empty():
		push_error("--out=DIR is needed")
		get_tree().quit(1)
		return
	DirAccess.make_dir_recursive_absolute(out)
	_out = out
	if str(options.get("only", "")).begins_with("tiles"):
		for world in TILE_WORLDS:
			_shots["tiles-%s-lost" % world] = ["mockup", "ready", _tiles.bind(world)]
	if options.get("aa", "") == "lcd":
		Fonts.reset(TextServer.FONT_ANTIALIASING_LCD)
	var sizes := SIZES
	if options.has("sizes"):
		sizes = Array(options.sizes.split(",")).map(func(s: String) -> Vector2i:
			return Vector2i(int(s.get_slice("x", 0)), int(s.get_slice("x", 1))))
	var themes: Array = Array(options.themes.split(",")) if options.has("themes") else THEMES
	var zooms: Array = Array(options.zooms.split(",")).map(func(s: String) -> int: return int(s)) \
		if options.has("zooms") else ZOOMS
	var saved := 0
	for name_of in _shots:
		if options.has("only") and not Array(options.only.split(",")).any(
				func(part: String) -> bool: return name_of == part or (part.ends_with("*") and name_of.begins_with(part.trim_suffix("*")))):
			continue
		for window in sizes:
			for theme in themes:
				for zoom in zooms:
					await _shoot(out, name_of, window, theme, zoom)
					saved += 1
	print("capture: %d pictures in %s" % [saved, out])
	get_tree().quit()


func _shoot(out: String, name_of: String, window: Vector2i, theme: String, zoom: int) -> void:
	var shot: Array = _shots[name_of]
	var scene := str(shot[0])
	# "replay:NAME@MS" stops the recording there.
	var replay: ReplayCore = null
	if scene.begins_with("replay:"):
		var said := scene.trim_prefix("replay:")
		replay = ReplayCore.new(said.get_slice("@", 0), int(said.get_slice("@", 1)) if "@" in said else -1)
	var stage := Stage.new(window, "mockup" if replay else scene, shot[1], theme, replay)
	add_child(stage)
	await stage.frames(3)
	# A recorded scene has no settings to say the zoom: the stage is told.
	if zoom != 100 and replay:
		stage.set_zoom(zoom / 100.0)
		await stage.frames(3)
	elif zoom != 100:
		stage.fixture.set_setting("interface.zoom", zoom)
		await stage.frames(3)
	await (shot[2] as Callable).call(stage)
	await stage.frames(5)
	RenderingServer.force_draw(false)
	var path := "%s/%s-%dx%d-%s-%d.png" % [out, name_of, window.x, window.y, theme, zoom]
	stage.get_texture().get_image().save_png(path)
	remove_child(stage)
	stage.queue_free()
	await get_tree().process_frame


## A free ride of a rider without an FTP, as the core says it.
func _no_ftp(stage: Stage, world: bool) -> void:
	var mockup := Stage.Fixture.read("mockup.json")
	var setup: Dictionary = mockup.ride_setup.duplicate(true)
	setup.merge({"kind": "free", "title": "Free ride", "ftp_w": null, "planned": null, "strip": [], "steps": [],
		"zone_bar": [], "world": "larch_climb" if world else null, "no_ftp_text": "Your FTP is not set: this ride "
		+ "has no power zones and no load. Set it on the Rider page to have them from the next ride on."}, true)
	var live: Dictionary = mockup.replay[40].live.duplicate(true)
	for gone in ["power_zone", "target_zone", "needle", "target_mark", "target_w", "adherence", "adherence_text",
			"step", "step_name", "step_target", "step_left", "next_name", "next_target", "remaining"]:
		live[gone] = null
	live.zone_times = []
	stage.fixture.hold()
	stage.fixture.set_area("ride_setup", {"ride": setup})
	stage.fixture.set_area("live_ride", {"ride": live})
	stage.fixture.set_area("ride", "riding")
	await stage.frames(4)
	if world and stage.shell.world and not stage.shell.world.is_settled():
		await stage.shell.world.settled
		for i in 30:
			await stage.frames(1)
			RenderingServer.force_draw(false)


## Before a ride and in its two pickers. `state`: "chosen-route" and
## "chosen-world" show the rows; "world", "route", "flat", "in-world" and
## "remove" open a picker.
func _road(stage: Stage, state: String) -> void:
	var worlds: Array = stage.fixture._data.route_worlds
	_give_pictures(worlds)
	stage.shell.go("start")
	await stage.frames(4)
	if state == "chosen-route":
		stage.fixture._choose_route(null, "gpx-kwaremont")
	elif state in ["chosen-world", "in-world"]:
		stage.fixture._choose_route("larch_climb", "main")
	await stage.frames(4)
	if state.begins_with("chosen"):
		return
	stage.shell.screen.call(&"open_picker", WorldPicker if state == "world" else RoutePicker)
	await stage.frames(8)
	if state in ["route", "remove"]:
		(stage.shell.popover.find_children("*", "VBoxContainer", true, false).filter(
			func(n: Node) -> bool: return n is Picker)[0] as Picker).select(
				"gpx-kwaremont" if state == "route" else "gpx-paterberg")
		for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
			if button.theme_type_variation == &"ChoiceChosen":
				button.grab_focus()
	# A map of the streets is asked for once the choice has rested on its route.
	await get_tree().create_timer(StreetMap.RESTED + 0.2).timeout
	await stage.frames(4)
	if state == "remove":
		await stage.frames(3)
		for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
			if button.text == "Remove":
				button.pressed.emit()


## The worlds' own pictures, as the core would give their paths.
func _give_pictures(worlds: Array) -> void:
	for world: Dictionary in worlds:
		if world.id == null:
			continue
		var folder := "res://world/worlds/" + str(world.id)
		var said: Variant = JSON.parse_string(FileAccess.get_file_as_string(folder + "/world.json"))
		if said is Dictionary and said.has("picture"):
			world.picture_path = ProjectSettings.globalize_path(folder.path_join(said.picture))


## The ride over a world, on the states a real core said. `state` adds what a
## still of a recording does not have.
func _over(stage: Stage, world_id: String, state: String) -> void:
	var replay := stage.core.backend as ReplayCore
	var set_up: Dictionary = stage.core.object("ride_setup").duplicate(true)
	if state == "on-climb":
		# The road of the recorded free ride under the recorded workout.
		var other := ReplayCore.new("world")
		replay.set_area("ride_road", other.state("ride_road").ride_road)
		var live: Dictionary = stage.core.object("live_ride").duplicate(true)
		live.ride.road = other.state("live_ride").live_ride.ride.road
		live.ride.gradient_percent = live.ride.road.gradient_percent
		replay.set_area("live_ride", live)
		other.free()
	if world_id.is_empty():
		stage.shell.release_world()
	set_up.ride.world = world_id if world_id else null
	replay.set_area("ride_setup", set_up)
	await stage.frames(6)
	if stage.shell.world and not stage.shell.world.is_settled():
		await stage.shell.world.settled
		for i in 30:
			await stage.frames(1)
			RenderingServer.force_draw(false)
	var view: Control = (stage.shell.screen as RideScreen).layout
	match state:
		"lap":
			_on_road(stage, 8200.0, "")
			# The window glides there; the picture is of where it ends.
			await stage.get_tree().create_timer(1.5).timeout
		"announced":
			_on_road(stage, 2500.0, "announced")
		"stretch":
			_on_road(stage, 74000.0, "stretch")
		"controls":
			(view.get(&"controls") as Control).call("wake")
		"time":
			view.call("toggle_zones")
		"paused":
			var still: Dictionary = stage.core.object("live_ride").duplicate(true)
			still.ride.progress = "paused"
			still.ride.is_paused = true
			still.ride.standstill = {"title": "Paused", "explanation": "The clock waits until you go on."}
			replay.set_area("live_ride", still)
		"last10":
			var live: Dictionary = stage.core.object("live_ride").duplicate(true)
			live.ride.step_left = {"s": 7.0, "text": "0:07"}
			replay.set_area("live_ride", live)
		"sprint":
			var curve: Dictionary = stage.core.object("ride_curve").duplicate(true)
			var heights: Array = curve.ride.heights
			var said := heights.filter(func(h: Variant) -> bool: return h != null).size()
			for i in range(said / 3, said / 3 + 8):
				heights[i] = 1.35
			replay.set_area("ride_curve", curve)


## The recorded ride moved along its road, in the states the core would say there.
## "stretch" tells the same road as a part of a long one.
func _on_road(stage: Stage, at_m: float, state: String) -> void:
	var replay := stage.core.backend as ReplayCore
	var road: Dictionary = stage.core.object("ride_road").road
	var live: Dictionary = stage.core.object("live_ride").duplicate(true)
	var length: float = road.length_m
	var here := fposmod(at_m, length)
	live.ride.road.merge({"lap_distance_m": here, "lap_distance_text": "%.1f km" % (here / 1000.0),
		"to_go_text": "%.1f km" % ((length - here) / 1000.0), "climb": null, "gradient_text": "-2.7 %",
		"steepness": "downhill"}, true)
	var graph: Dictionary = live.ride.graph
	graph.merge({"from": 0.0, "to": length, "is_whole": true, "reason": "whole", "left_text": null,
		"right_text": null, "low_m": road.lowest_m, "high_m": maxf(road.highest_m, road.lowest_m + 80.0)}, true)
	if state == "announced":
		var climb: Dictionary = road.climbs[1]
		var to_foot: float = climb.start_m - here
		live.ride.road.climb = {"index": 1, "stage": "announced", "text": "Climb in %d m" % (roundi(to_foot / 10) * 10),
			"facts_text": climb.text, "to_top_text": "", "to_foot_m": to_foot, "to_top_m": climb.end_m - here,
			"height_left_m": climb.gain_m, "done_m": 0.0}
		graph.merge({"from": climb.start_m - 1000.0, "to": climb.end_m + 200.0, "is_whole": false, "reason": "climb",
			"left_text": live.ride.road.climb.text, "right_text": climb.text}, true)
	elif state == "stretch":
		live.ride.road.merge({"lap": null, "lap_text": null, "lap_distance_word_text": "ridden",
			"to_go_word_text": "to go"}, true)
		live.ride.road.merge({"lap_distance_m": here, "lap_distance_text": "74 km", "to_go_text": "86 km"}, true)
		graph.merge({"from": here - 1000.0, "to": here + 4000.0, "is_whole": false, "reason": "stretch"}, true)
	replay.set_area("live_ride", live)


func _plan_named(stage: Stage, name_of: String) -> Dictionary:
	for plan: Dictionary in stage.fixture.object_of("plan").plans:
		if plan.name == name_of:
			return plan
	return {}


## The list; with a plan's name its menu is open, or with `entry` what that
## entry of the menu shows.
func _plans(stage: Stage, name_of: String, entry: String) -> void:
	stage.shell.go("plans")
	await stage.frames(8)
	if name_of.is_empty():
		return
	var row := stage.shell.screen.find_child("Plan " + str(_plan_named(stage, name_of).id), true, false)
	(row.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(4)
	if entry:
		stage.press(entry)
		await stage.frames(8)


func _follow_stopped(stage: Stage) -> void:
	const SEASON := "Ronde van Vlaanderen 160 km"
	await stage.fixture.send({"stop_plan": {"id": _plan_named(stage, SEASON).id}})
	await _plans(stage, SEASON, "Follow…")


## The dialog for a plan whose goal is behind, as a core answered it.
func _follow_passed(stage: Stage) -> void:
	await _plans(stage, "Base, 8 weeks", "Follow…")
	for dialog: Node in stage.shell.popover.find_children("*", "VBoxContainer", true, false):
		if dialog is FollowDialog:
			dialog.call("_show", Stage.Fixture.read("mockup.json").open_plans.follow["goal passed"])
	await stage.frames(4)


func _no_plans(stage: Stage) -> void:
	stage.fixture.set_area("plan", {"plans": [], "goals": [], "goals_title_text": "Goals"})
	stage.shell.go("plans")
	await stage.frames(8)


## A plan's grid; "" the plan made empty. `then`: the strip folded, a workout
## held over a free day, or the pop-up of a "+".
func _plan_grid(stage: Stage, name_of: String, then: String) -> void:
	var id := str(_plan_named(stage, name_of).id) if name_of \
		else str(stage.fixture._data.open_plans.empty_grid.id)
	stage.shell.go("plan_grid", {"open": id})
	await stage.frames(10)
	match then:
		"folded":
			stage.press("Hide ›")
		"add":
			(stage.shell.screen.find_child("Day 6 friday", true, false).find_child("Add", true, false) as Button).pressed.emit()
		"drag":
			var row := stage.shell.screen.find_child("Workouts", true, false) \
				.find_children("Workout *", "", true, false)[0] as Control
			var cell := stage.shell.screen.find_child("Day 5 friday", true, false) as Control
			var from := row.get_global_rect().get_center()
			var to := cell.get_global_rect().get_center()
			stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
			_move_to(stage, from, false)
			var press := InputEventMouseButton.new()
			press.button_index = MOUSE_BUTTON_LEFT
			press.position = from
			press.pressed = true
			stage.push_input(press, true)
			_move_to(stage, from.lerp(to, 0.5), true)
			await stage.frames(2)
			_move_to(stage, to + Vector2(14, 8), true)
	await stage.frames(8)


## Rides from files and their sessions: the question of one and of three, the
## line after "Link", beside the drawer, a ride dragged, and the button that parts.
func _link(stage: Stage, state: String) -> void:
	var several := state in ["several", "unticked"]
	var calendar: Dictionary = LinkStates.calendar("several" if several else "one")
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.fixture.set_area("calendar", calendar)
	await stage.frames(8)
	if state == "unlink":
		stage.fixture.set_area("calendar", LinkStates.calendar("one linked"))
		var review: Dictionary = LinkStates.linked_review()
		var layer := preload("res://ui/components/session_popover.gd").popover(review, str(review.open.id))
		stage.shell.open_popover(layer)
		return
	if state == "drag":
		var made: Dictionary = LinkStates.drag(calendar)
		var ride: SessionCard
		var session: SessionCard
		for node in stage.shell.screen.find_children("*", "BaseButton", true, false):
			var card := node as SessionCard
			if card and str(card.card.get("ride")) == made.ride and card.card.get("session") == null:
				ride = card
			elif card and str(card.card.get("session")) == made.session:
				session = card
		var from := ride.get_global_rect().get_center()
		var to := session.get_global_rect().get_center()
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		_move_to(stage, from, false)
		var press := InputEventMouseButton.new()
		press.button_index = MOUSE_BUTTON_LEFT
		press.position = from
		press.pressed = true
		stage.push_input(press, true)
		_move_to(stage, from + Vector2(20, 4), true)
		await stage.frames(2)
		# A little off the middle, so that the target is seen lit under the card.
		_move_to(stage, to + Vector2(34, 46), true)
		await stage.frames(8)
		return
	stage.fixture.set_area("link_question", LinkStates.question(several, state == "several"))
	await stage.frames(4)
	if state == "linked":
		stage.press("Link")
		stage.fixture.set_area("calendar", LinkStates.calendar("one linked"))
	elif state == "drawer":
		stage.shell.toggle_coach(true)
	await stage.frames(8)


func _move_to(stage: Stage, at: Vector2, held: bool) -> void:
	var motion := InputEventMouseMotion.new()
	motion.relative = at - stage.get_mouse_position()
	motion.position = at
	motion.global_position = at
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT if held else 0
	stage.push_input(motion, true)


func _new_plan(stage: Stage) -> void:
	await _plans(stage, "", "")
	stage.press("New plan")
	await stage.frames(6)
	(stage.shell.popover.find_child("PlanName", true, false) as LineEdit).text = "Spring build"
	await stage.frames(4)


## The page of one plan, with its menu open or a card of it pressed.
func _plan(stage: Stage, name_of: String, then: String) -> void:
	stage.shell.go("plan", {"open": {"open_plan": {"id": _plan_named(stage, name_of).id}}})
	await stage.frames(10)
	if then == "menu":
		(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
	elif then == "card":
		for card: Node in stage.shell.screen.find_children("*", "BaseButton", true, false):
			if card is SessionCard:
				(card as SessionCard).pressed.emit()
				break
	await stage.frames(6)


## The page after a saved ride, as a core said it: a sweet-spot ride, or with
## `test` a 20-minute test and the update it led to.
func _saved(stage: Stage, test: bool) -> void:
	var fixtures := Stage.Fixture.read("mockup.json")
	var said: Dictionary = fixtures.after_test if test else fixtures.after_ride
	var ride: Dictionary = said.ride_review.ride
	if test:
		stage.fixture.set_area("proposals", said.proposals)
	stage.fixture.set_area("ride_review", said.ride_review)
	stage.fixture.set_area("ride", said.ride if test else {"over": {"title": "Ride saved", "ride": ride.id,
		"problems": [], "offers": []}})
	await stage.frames(10)


func _ftp_tests(stage: Stage) -> void:
	await stage.fixture.send({"choose": {"ride": {"ftp_test": "ramp"}}})
	stage.shell.go("start")


func _nothing(_stage: Stage) -> void:
	pass


## The home page in one of its layouts, with the worlds' own pictures.
func _home(stage: Stage, layout: String) -> void:
	stage.fixture.show_home(layout)
	var home: Dictionary = stage.fixture.object_of("home").duplicate(true)
	_give_pictures(home.quick_starts.filter(func(start: Dictionary) -> bool: return start.preview != null)
		.map(func(start: Dictionary) -> Dictionary:
			start.id = "flemish_sky" if layout == "first" else (
				"holloway" if start.kind == "race" else "hairpins")
			return start))
	for start: Dictionary in home.quick_starts:
		start.erase("id")
	stage.fixture.set_area("home", home)


## The home page with something done in its week: "popup" the pop-up of a day of
## two sessions, "skipped" one of them skipped, "held" a session carried over a
## day, "moved" dropped there.
func _home_day(stage: Stage, then: String) -> void:
	await _home(stage, "plan" if then in ["held", "moved"] else "two")
	await stage.frames(5)
	var home: Dictionary = stage.fixture.object_of("home").duplicate(true)
	if then == "popup":
		(stage.shell.screen.find_child("Day 2026-12-25", true, false) as BaseButton).pressed.emit()
	elif then == "skipped":
		var day: Dictionary = home.week.days[4]
		day.calendar_day.cards[1].merge({"status": "skipped", "status_text": "Skipped", "drag": null}, true)
		day.status_text = "1 skipped"
		day.entries[1].facts_text = "1 h 00 · estimated load 60 · Skipped"
		day.facts_text = "1 h 10 · est. 72"
		stage.fixture.set_area("home", home)
	else:
		var row: Node = stage.shell.screen.find_child("WeekHead", true, false).get_parent().get_child(1)
		var from: Control = stage.shell.screen.find_child("Day 2026-12-25", true, false)
		var start := from.get_global_rect().get_center()
		var to := (row.get_child(5) as Control).get_global_rect().get_center()
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		_mouse(stage, start, start, true)
		_mouse(stage, start + Vector2(20, 4), start, null)
		await stage.frames(2)
		_mouse(stage, to, start + Vector2(20, 4), null)
		await stage.frames(3)
		if then == "moved":
			_mouse(stage, to, to, false)
			await stage.frames(3)
			# The fixtures' core moves the calendar only: the strip is moved here.
			var friday: Dictionary = home.week.days[4]
			var saturday: Dictionary = home.week.days[5]
			saturday.calendar_day.cards = friday.calendar_day.cards
			saturday.title_text = friday.title_text
			saturday.facts_text = friday.facts_text
			friday.calendar_day.cards = []
			friday.calendar_day.empty_text = "Rest"
			friday.title_text = null
			friday.facts_text = null
			saturday.entries = friday.entries
			friday.entries = []
			# With nothing left today the day is a rest day.
			home.layout = "rest"
			home.today = {"sessions": [], "sessions_text": null,
				"head_text": "Nothing planned today", "empty_text": "Rest day"}
			home.tomorrow = null
			stage.fixture.set_area("home", home)


func _mouse(stage: Stage, at: Vector2, last: Vector2, pressed: Variant) -> void:
	var event: InputEventMouse
	if pressed == null:
		event = InputEventMouseMotion.new()
		(event as InputEventMouseMotion).relative = at - last
	else:
		event = InputEventMouseButton.new()
		(event as InputEventMouseButton).button_index = MOUSE_BUTTON_LEFT
		(event as InputEventMouseButton).pressed = pressed
	event.button_mask = 0 if pressed == false else MOUSE_BUTTON_MASK_LEFT
	event.position = at
	event.global_position = at
	stage.push_input(event, true)


## The Race page on the recorded race or a state made from it. `open`: "" the
## page, "question" a level asked about, "riders" the pop-up, "attack" one of its
## attacks, "row" the pop-up with the pointer on a rider, "refusal" after a
## command the core refused. `road` "refused" is the page as the core has it
## while races cannot be ridden, for a rider without a weight.
func _race(stage: Stage, road: String, open: String) -> void:
	var replay := stage.core.backend as ReplayCore
	RaceStates.local_files(replay)
	if road == "refused":
		RaceStates.weight_unknown(replay)
	else:
		RaceStates.can_start(replay)
	match road:
		"most":
			RaceStates.laps(replay, 20)
		"eight":
			RaceStates.laps(replay, 8)
		"oneway":
			RaceStates.one_way(replay)
		"flat":
			RaceStates.flat(replay)
		"away":
			RaceStates.device_away(replay)
		"unreadable":
			RaceStates.unreadable(replay)
		"twenty":
			RaceStates.riders(replay, 20)
	stage.shell.go("start")
	await stage.frames(10)
	var screen := stage.shell.screen
	match open:
		"question":
			(screen.find_child("Level", true, false).find_children("*", "Button", true, false)[2] as Button) \
				.pressed.emit()
		"riders", "attack", "row", "refusal":
			(screen.find_child("Riders and attacks", true, false) as Button).pressed.emit()
	await stage.frames(10)
	if open == "attack":
		for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
			if str(button.get_meta("focus_key", "")).begins_with("chip "):
				button.pressed.emit()
				break
	if open == "row":
		var row := stage.shell.popover.find_child("Rows", true, false).get_child(3) as Control
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		var motion := InputEventMouseMotion.new()
		motion.position = row.get_global_rect().get_center()
		motion.global_position = motion.position
		stage.push_input(motion, true)
	if open == "refusal":
		for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
			if str(button.get_meta("focus_key", "")) == CoreTypes.Action.SHUFFLE:
				button.pressed.emit()
		replay.answer(false, "That rider is not in the race any more.")
	await stage.frames(10)


## The recorded race as if ridden in a world, which riders are drawn in where the
## world can.
func _race_world(stage: Stage, world: String) -> void:
	var replay := stage.core.backend as ReplayCore
	RaceStates.in_world(replay, world)
	await stage.frames(4)
	if stage.shell.world and not stage.shell.world.is_settled():
		await stage.shell.world.settled
	# Told again, to a world that is there now, and ridden a moment.
	RaceStates.edit_live(replay, func(_live: Dictionary) -> void: pass)
	replay.set_area("race_field", replay.state("race_field").race_field)
	for i in 40:
		await stage.frames(1)
		RenderingServer.force_draw(false)


## The race ridden, in states its recording does not hold.
func _small(stage: Stage, what: String) -> void:
	var replay := stage.core.backend as ReplayCore
	match what:
		"home":
			RaceStates.home(replay, 6)
			RaceStates.placed(replay, [["b1", 70.0, -1.0], ["b2", 62.0, 0.8], ["b3", 55.0, -0.6],
				["b4", 48.0, 1.0], ["b5", 41.0, 0.0], ["b6", 35.0, -1.2], ["b7", 3.0, -0.8, "1.2 m"],
				["b8", -4.0, 0.9, "2.3 m"]])
		"behind":
			RaceStates.placed(replay, [["b1", -4.0, -1.6], ["b2", -5.2, -0.6], ["b3", -6.0, 0.5],
				["b4", -6.6, 1.6], ["b5", -12.0, 0.0, "5 m"], ["b6", 4.0, 0.0]])
		"abreast":
			RaceStates.placed(replay, [["b1", 0.0, -1.6], ["b2", 0.0, -0.6], ["b3", 0.0, 1.6],
				["b4", 2.0, 0.5], ["b5", 2.0, -0.6]])
			RaceStates.named(replay, ["b1", "b2", "b3", "b4"])
		"bunch":
			RaceStates.ride_riders(replay, 19)
			var list: Array = []
			for i in 19:
				@warning_ignore("integer_division")
				var row := i / 4
				list.append(["b%d" % (i + 1), 4.4 - row * 2.2 - (i % 2) * 0.3, -1.8 + (i % 4) * 1.15])
			RaceStates.placed(replay, list)
			RaceStates.named(replay, ["b2", "b6", "b7", "b10", "b11"])
		"first":
			replay.set_area("ride_race", {"race": null})
			(stage.shell.screen as RideScreen).layout.call(&"show_race", {})
		"car":
			RaceStates.behind_the_car(replay)
			RaceStates.in_world(replay, "holloway")
			await stage.frames(4)
			if stage.shell.world and not stage.shell.world.is_settled():
				await stage.shell.world.settled
			RaceStates.placed(replay, [["b1", 5.3, 0.1], ["b2", 4.6, 1.1], ["b3", 3.0, -1.3]])
			RaceStates.named(replay, ["b1", "b2"])
			RaceStates.behind_the_car(replay)
	for i in 30:
		await stage.frames(1)
		if what == "car":
			RenderingServer.force_draw(false)


## The saved race with so many riders beside him, ridden in a world or none, on
## its page or in the calendar's pop-up.
func _small_saved(stage: Stage, bots: int, world: String, popover: bool) -> void:
	var replay := stage.core.backend as ReplayCore
	if bots > 11:
		RaceStates.saved_riders(replay, bots)
	if world:
		RaceStates.ridden_in(replay, world)
	await stage.frames(6)
	if popover:
		stage.shell.go("home")
		await stage.frames(6)
		(stage.shell.screen as Node).call(&"open_ride", str(replay.state("review").review.open.id))
	await stage.frames(10)


## The Race page with riders of long names, its pop-up or one of its attacks.
func _small_long(stage: Stage, length: int, spaced: bool, open: String) -> void:
	RaceStates.long_names(stage.core.backend as ReplayCore, length, spaced)
	await _race(stage, "loop", open)


## A page ("home", "home-rest" or "calendar") with the fitness of `made`, and
## over it the full chart at its period of this index, if one is given.
func _fitness(stage: Stage, page: String, made: String, period: int) -> void:
	stage.fixture.show_fitness(made)
	if page == "calendar":
		await _page(stage, "calendar")
	else:
		await _home(stage, "rest" if page == "home-rest" else "plan")
	await stage.frames(3)
	if period < 0:
		return
	stage.shell.open_fitness()
	await stage.frames(3)
	var button := stage.shell.popover.find_child("Periods", true, false)\
		.find_children("*", "Button", true, false)[period] as Button
	button.pressed.emit()
	await stage.frames(4)


## The pop-up of a day with a ride and a session still to come.
func _ridden_day(stage: Stage) -> void:
	await _home(stage, "plan")
	await stage.frames(5)
	var days: Array = stage.fixture.object_of("home").week.days
	DayPopup.open(stage.shell, stage.core, str(days[0].heading_text),
		days[0].calendar_day.cards + days[4].calendar_day.cards, days[0].entries + days[4].entries)


func _page(stage: Stage, page: String) -> void:
	stage.shell.go(page)


## The rider's page with heart-rate zones of another count than five, which have no
## names, or with none and what is missing for them.
func _rider_heart(stage: Stage, texts: Array, missing: bool) -> void:
	var rider: Dictionary = stage.fixture.object_of("rider").duplicate(true)
	rider.heart_rate_zones = []
	for i in texts.size():
		rider.heart_rate_zones.append({"zone": i + 1, "name": "", "low": 0, "high": null, "text": texts[i]})
	if missing:
		rider.heart_rate_zones_missing = "threshold"
		rider.heart_rate_zones_missing_text = \
			"Set your threshold heart rate to see your heart-rate zones."
	stage.fixture.set_area("rider", rider)
	stage.shell.go("rider")


func _popover(stage: Stage) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	# The session of the mock-up: Monday's.
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		var session := card as SessionCard
		if session and session.card.get("ride") != null and session.get_parent().get_parent().get_meta("date") == "2026-12-21":
			session.pressed.emit()
			return


## Settings > Coach with the provider's card of one of the core's examples.
func _coach_card(stage: Stage, example: String) -> void:
	var chat := stage.fixture.chat()
	chat.card_of = "ready" if example == "list" else example.get_slice("+", 0)
	if example == "list":
		var other := chat.card("not_installed")
		other.merge({"id": "other", "name": "Another coach"}, true)
		chat.others = [other]
	stage.shell.go("coach_settings")
	await stage.frames(8)
	if example.ends_with("+page"):
		stage.shell.chat.signing_in = {"url": "https://claude.example/oauth?state=abc", "sent": false}
		stage.shell.chat.cards_changed.emit()
		await stage.frames(6)
	elif example == "list":
		for list: OptionButton in stage.shell.screen.find_children("*", "OptionButton", true, false):
			if str(list.get_meta("focus_key", "")) == "coach.provider":
				list.show_popup()


func _popover_more(stage: Stage, state: String) -> void:
	await _popover(stage)
	await stage.frames(8)
	(stage.shell.popover.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(4)
	if state == "menu":
		return
	var menu := stage.shell.popover.find_child("RideMenu", true, false)
	(menu.find_child(state, true, false) as Button).pressed.emit()


## The past ride's pop-up with another ride in it than the mock-up's: a long title, a
## copy at both services, or no file.
func _popover_ride(stage: Stage, state: String) -> void:
	await _popover(stage)
	await stage.frames(8)
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	var ride: Dictionary = review.open
	match state:
		"long":
			ride.title = "Sweet spot with the club around the lakes and home over the long hill"
		"copy":
			for row: Dictionary in ride.services:
				if row.service != "local":
					row.state_text = "Sent"
					row.tone = "good"
					row.offer = null
			for offer: Dictionary in ride.offers:
				if offer.action == "delete":
					offer.confirm_text = ("Delete \"%s\" for good?\nIts session will show as missed.\n"
						+ "The copies on intervals.icu and Strava stay there.") % ride.title
		"no file":
			var said := {"intervals_icu": "Not sent: the ride has no FIT file",
				"strava": "Not sent: the ride has no recording",
				"local": "No FIT file"}
			for row: Dictionary in ride.services:
				row.state_text = said.get(row.service, row.state_text)
				row.tone = "trouble"
			var make := {"action": "make_file", "label": "Make the FIT file",
				"command": {"make_fit_file": {"id": ride.id}}, "refused_text": null, "confirm_text": null,
				"about_text": null, "is_advised": false, "is_chosen": false}
			ride.local_row = {"service": "local", "name": "Local", "status": "trouble",
				"state_text": "No FIT file", "offer": make, "link_text": null, "link_url": null}
			ride.offers.append(make)
	stage.fixture.set_area("review", review)
	if state == "copy":
		await stage.frames(4)
		(stage.shell.popover.find_child("More", true, false) as Button).pressed.emit()
		await stage.frames(4)
		var menu := stage.shell.popover.find_child("RideMenu", true, false)
		(menu.find_child("delete", true, false) as Button).pressed.emit()


## Settings > Rider with the button that takes the figures from intervals.icu.
func _take_profile(stage: Stage, state: String) -> void:
	var offer := {"action": "take_profile", "label": "Take from intervals.icu",
		"command": {"pull_profile": null}, "refused_text": null, "confirm_text": null,
		"about_text": null, "is_advised": false, "is_chosen": false}
	if state == "working":
		offer.merge({"label": "Reading intervals.icu…", "refused_text": "Being read now."}, true)
	var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
	sync.take_profile = offer
	stage.fixture.set_area("sync", sync)
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	var mine: Array = proposals.pending.filter(func(one: Dictionary) -> bool: return "rider" in one.topics)
	proposals.pending = proposals.pending.filter(func(one: Dictionary) -> bool: return not "rider" in one.topics)
	if state == "both":
		var measured: Dictionary = mine[0].duplicate(true)
		measured.merge({"evidence": ["Measured in your ride of Mon 21 Dec: 189 bpm held for 12 s at 0:41:10, with a clean signal before and after."]}, true)
		measured.lines[0].text = "Maximum heart rate 185 → 189 bpm"
		var there: Dictionary = mine[0].duplicate(true)
		there.merge({"id": "there", "source": "sync", "reason": "Your profile at intervals.icu has other figures.",
			"evidence": []}, true)
		there.lines[0].text = "Maximum heart rate 185 → 188 bpm"
		proposals.pending.append_array([measured, there])
	if state == "proposal":
		var from_there: Dictionary = mine[0].duplicate(true)
		from_there.merge({"source": "sync", "reason": "intervals.icu has other figures.", "evidence": []}, true)
		proposals.pending.append(from_there)
	stage.fixture.set_area("proposals", proposals)
	if state == "same":
		stage.fixture.set_area("notices", {"notices": [{"id": 1, "at_unix_ms": 0, "at_text": "17:30",
			"is_urgent": false, "text": "No figure differs at intervals.icu."}]})
	stage.shell.go("rider")


## The route picker with routes that turned up in the watched folder.
func _found(stage: Stage, is_open: bool) -> void:
	var offer := func(action: String, label: String, command: Dictionary, about: Variant = null) -> Dictionary:
		return {"action": action, "label": label, "command": command, "refused_text": null,
			"confirm_text": null, "about_text": about, "is_advised": false, "is_chosen": false}
	var route := func(id: String, name_of: String) -> Dictionary:
		return {"id": id, "name": name_of, "file_name": name_of + ".gpx", "length_text": "12.4 km",
			"ascent_text": "240 m", "offers": [offer.call("import", "Import", {"import_found": {"id": id}}),
				offer.call("ignore", "Ignore", {"ignore_found": {"ids": [id]}})]}
	stage.fixture.set_area("found_routes", {"waiting": 3, "waiting_text": "3 routes in your folder",
		"arrived": [route.call("a", "Koppenberg and Paterberg"), route.call("b", "Sunday loop")],
		"there_already": [route.call("c", "Muur")],
		"put_away": offer.call("ignore", "Leave the rest", {"ignore_found": {"ids": ["c"]}},
			"They are not offered again.")})
	await _road(stage, "route")
	if is_open:
		(stage.shell.popover.find_child("Found", true, false) as Button).pressed.emit()


func _planned(stage: Stage) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		var session := card as SessionCard
		if session and session.card.get("ride") == null:
			session.pressed.emit()
			break


## A ride not yet sent, with a sprint besides the plan.
func _popover_upload(stage: Stage) -> void:
	await _popover(stage)
	await stage.frames()
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	var cases: Dictionary = Stage.Fixture.read("mockup.json").row_cases
	review.open.merge({"services": [cases.intervals_icu.asks, cases.strava["not sent"]],
		"unplanned_efforts": [{"name": "Sprint", "start_s": 3300.0, "ridden": {"s": 22.0, "text": "0:22"},
			"target_w": 105.0, "average_power_w": 512.0, "max_power_w": 724.0,
			"max_heart_rate": 171.0, "average_cadence": 104.0, "head_text": "Sprint · 0:22",
			"average_power_text": "512 W", "max_power_text": "max 724 W", "facts_text": "171 bpm · 104 rpm"}]}, true)
	stage.fixture.set_area("review", review)


## The past ride made ready for Strava.
func _strava_post(stage: Stage) -> void:
	await _popover(stage)
	await stage.frames()
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	review.open.services = [Stage.Fixture.read("mockup.json").row_cases.strava["no link"]]
	stage.fixture.set_area("review", review)
	await stage.frames()
	stage.press("Prepare…")


func _recover(stage: Stage, sure: bool) -> void:
	stage.fixture.interrupt()
	await stage.frames()
	if sure:
		stage.press("Discard ride")


func _rider_applied(stage: Stage) -> void:
	stage.shell.go("rider")
	await stage.frames()
	stage.press("Apply")


## The coach panel in one of its states.
func _coach(stage: Stage, state: String) -> void:
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	if state in ["not_installed", "not_logged_in", "signing-in"]:
		coach.readiness = "not_logged_in" if state == "signing-in" else state
	elif state in ["connecting", "streaming", "stopped"]:
		coach.script_name = "quiet"
	elif state in ["preview", "gone"]:
		coach.script_name = "waiting"
	elif state != "open":
		coach.script_name = state
	stage.press("Ask your coach…")
	await stage.frames()
	if state == "signing-in":
		await stage.frames(4)
		stage.press("Sign in")
	if coach.readiness != "ready" or state == "open":
		return
	stage.shell.chat.ask("I can't ride on Friday. Can you rearrange the week?")
	await stage.frames()
	if state in ["streaming", "stopped"]:
		var id: String = coach.ID
		stage.fixture.event.emit("chat", {"tool": {"conversation": id, "call": "c1",
			"tool": "get_calendar", "state": "done", "text": "Reading your calendar", "waiting_text": null}})
		stage.fixture.event.emit("chat", {"text": {"conversation": id,
			"text": "Yes. Your last hard session was **Monday**, so the sweet-spot"}})
	if state == "stopped":
		await stage.frames()
		stage.press("Stop")
	if state == "gone":
		stage.fixture.coach_stops()
	if state == "preview":
		await stage.frames(3)
		stage.press("See what it changes")


## The drawer's earlier conversations; `then`: the pointer over a row's bin, or
## its question asked.
func _earlier(stage: Stage, then: String) -> void:
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	for line: Array in [["c2", "Regarding my season plan: I'd like you to move the long rides to Sunday",
			"Sat 12 Dec"], ["c3", "Is my FTP still right?", "Sun 29 Nov 2025"]]:
		coach.conversations.append({"id": line[0], "title": line[1], "group_text": "Earlier", "day_text": line[2],
			"started_at_unix_ms": 1797000000000, "started_unix_ms": 1797000000000, "started_text": line[2],
			"delete_confirm_text": "Delete this conversation?", "backend_session": null})
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	var panel := stage.shell.coach_panel
	for button: Button in panel.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "title earlier":
			button.pressed.emit()
	await stage.frames(8)
	if then.is_empty():
		return
	var bin := panel.find_children("*", "Button", true, false).filter(func(node: Node) -> bool:
		return str(node.get_meta("focus_key", "")) == "delete c2")[0] as Button
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	_move_to(stage, bin.get_global_rect().get_center(), false)
	await stage.frames(4)
	if then == "question":
		bin.pressed.emit()
	await stage.frames(6)


## The library of the core's example states.
func _workouts(stage: Stage, menu := false) -> void:
	stage.fixture.set_area("library", _editor_pages().library.state.library)
	stage.shell.go("workouts")
	if menu:
		await stage.frames(4)
		var mores := stage.shell.screen.find_children("More", "Button", true, false)
		(mores[mini(2, mores.size() - 1)] as Button).pressed.emit()


## One of the core's whole pages of the workout editor, by its name in the
## examples.
func _editor(stage: Stage, which: String) -> void:
	stage.fixture.set_area("workout_editor", _editor_pages()[which].state.workout_editor)
	stage.fixture.set_area("library", _editor_pages().library.state.library)
	stage.shell.go("workouts")
	await stage.frames(3)
	stage.shell.show_editor()


## A draft with changes, and the question before it is let go of.
func _editor_leave(stage: Stage) -> void:
	await _editor(stage, "sweet spot")
	var draft: Dictionary = stage.fixture.object_of("workout_editor").duplicate(true)
	draft.editor.merge({"is_changed": true}, true)
	draft.editor.cancel.confirm_text = "Discard your changes?"
	stage.fixture.set_area("workout_editor", draft)
	await stage.frames(5)
	stage.shell.editor_dialog.editor.cancel()


func _editor_pages() -> Dictionary:
	return JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))


## The coach's drawer over a page, with a question and its answer.
func _drawer(stage: Stage, page: Callable) -> void:
	await page.call(stage)
	await stage.frames(6)
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	stage.shell.ask_coach()
	await stage.frames(4)
	stage.shell.chat.ask("How was my last session, and how am I doing so far?")
	await stage.frames(4)


## The drawer's fields: the message with `words` of none, "three" or "twelve"
## lines, or a proposal's "answer" in words; `talked` with a question and its
## answer above, `widest` with the drawer dragged as wide as it goes.
func _drawer_field(stage: Stage, words: String, talked: bool, widest := false) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.fixture.chat().delay = 0.0
	stage.shell.ask_coach()
	await stage.frames(6)
	if talked:
		stage.shell.chat.ask("How was my last session, and how am I doing so far?\nThe legs felt heavy.")
		await stage.frames(8)
	if widest:
		# Dragged to the end, with the pointer still on the edge: its line shows.
		var grip := stage.shell.find_child("Grip", true, false) as EdgeGrip
		grip.moved.emit(0.0)
		await stage.frames(4)
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		var over := InputEventMouseMotion.new()
		over.position = grip.get_global_rect().get_center()
		over.global_position = over.position
		stage.push_input(over, true)
	var field: TextEdit
	for node: TextEdit in stage.shell.coach_panel.find_children("*", "TextEdit", true, false):
		field = node
	if words == "answer":
		for button: Button in stage.shell.coach_panel.find_children("*", "Button", true, false):
			if button.text == "Answer…":
				button.pressed.emit()
				break
		await stage.frames(8)
		for node: TextEdit in stage.shell.coach_panel.find_children("*", "TextEdit", true, false):
			if node.has_meta("answer_of"):
				field = node
		field.insert_text_at_caret("Not this Saturday, I am away until the evening.\nCould the long ride move to Sunday?")
	elif words == "three":
		field.insert_text_at_caret("Could you move the long ride to Sunday?\nI am away on Saturday.\nKeep Friday easy.")
	elif words == "twelve":
		var lines := PackedStringArray()
		for i in 12:
			lines.append("Line %d of a long message about the week." % (i + 1))
		field.insert_text_at_caret("\n".join(lines))
	await stage.frames(8)


## The calendar with the drawer closed again: while an answer is made ("quiet"
## never comes), or with one unread.
func _drawer_closed(stage: Stage, script: String) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.script_name = script
	stage.shell.ask_coach()
	await stage.frames(4)
	stage.shell.toggle_coach(false)
	stage.shell.chat.ask("How was my last session?")
	await stage.frames(4)


## The coach's button in each of its states, three of them moments of its wave,
## one under the other and enlarged three times: saved as
## `button-states-<light or dark>-<zoom>.png`.
func _button_states(stage: Stage) -> void:
	await _drawer_closed(stage, "quiet")
	var bar := stage.shell.get(&"_top_bar") as TopBar
	var pictures: Array[Image] = []
	# Closed, open, working at three phases, waiting.
	var states := [[false, false, false, 0.0], [true, false, false, 0.0], [false, true, false, 0.2],
		[false, true, false, 0.35], [false, true, false, 0.5], [false, false, true, 0.0]]
	for state: Array in states:
		TopBar.held_phase = state[3]
		bar.show_coach(state[0], state[1], state[2])
		bar.coach_button.get_node("Mark").queue_redraw()
		await stage.frames(3)
		RenderingServer.force_draw(false)
		# With what stands over its outline.
		var at := bar.coach_button.get_global_rect().grow_individual(4, 7, 5, 3)
		var cut := stage.get_texture().get_image().get_region(
			Rect2i((at.position * stage.zoom).round(), (at.size * stage.zoom).round()))
		cut.resize(cut.get_width() * 3, cut.get_height() * 3, Image.INTERPOLATE_LANCZOS)
		pictures.append(cut)
	var tall := pictures[0].get_height()
	var whole := Image.create_empty(pictures[0].get_width(), (tall + 6) * pictures.size(), false,
		pictures[0].get_format())
	whole.fill(Tokens.c("line"))
	for i in pictures.size():
		whole.blit_rect(pictures[i], Rect2i(Vector2i.ZERO, pictures[i].get_size()), Vector2i(0, i * (tall + 6)))
	whole.save_png("%s/button-states-%s-%d.png" % [_out, "dark" if Tokens.dark else "light",
		roundi(stage.zoom * 100)])


## The menu of "Ride" over the coach's panel.
func _ride_menu(stage: Stage) -> void:
	await _coach(stage, "open")
	await stage.frames(3)
	stage.shell.open_ride_menu(true)


## Saves a picture of each state on the way; the last one, the core lost, is the
## shot itself.
func _tiles(stage: Stage, world: String) -> void:
	await _ride(stage, true, "", world)
	for state in TILE_STATES:
		stage.fixture.show_snapshot(40, TILE_STATES[state])
		await stage.frames(5)
		RenderingServer.force_draw(false)
		stage.get_texture().get_image().save_png("%s/tiles-%s-%s.png" % [_out, world, state])
	stage.fixture.show_snapshot(40)
	stage.fixture.set_status("lost")


## A free ride with gears over one of our worlds or plain: what a real host said
## after half a minute on the simulated trainer. The core's golden examples will
## not do, their road has three points and draws flat.
func _free(stage: Stage, world: bool) -> void:
	await _ride(stage, world, "")
	var told := Stage.Fixture.read("free_ride.json")
	if not world:
		told.ride_setup.ride.world = null
	for area: String in ["ride_road", "ride_setup", "live_ride"]:
		stage.fixture.set_area(area, told[area])
	await stage.frames(10)


## A ride with virtual gears, over a world or plain. `state`: "" riding,
## "controls" with the mouse's buttons, "limit" in manual at what the trainer can
## make, "paused" with the keys told.
func _gears(stage: Stage, world: bool, state: String) -> void:
	await _ride(stage, world, "")
	var gears := {"text": "50 × 17", "front": 50, "rear": 17, "index": 10, "count": 15, "mode": "synchro",
		"mode_text": "Synchro", "offers": Stage.Fixture.gear_offers(), "limit_text": null}
	if state == "limit":
		gears.merge({"text": "50 × 11", "rear": 11, "index": null, "count": null, "mode": "manual",
			"mode_text": "Manual", "offers": Stage.Fixture.gear_offers("manual", ["shift_up", "larger_chainring"]),
			"limit_text": "As hard as the trainer can make it here."}, true)
	var more := {"gears": gears}
	if state == "paused":
		more.progress = "paused"
	stage.fixture.show_snapshot(40 if world else 0, more)
	await stage.frames(3)
	if state == "controls":
		((stage.shell.screen as RideScreen).layout.get(&"controls") as Control).call(&"wake")
	await stage.frames(3)


## A ride begun with the zone bar by time, as the setting says.
func _by_time(stage: Stage) -> void:
	stage.fixture._data.ride_setup.zone_bar_by_time = true
	await _ride(stage, false, "by-time")


func _ride(stage: Stage, world: bool, state: String, world_id := "larch_climb") -> void:
	stage.fixture.start_ride(world, world_id)
	stage.fixture.hold()
	await stage.frames(4)
	# The world is built over some seconds; then it rides a little.
	if world and stage.shell.world and not stage.shell.world.is_settled():
		await stage.shell.world.settled
		stage.fixture.show_snapshot(40)
		for i in 30:
			await stage.frames(1)
			RenderingServer.force_draw(false)
	match state:
		"by-time":
			pass
		"time":
			(stage.shell.screen as RideScreen).layout.toggle_zones()
		"ready":
			stage.fixture.show_snapshot(0, {"progress": "ready"})
		"paused":
			stage.fixture.show_snapshot(0, {"progress": "paused"})
		"end":
			stage.fixture.show_snapshot(0, {"progress": "paused"})
			await stage.frames()
			stage.press("End ride")
		"skip":
			# Past the last step the ride ends, so it asks.
			var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
			setup.ride.skip_ends_ride = true
			for offer: Dictionary in setup.ride.offers:
				if offer.action == "skip":
					offer.label = "Skip to the end"
			stage.fixture.set_area("ride_setup", setup)
			await stage.frames(4)
			stage.key(KEY_N)
		"lost":
			stage.fixture.set_status("lost")
		"saved":
			stage.fixture.send({"act": {"action": "save"}})
