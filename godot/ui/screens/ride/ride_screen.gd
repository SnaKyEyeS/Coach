extends Screen
## The ride. Plain, or over the world slot when the ride has a world. Every
## snapshot of `live_ride` only updates the pieces; so does a change of the
## ride's set-up. It fills the window whatever its size: everything scales with it.

const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const WorldLayout := preload("res://ui/screens/ride/b2/layout.gd")
const RideView := preload("res://ui/screens/ride/ride_view.gd")
const Overlay := preload("res://ui/screens/ride/ride_overlay.gd")
const SavedView := preload("res://ui/screens/ride/saved_view.gd")
const SummaryPage := preload("res://ui/screens/ride/summary_page.gd")
const RaceAbove := preload("res://ui/screens/ride/race_above.gd")
const FtpResult := preload("res://ui/screens/ftp/ftp_result.gd")
const RideKeys := preload("res://ui/screens/ride/parts/ride_keys.gd")

var layout: RideView
## The page after a saved ride, while it is up. Unlike the ride it is a page like
## the others, with the bars around it.
var summary: SummaryPage
var shows_chrome := false
## The ride whose FIT file was made on the screen after it.
var _fit_made := ""
var _asked_for := ""
var overlay: Overlay
## The zone bar of this ride: from the setting, then as the rider switches it.
var _by_time := false
var _bar_chosen := false
## The last snapshot, kept for the confirmation at the end and while the core
## is away.
var last_live := {}
var last_setup := {}


func watched() -> Array[String]:
	return ["ride", "ride_setup", "ride_road", "live_ride", "ride_race", "race_field",
		"ride_curve", "review", "ride_review", "proposals"]


func _ready() -> void:
	OS.low_processor_usage_mode_sleep_usec = 6900
	super()


func _exit_tree() -> void:
	OS.low_processor_usage_mode_sleep_usec = 16000


func _on_changed(area: String) -> void:
	if area in ["live_ride", "ride_race"] and layout and not _has_world() \
			and _is_race() != (layout.world is RaceAbove):
		# Only now is it said to be a race, which is seen from above.
		queue_refresh()
	elif area == "live_ride":
		_apply()
	elif area == "ride_curve":
		_apply_curve()
	elif area == "ride_race":
		_apply_race()
		_apply()
	elif area == "race_field":
		_apply_field()
	elif area == "ride_road":
		_apply_road()
		_apply()
	elif area == "ride_setup" and layout and _same_world():
		last_setup = core.object("ride_setup").ride
		layout.show_setup(last_setup)
		_apply_offers()
	elif area in ["review", "ride_review", "proposals"]:
		# Only the screen after the ride shows them.
		if core.content("ride") is Dictionary:
			queue_refresh()
	elif area in watched():
		queue_refresh()


## The ride takes the window; the page after it is a page like the others.
func page_width() -> String:
	return "wide" if shows_chrome else "fill"


func compose() -> Control:
	var stage: Variant = core.content("ride")
	var set_up: Variant = core.object("ride_setup").get("ride")
	if set_up:
		last_setup = set_up
		if not _bar_chosen:
			_bar_chosen = true
			_by_time = set_up.get("zone_bar_by_time", false)
	var live: Variant = core.object("live_ride").get("ride")
	if live:
		last_live = live
	var asked := overlay.question() if overlay else ["", {}]
	layout = null
	overlay = null
	summary = null
	var over_and_saved := false
	if stage is Dictionary and stage.has("over"):
		shell.release_world()
		var ride := _saved_ride(stage.over)
		over_and_saved = not ride.is_empty()
	if over_and_saved != shows_chrome:
		shows_chrome = over_and_saved
		shell.refresh_chrome.call_deferred()
	if over_and_saved:
		return _summary(stage.over, _saved_ride(stage.over))
	if stage is Dictionary and stage.has("over"):
		var saved := SavedView.new(stage.over, last_setup, last_live,
			_fit_made == str(stage.over.get("ride")))
		saved.done.connect(_leave)
		saved.fit_wanted.connect(_make_fit)
		return saved
	if last_setup.is_empty():
		var text := "Starting the ride…" if core.status() == "ready" else "Connecting…"
		var waiting := UI.label(text, "Muted")
		waiting.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		return waiting
	overlay = Overlay.new()
	overlay.core = core
	overlay.covering_changed.connect(cover_controls)
	overlay.go_on_asking(asked[0], asked[1])
	_apply_offers()
	if _has_world():
		var id := Format.text(last_setup, "world")
		layout = _over(shell.world_for(id, _world_name(id), Format.text(core.object("worlds"), "quality")))
	elif _is_race():
		# A race without a world has the same screen, seen from above.
		layout = _over(RaceAbove.new())
	else:
		layout = RideLayout.new(shell)
		_hear(layout)
	layout.by_time = _by_time
	layout.add_child(overlay)
	layout.show_setup(last_setup)
	_apply_road.call_deferred()
	_apply_curve.call_deferred()
	_apply_race.call_deferred()
	_apply_field.call_deferred()
	_apply.call_deferred()
	return layout


## The arrangement over a place: a world, or the road of a race from above.
func _over(behind: WorldSlot) -> WorldLayout:
	var over := WorldLayout.new(behind, shell)
	_hear(over)
	return over


## The buttons of either screen.
func _hear(view: RideView) -> void:
	view.offer_wanted.connect(carry_out)
	view.end_wanted.connect(overlay.ask_to_end)


func _summary(end: Dictionary, ride: Dictionary) -> Control:
	var proposals: Array = core.object("proposals").get("pending", []).filter(
		func(one: Dictionary) -> bool: return one.id in ride.get("proposals", []))
	var page: GDScript = FtpResult if Format.text(ride, "page") == "ftp_test" else SummaryPage
	summary = page.new(end, ride, proposals, _fit_made == str(end.get("ride")),
		size.x < Tokens.NARROW, size.y < SummaryPage.LOW)
	summary.done.connect(_leave)
	summary.fit_wanted.connect(_make_fit)
	summary.command_wanted.connect(shell.carry_out)
	summary.open_wanted.connect(func(url: String) -> void: shell.open_outside.call(url))
	summary.proposal_answered.connect(func(id: String, accept: bool) -> void:
		core.act("accept" if accept else "decline", {"id": id} if accept else {"id": id, "note": ""}))
	UI.asks_coach(summary.find_child("AskCoach", true, false) as Button, core.object("system"))
	summary.coach_wanted.connect(func() -> void:
		shell.ask_coach({"page": "ride", "id": str(end.ride)}))
	summary.coach_command.connect(shell.coach_command)
	return summary


func layout_key() -> String:
	if not shows_chrome:
		return ""
	return ("narrow" if size.x < Tokens.NARROW else "wide") + (" low" if size.y < SummaryPage.LOW else "")


## Another page is asked for from the summary: the ride is let go first.
func leaving() -> void:
	var stage: Variant = core.content("ride")
	if stage is Dictionary and stage.has("over"):
		_leave()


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
	var open: Variant = core.object("ride_review").get("ride")
	if not open is Dictionary or str(open.get("id")) != str(id):
		# A core that has only the older area.
		open = core.object("review").get("open")
	if open is Dictionary and str(open.get("id")) == str(id):
		return open
	if _asked_for != str(id):
		_asked_for = str(id)
		core.act("open_ride", {"id": str(id)})
	return {}


func _leave() -> void:
	if summary:
		summary.give()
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


func _apply_race() -> void:
	var race: Variant = core.object("ride_race").get("race")
	if layout:
		layout.show_race(race if race else {})


func _apply_field() -> void:
	if layout:
		layout.show_field(core.object("race_field"))


func _apply_curve() -> void:
	var curve: Variant = core.object("ride_curve").get("ride")
	if layout:
		layout.show_curve(curve if curve else {})


func _has_world() -> bool:
	if last_setup.get("world"):
		return true
	return false


func _is_race() -> bool:
	return last_live.get("race") is Dictionary or core.object("ride_race").get("race") is Dictionary


func _apply_offers() -> void:
	var setup := CoreTypes.RideSetup.new(last_setup)
	overlay.show_offers(setup.offers, setup.end_question, setup.skip_ends_ride)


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
	overlay.show_state(CoreTypes.LiveRide.new(last_live), core.status())
	cover_controls()


## No button of the ride is there while something is asked over it, by the ride
## or by the window that is being closed.
func cover_controls() -> void:
	if layout and overlay:
		layout.controls.cover(overlay.covers() or shell.closing_box != null)


## Sends what the core offers for `action`, as it is. Nothing happens if it
## offers none, or refuses it: a key does what its button would. A skip that ends the
## ride is asked about first, as every end is.
func carry_out(action: String) -> void:
	for offer: Dictionary in last_setup.get("offers", []):
		if offer.action == action and offer.refused_text == null and offer.command != null:
			if action == CoreTypes.Action.SKIP and last_setup.get("skip_ends_ride", false):
				overlay.ask_to_skip()
				return
			var result: Dictionary = await core.send(offer.command)
			if not result.get("ok", false):
				var failure: Dictionary = result.get("failure", {})
				core.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))
			return


func _offers(action: String) -> bool:
	return last_setup.get("offers", []).any(func(offer: Dictionary) -> bool: return offer.action == action)


## Up and down shift, right and left change the chainring where the rider does
## that himself, G changes between the two ways of shifting. What the core does not
## offer now, or refuses, sends nothing.
func _shift(code: Key, gears: CoreTypes.LiveGears) -> void:
	var wanted: String = RideKeys.GEARS.get(code, "")
	for offer in gears.offers:
		# Of the two ways of shifting, G takes the one that is not chosen.
		if offer.action == wanted and offer.refused_text == null and offer.command != null \
				and not (code == KEY_G and offer.is_chosen):
			var proxy := core
			var result: Dictionary = await proxy.send(offer.command)
			if not result.get("ok", false):
				var failure: Dictionary = result.get("failure", {})
				proxy.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))
			return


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
	if gears is Dictionary and RideKeys.GEARS.has(key.keycode):
		if not key.echo:
			_shift(key.keycode, CoreTypes.LiveGears.new(gears))
		return true
	var action: String = RideKeys.ACTIONS.get(key.keycode, "")
	if action.is_empty() and key.keycode not in [KEY_SPACE, KEY_Z]:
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
