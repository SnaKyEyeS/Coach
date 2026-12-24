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
	"home-coach": ["mockup", "ready", _coach],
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
	"ride-world-time": ["mockup", "ready", _ride.bind(true, "time")],
	"ride-world-paused": ["mockup", "ready", _ride.bind(true, "paused")],
}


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
		if card is SessionCard and card.opens() and card.get_parent().get_parent().get_meta("date") == "2026-12-21":
			card.pressed.emit()
			return


func _coach(stage: Stage) -> void:
	stage.fixture.chat_source().delay = 0.0
	stage.press("How was last week?")
	await stage.frames()
	stage.shell.chat.ask("I can't ride on Friday. Can you rearrange the week?")


func _ride(stage: Stage, world: bool, state: String) -> void:
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(4)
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
