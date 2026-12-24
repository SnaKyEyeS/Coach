extends Screen
## The ride. Plain, or over the world slot when the ride has a world. Made anew
## when the ride's set-up changes; every snapshot of `live_ride` only updates the
## pieces. It fills the window whatever its size: everything scales with it.

const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const Overlay := preload("res://ui/screens/ride/ride_overlay.gd")
const SavedView := preload("res://ui/screens/ride/saved_view.gd")

## How much longer one press makes a step.
const EXTENSION_S := 60

var layout: RideLayout
## The ride whose FIT file was made on the screen after it.
var _fit_made := ""
var _asked_for := ""
var zone_bar: ZoneBar
var overlay: Overlay
var _by_time := false
## The last snapshot, kept for the confirmation at the end and while the core
## is away.
var last_live := {}
var last_setup := {}


func watched() -> Array[String]:
	return ["ride", "ride_setup", "live_ride", "review"]


func _ready() -> void:
	OS.low_processor_usage_mode_sleep_usec = 6900
	super()


func _exit_tree() -> void:
	OS.low_processor_usage_mode_sleep_usec = 16000


func _on_changed(area: String) -> void:
	if area == "live_ride":
		_apply()
	elif area == "review":
		# Only the screen after the ride shows it.
		if core.content("ride") is Dictionary:
			queue_refresh()
	elif area in watched():
		queue_refresh()


func compose() -> Control:
	var stage: Variant = core.content("ride")
	var set_up: Variant = core.object("ride_setup").get("ride")
	if set_up:
		last_setup = set_up
	var live: Variant = core.object("live_ride").get("ride")
	if live:
		last_live = live
	layout = null
	overlay = null
	if stage is Dictionary and stage.has("over"):
		shell.release_world()
		var saved := SavedView.new(stage.over, last_setup, last_live, _saved_ride(stage.over),
			_fit_made == str(stage.over.get("ride")))
		saved.done.connect(_leave)
		saved.fit_wanted.connect(_make_fit)
		saved.upload_answered.connect(func(id: String, send: bool) -> void:
			core.act("answer_upload", {"id": id, "send": send}))
		return saved
	if last_setup.is_empty():
		var text := "Starting the ride…" if core.status() == "ready" else "Connecting to the core…"
		var waiting := UI.label(text, "Muted")
		waiting.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		return waiting
	var world: WorldSlot = null
	if _has_world():
		var id := Format.text(last_setup, "world")
		world = shell.world_for(id, _world_name(id), Format.text(core.object("worlds"), "quality"))
	layout = RideLayout.new(last_setup, world, shell, args.get("compact", RideLayout.wanted_compact()))
	zone_bar = layout.zone_bar
	zone_bar.by_time = _by_time
	overlay = Overlay.new()
	overlay.has_steps = not (last_setup.get("steps", []) as Array).is_empty()
	overlay.act.connect(act)
	layout.add_child(overlay)
	_apply.call_deferred()
	return layout


func _make_fit(id: String) -> void:
	var result: Dictionary = await core.act("make_fit_file", {"id": id})
	if result.get("ok", false):
		_fit_made = id
		queue_refresh()


## The ride just saved, asked for once; {} until it is there.
func _saved_ride(end: Dictionary) -> Dictionary:
	var id: Variant = end.get("ride")
	if id == null:
		return {}
	var open: Variant = core.object("review").get("open")
	if open and str(open.id) == str(id):
		return open
	if _asked_for != str(id):
		_asked_for = str(id)
		core.act("open_ride", {"id": str(id)})
	return {}


func _leave() -> void:
	if not _asked_for.is_empty():
		core.act("close_ride")
	core.act("leave_ride")


func _world_name(id: String) -> String:
	for known in core.object("worlds").get("worlds", []):
		if known.id == id or known.name == id:
			return known.name
	return id


func _has_world() -> bool:
	if last_setup.get("world"):
		return true
	return args.get("world", false)


func _apply() -> void:
	var live: Variant = core.object("live_ride").get("ride")
	if live:
		last_live = live
	if not layout or last_live.is_empty():
		return
	layout.show_live(last_live)
	var connected: bool = core.status() == "ready"
	layout.set_stale(not connected)
	overlay.show_state(last_live, core.status())


func act(action: Variant) -> void:
	core.act("act", {"action": action})


func escape() -> void:
	if not overlay:
		if core.content("ride") is Dictionary:
			_leave()
		return
	if overlay.back():
		return
	if bool(last_live.get("is_paused", false)):
		act("resume")
	elif str(last_live.get("progress", "")) == "riding":
		act("pause")


## Keys of the ride; true if this one was one of them. A held key is one press,
## and none acts while a question is asked: the keyboard is the question's then.
func handle_key(key: InputEventKey) -> bool:
	if not overlay or overlay.is_asking():
		return false
	var action: Variant = null
	match key.keycode:
		KEY_SPACE:
			action = "toggle_pause"
		KEY_UP, KEY_RIGHT:
			action = {"harder": 1}
		KEY_DOWN, KEY_LEFT:
			action = {"harder": -1}
		KEY_N:
			action = "skip_step"
		KEY_B:
			action = "back"
		KEY_E:
			action = {"extend_step": EXTENSION_S}
		KEY_P:
			action = "switch_power_source"
		KEY_Z:
			pass
		_:
			return false
	if key.echo:
		return true
	if action == null:
		zone_bar.toggle()
		_by_time = zone_bar.by_time
	else:
		act(action)
	return true
