extends Control
## What lies over the ride: the start prompt, the pause with its way out, the
## workout's end, alerts and the word that the core is away. What can be done to
## the ride is drawn from the core's offers, in its words; "End ride" and "Keep
## riding" only move about here.

const Action := CoreTypes.Action
## The offers that have a button here.
const BUTTONS: Array[String] = [Action.START, Action.GO_ON, Action.SAVE, Action.DISCARD]

## Carries out what is pressed.
var core: CoreProxy

## What is said over the ride for each way the core can be away. Only where its
## process lives is the ride said to go on.
const AWAY := {
	"lost": "Connection lost. Your ride goes on and is recorded. Trying again…",
	"ended": "The core has stopped. Recording has stopped and the trainer may hold its last load: ease off. Starting it again…",
	"gave_up": "The core keeps stopping. Recording has stopped and the trainer may hold its last load: ease off.",
	"silent": "The core does not answer. What is shown is old. Trying again…",
	"version_mismatch": "This interface and the core are of different versions: what is shown is not live. Close Coach and open it again.",
	"connecting": "Connecting to the core…",
}

var _dim := ColorRect.new()
var _centre := CenterContainer.new()
var _banner := MarginContainer.new()
var _shown := "-"
var _banner_text := "-"
## "" for the pause itself, "end" while asking how to end.
var _step := ""
## Which offers are being asked about once more (see `OfferBar`).
var _asking := {}
var _offers: Array[CoreTypes.Offer] = []
## What of the offers is drawn, to make anew only when that changes.
var _offered := ""
var _state := ""
## The core's words for why the ride stands still; {} while it does not.
var _standstill := {}
var _is_paused := false
## How the gears are shifted, "" in a ride without them.
## The keys of the gears, as the core offers them; none in a ride without.
var _shifting := PackedStringArray()


func _init() -> void:
	name = "Overlay"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_dim.color = Tokens.c("scrim")
	_dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	_dim.visible = false
	add_child(_dim)
	_centre.set_anchors_preset(Control.PRESET_FULL_RECT)
	_centre.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_centre)
	_banner.set_anchors_preset(Control.PRESET_TOP_WIDE)
	_banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# Below the step header, whatever the window's size.
	resized.connect(func() -> void:
		_banner.add_theme_constant_override("margin_top", int(size.y * 0.19)))
	add_child(_banner)


## Asks how the ride is to end.
func ask_to_end() -> void:
	_ask("end")


## Whether the rider is being asked whether to end the ride, or to discard it.
func is_asking() -> bool:
	return not _step.is_empty() or not _asking.is_empty()


## Goes back one question; false if none is open.
func back() -> bool:
	if not is_asking():
		return false
	if _asking.is_empty():
		_step = ""
	_asking.clear()
	_make()
	return true


## What the core offers in the ride as it is now.
func show_offers(offers: Array[CoreTypes.Offer]) -> void:
	_offers = offers
	var seen := []
	for offer in offers:
		seen.append([offer.action, offer.refused_text == null])
		if offer.action in BUTTONS:
			seen.append([offer.label, offer.refused_text, offer.confirm_text, offer.about_text,
				offer.is_advised])
	var drawn := str(seen)
	if drawn != _offered:
		_offered = drawn
		if _state:
			_make()


func show_state(live: Dictionary, connection: String) -> void:
	var progress := str(live.get("progress", ""))
	if connection != "ready":
		progress = "away"
	var still: Variant = live.get("standstill")
	_standstill = still if still is Dictionary else {}
	_is_paused = bool(live.get("is_paused", false)) and connection == "ready"
	var gears: Variant = live.get("gears")
	var shifting := gear_keys(gears, "  ", "chainring", "shifting mode")
	if shifting != _shifting:
		_shifting = shifting
		if progress == _state:
			_make()
	if progress != _state:
		_state = progress
		_step = ""
		_asking.clear()
		_make()
	var text := ""
	if connection != "ready":
		text = AWAY.get(connection, AWAY.lost)
	else:
		var alerts := PackedStringArray()
		for alert in live.get("alerts", []):
			alerts.append("%s. %s" % [str(alert.title).trim_suffix("."), alert.explanation])
		text = "\n".join(alerts)
	if text != _banner_text:
		_banner_text = text
		UI.clear(_banner)
		if text:
			var label := UI.paragraph(text, "", 1.3)
			label.custom_minimum_size.x = 620
			var panel := UI.panel("Banner", label)
			panel.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
			_banner.add_child(panel)


## The keys that do something with these gears: what the core offers, now or at
## another moment of the sequence. None for null.
static func gear_keys(gears: Variant, gap: String, ring: String, mode: String) -> PackedStringArray:
	var keys := PackedStringArray()
	if gears is Dictionary:
		var actions: Array = gears.offers.map(func(one: Dictionary) -> String: return str(one.action))
		keys.append("↑ ↓" + gap + "shift")
		if CoreTypes.Action.LARGER_CHAINRING in actions:
			keys.append("← →" + gap + ring)
		if CoreTypes.Action.CHOOSE_SHIFTING in actions:
			keys.append("G" + gap + mode)
	return keys


func _make() -> void:
	UI.clear(_centre)
	_dim.visible = _is_paused or _state == "finished"
	var end_ride := ["End ride", "", _ask.bind("end")]
	if _step == "end":
		_centre.add_child(_box("End the ride?", "Saving keeps what you have ridden.",
			[Action.SAVE, Action.DISCARD], Action.SAVE, [["Keep riding", "Quiet", _ask.bind("")]]))
	elif _state == "ready":
		_still([Action.START], Action.START, [end_ride])
	elif _is_paused:
		_still([Action.GO_ON], "", [end_ride])
	elif _state == "finished":
		_still([Action.SAVE, Action.DISCARD], Action.SAVE, [])


## A question under the core's title and explanation of the standstill.
func _still(actions: Array[String], lead: String, buttons: Array) -> void:
	_centre.add_child(_box(Format.text(_standstill, "title"), Format.text(_standstill, "explanation"),
		actions, lead, buttons, _keys()))


## The keys of what can be done now, told where the ride stands still and there
## is time to read.
func _keys() -> PackedStringArray:
	var can := {}
	for offer in _offers:
		if offer.refused_text == null:
			can[offer.action] = offer.label
	var keys := PackedStringArray()
	for action: String in [Action.PAUSE, Action.GO_ON]:
		if can.has(action):
			keys.append("Space  " + str(can[action]).to_lower())
	if not _shifting.is_empty():
		keys.append_array(_shifting)
	elif can.has(Action.EASIER) or can.has(Action.HARDER):
		keys.append("↑ ↓  intensity")
	for key: Array in [[Action.SKIP, "N  next step"], [Action.BACK, "B  back"],
			[Action.EXTEND, "E  one minute more"], [Action.SWITCH_POWER, "P  power meter"]]:
		if can.has(key[0]):
			keys.append(key[1])
	# The interface's own.
	keys.append("Z  zones")
	return keys


func _ask(step: String) -> void:
	_step = step
	_asking.clear()
	_make()


## A dialog: the offers of `actions` that the core makes, then `buttons`.
func _box(title: String, words: String, actions: Array[String], lead: String, buttons: Array,
		keys := PackedStringArray()) -> Control:
	var heading := UI.label(title, "H1")
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var text := UI.paragraph(words, "Muted")
	text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var offered: Array[CoreTypes.Offer] = []
	for offer in _offers:
		if offer.action in actions:
			offered.append(offer)
	var list := UI.vbox(12, [heading, text,
		OfferBar.new(offered, core, "", _asking).stacked(46, lead)])
	for entry in buttons:
		list.add_child(UI.button(entry[0], entry[1], entry[2], 46))
	if not keys.is_empty():
		# A label each, so that a line never breaks between a key and its word.
		var told := UI.flow(16)
		told.alignment = FlowContainer.ALIGNMENT_CENTER
		told.add_theme_constant_override("v_separation", 4)
		for key in keys:
			told.add_child(UI.label(key, "SmallMuted"))
		list.add_child(told)
	list.custom_minimum_size.x = 340
	return UI.panel("Modal", list)
