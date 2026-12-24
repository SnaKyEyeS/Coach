extends Screen
## The ride. Plain, or over the world slot when the ride has a world. Every
## snapshot of `live_ride` only updates the pieces; over a world a change of the
## ride's set-up does too. It fills the window whatever its size: everything scales with it.

const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const WorldLayout := preload("res://ui/screens/ride/b2/layout.gd")
const RideView := preload("res://ui/screens/ride/ride_view.gd")
const Overlay := preload("res://ui/screens/ride/ride_overlay.gd")
const SavedView := preload("res://ui/screens/ride/saved_view.gd")

var layout: RideView
## The ride whose FIT file was made on the screen after it.
var _fit_made := ""
var _asked_for := ""
var overlay: Overlay
var _by_time := false
## The last snapshot, kept for the confirmation at the end and while the core
## is away.
var last_live := {}
var last_setup := {}


func watched() -> Array[String]:
	return ["ride", "ride_setup", "ride_road", "live_ride", "ride_curve", "review"]


func _ready() -> void:
	OS.low_processor_usage_mode_sleep_usec = 6900
	super()


func _exit_tree() -> void:
	OS.low_processor_usage_mode_sleep_usec = 16000


func _on_changed(area: String) -> void:
	if area == "live_ride":
		_apply()
	elif area == "ride_curve":
		_apply_curve()
	elif area == "ride_road":
		_apply_road()
		_apply()
	elif area == "ride_setup" and layout is WorldLayout and _same_world():
		last_setup = core.object("ride_setup").ride
		layout.show_setup(last_setup)
		_apply_offers()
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
	overlay = Overlay.new()
	overlay.core = core
	_apply_offers()
	if _has_world():
		var id := Format.text(last_setup, "world")
		var over := WorldLayout.new(shell.world_for(id, _world_name(id), Format.text(core.object("worlds"), "quality")),
			shell)
		over.offer_wanted.connect(carry_out)
		over.end_wanted.connect(overlay.ask_to_end)
		layout = over
	else:
		layout = RideLayout.new(shell)
	layout.by_time = _by_time
	layout.add_child(overlay)
	layout.show_setup(last_setup)
	_apply_road.call_deferred()
	_apply_curve.call_deferred()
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


func _same_world() -> bool:
	var set_up: Variant = core.object("ride_setup").get("ride")
	return set_up != null and Format.text(set_up, "world") == Format.text(last_setup, "world")


func _apply_road() -> void:
	var road: Variant = core.object("ride_road").get("road")
	if layout:
		layout.show_road(road if road else {})


func _apply_curve() -> void:
	var curve: Variant = core.object("ride_curve").get("ride")
	if layout:
		layout.show_curve(curve if curve else {})


func _has_world() -> bool:
	if last_setup.get("world"):
		return true
	return false


func _apply_offers() -> void:
	overlay.show_offers(CoreTypes.RideSetup.new(last_setup).offers)


func _apply() -> void:
	var live: Variant = core.object("live_ride").get("ride")
	if live:
		last_live = live
	if not layout or last_live.is_empty():
		return
	layout.show_live(last_live)
	_by_time = layout.by_time
	var connected: bool = core.status() == "ready"
	layout.set_stale(not connected)
	overlay.show_state(last_live, core.status())


## Sends what the core offers for `action`, as it is. Nothing happens if it
## offers none, or refuses it: a key does what its button would.
func carry_out(action: String) -> void:
	for offer: Dictionary in last_setup.get("offers", []):
		if offer.action == action and offer.refused_text == null and offer.command != null:
			var result: Dictionary = await core.send(offer.command)
			if not result.get("ok", false):
				var failure: Dictionary = result.get("failure", {})
				core.failed.emit(str(failure.get("message", "The core refused the command.")))
			return


func _offers(action: String) -> bool:
	return last_setup.get("offers", []).any(func(offer: Dictionary) -> bool: return offer.action == action)


## Up and down shift, right and left change the chainring where the rider does
## that himself, G goes round the ways of shifting. What cannot be done now
## sends nothing.
func _shift(code: Key, gears: Dictionary) -> void:
	match code:
		KEY_UP:
			if gears.can_shift_up:
				_tell("shift", {"by": 1})
		KEY_DOWN:
			if gears.can_shift_down:
				_tell("shift", {"by": -1})
		KEY_RIGHT:
			if gears.mode == CoreTypes.ShiftingWord.MANUAL and gears.can_shift_front_up:
				_tell("shift_front", {"by": 1})
		KEY_LEFT:
			if gears.mode == CoreTypes.ShiftingWord.MANUAL and gears.can_shift_front_down:
				_tell("shift_front", {"by": -1})
		KEY_G:
			var modes := [CoreTypes.ShiftingWord.SYNCHRO, CoreTypes.ShiftingWord.AUTOMATIC,
				CoreTypes.ShiftingWord.MANUAL]
			_tell("set_shifting", {"mode": modes[(modes.find(str(gears.mode)) + 1) % modes.size()]})


## Something done in the ride that no offer carries.
func _tell(action: String, arguments: Dictionary) -> void:
	var proxy := core
	var result: Dictionary = await proxy.act("act", {"action": {action: arguments}})
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", "The core refused the command.")))


func _pause_or_go_on() -> void:
	carry_out(CoreTypes.Action.GO_ON if _offers(CoreTypes.Action.GO_ON) else CoreTypes.Action.PAUSE)


func escape() -> void:
	if not overlay:
		if core.content("ride") is Dictionary:
			_leave()
		return
	if overlay.back():
		return
	_pause_or_go_on()


## Keys of the ride; true if this one was one of them. A held key is one press,
## and none acts while a question is asked: the keyboard is the question's then.
func handle_key(key: InputEventKey) -> bool:
	if not overlay or overlay.is_asking():
		return false
	# In a ride with gears the arrows and G are the gears'.
	var gears: Variant = last_live.get("gears")
	if gears is Dictionary and key.keycode in [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_G]:
		if not key.echo:
			_shift(key.keycode, gears)
		return true
	var action := ""
	match key.keycode:
		KEY_SPACE, KEY_Z:
			pass
		KEY_UP, KEY_RIGHT:
			action = CoreTypes.Action.HARDER
		KEY_DOWN, KEY_LEFT:
			action = CoreTypes.Action.EASIER
		KEY_N:
			action = CoreTypes.Action.SKIP
		KEY_B:
			action = CoreTypes.Action.BACK
		KEY_E:
			action = CoreTypes.Action.EXTEND
		KEY_P:
			action = CoreTypes.Action.SWITCH_POWER
		_:
			return false
	if key.echo:
		return true
	if key.keycode == KEY_Z:
		layout.toggle_zones()
		_by_time = layout.by_time
	elif key.keycode == KEY_SPACE:
		_pause_or_go_on()
	else:
		carry_out(action)
	return true
