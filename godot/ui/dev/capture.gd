extends Node
## Saves a picture of every screen and state at every size, theme and zoom, from
## inside the engine. Run by `godot/capture.sh`.
##   --out=DIR        where (needed)
##   --only=A,B       only the shots whose name contains one of these
##   --sizes=1440x900,1920x1080  --themes=dark,light  --zooms=100,150

const SIZES := [Vector2i(1440, 900), Vector2i(1920, 1080)]
const THEMES := ["dark", "light"]
const ZOOMS := [100, 150]

## name → [scenario, status, what brings the stage there]
var _shots := {
	"home": ["mockup", "ready", _nothing],
	"home-popover": ["mockup", "ready", _popover],
	"home-planned": ["mockup", "ready", _planned.bind(false)],
	"home-planned-move": ["mockup", "ready", _planned.bind(true)],
	"home-popover-upload": ["mockup", "ready", _popover_upload],
	"recover": ["mockup", "ready", _recover.bind(false)],
	"recover-discard": ["mockup", "ready", _recover.bind(true)],
	"ride-saved-question": ["mockup", "ready", _ride.bind(false, "saved")],
	"rider-applied": ["mockup", "ready", _rider_applied],
	"home-coach": ["mockup", "ready", _coach.bind("answer")],
	"home-coach-open": ["mockup", "ready", _coach.bind("open")],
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
	"devices-none": ["mockup", "ready", _devices.bind("none")],
	"devices-searching": ["mockup", "ready", _devices.bind("searching")],
	"devices-off": ["mockup", "ready", _devices.bind("off")],
	"devices-found": ["mockup", "ready", _devices.bind("found")],
	"devices-connecting": ["mockup", "ready", _devices.bind("connecting")],
	"devices-connected": ["mockup", "ready", _devices.bind("connected")],
	"devices-lost": ["mockup", "ready", _devices.bind("lost")],
	"devices-held": ["mockup", "ready", _devices.bind("held")],
	"settings": ["mockup", "ready", _settings.bind("connected")],
	"settings-no-account": ["mockup", "ready", _settings.bind("not_connected")],
	"home-connecting": ["mockup", "connecting", _nothing],
	"home-lost": ["mockup", "lost", _nothing],
	"home-empty": ["golden:empty", "ready", _nothing],
	"home-golden": ["golden:after the ride", "ready", _nothing],
	"start": ["mockup", "ready", _page.bind("start")],
	"start-empty": ["golden:empty", "ready", _page.bind("start")],
	"rider": ["mockup", "ready", _page.bind("rider")],
	"rider-golden": ["golden:after the ride", "ready", _page.bind("rider")],
	"workouts": ["mockup", "ready", _page.bind("workouts")],
	"ride": ["mockup", "ready", _ride.bind(false, "")],
	"ride-time": ["mockup", "ready", _ride.bind(false, "time")],
	"ride-ready": ["mockup", "ready", _ride.bind(false, "ready")],
	"ride-paused": ["mockup", "ready", _ride.bind(false, "paused")],
	"ride-end": ["mockup", "ready", _ride.bind(false, "end")],
	"ride-lost": ["mockup", "ready", _ride.bind(false, "lost")],
	"ride-saved": ["mockup", "ready", _ride.bind(false, "saved")],
	"ride-world": ["mockup", "ready", _ride.bind(true, "")],
	"ride-world-compact": ["mockup", "ready", _ride.bind(true, "compact")],
	"ride-world-time": ["mockup", "ready", _ride.bind(true, "time")],
	"ride-world-paused": ["mockup", "ready", _ride.bind(true, "paused")],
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
	stage.fixture.show_devices(state)


func _settings(stage: Stage, account: String) -> void:
	var sync := stage.fixture.object_of("sync").duplicate(true)
	sync.account = account
	sync.status = "in sync" if account == "connected" else "not connected"
	sync.account_text = "Connected" if account == "connected" else "Not connected"
	stage.fixture.set_area("sync", sync)
	stage.shell.go("settings")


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
			_shots["tiles-%s-compact" % world] = ["mockup", "ready", _ride.bind(true, "compact", world)]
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
	var stage := Stage.new(window, shot[0], shot[1], theme)
	add_child(stage)
	await stage.frames(3)
	if zoom != 100:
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


func _nothing(_stage: Stage) -> void:
	pass


func _page(stage: Stage, page: String) -> void:
	stage.shell.go(page)


func _popover(stage: Stage) -> void:
	# The session of the mock-up: Monday's.
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		if card is SessionCard and card.card.get("ride") != null and card.get_parent().get_parent().get_meta("date") == "2026-12-21":
			card.pressed.emit()
			return


func _planned(stage: Stage, move: bool) -> void:
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		if card is SessionCard and card.card.get("ride") == null:
			card.pressed.emit()
			break
	await stage.frames()
	if move:
		stage.press("Move")


## A ride the core asks about, with a sprint besides the plan.
func _popover_upload(stage: Stage) -> void:
	await _popover(stage)
	await stage.frames()
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	review.open.merge({"asks_to_upload": true, "upload": "not_sent", "upload_text": null,
		"unplanned_efforts": [{"name": "Sprint", "start_s": 3300.0, "ridden": {"s": 22.0, "text": "0:22"},
			"target_w": 105.0, "average_power_w": 512.0, "max_power_w": 724.0,
			"max_heart_rate": 171.0, "average_cadence": 104.0}]}, true)
	stage.fixture.set_area("review", review)


func _recover(stage: Stage, sure: bool) -> void:
	stage.fixture.interrupt()
	await stage.frames()
	if sure:
		stage.press("Discard it")


func _rider_applied(stage: Stage) -> void:
	stage.shell.go("rider")
	await stage.frames()
	stage.press("Accept")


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
	stage.press("How was last week?")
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
		stage.fixture.event.emit("chat", {"tool_started": {"conversation": id, "call": "c1",
			"tool": "get_calendar", "label": "Reading your calendar"}})
		stage.fixture.event.emit("chat", {"tool_finished": {"conversation": id, "call": "c1",
			"tool": "get_calendar", "label": "Reading your calendar", "failed": false}})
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


func _ride(stage: Stage, world: bool, state: String, world_id := "larch_climb") -> void:
	ProjectSettings.set_setting("coach/world_layout", "compact" if state == "compact" else "approved")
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
		"time":
			stage.shell.screen.zone_bar.toggle()
		"ready":
			stage.fixture.show_snapshot(0, {"progress": "ready"})
		"paused":
			stage.fixture.show_snapshot(0, {"progress": "paused"})
		"end":
			stage.fixture.show_snapshot(0, {"progress": "paused"})
			await stage.frames()
			stage.press("End ride")
		"lost":
			stage.fixture.set_status("lost")
		"saved":
			stage.fixture.send({"act": {"action": "save"}})
