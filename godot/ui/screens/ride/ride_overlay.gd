extends Control
## What lies over the ride: the start prompt, the pause with its way out, the
## workout's end, alerts and the word that the core is away. What can be done to
## the ride is drawn from the core's offers, in its words; "End ride" and "Keep
## riding" only move about here.

const Action := CoreTypes.Action
const OverlayButton := preload("res://ui/screens/ride/b2/overlay_button.gd")
## The offers that have a button here.
const BUTTONS: Array[String] = [Action.START, Action.GO_ON, Action.SAVE, Action.DISCARD]

## Carries out what is pressed.
var core: CoreProxy

var _dim := ColorRect.new()
var _centre := CenterContainer.new()
var _banner := MarginContainer.new()
## Where the line of a race before its start stands, at the foot.
var _foot := MarginContainer.new()
var _is_race := false
var _shown := "-"
var _banner_text := "-"
## "" for the pause itself, "end" while asking how to end, "skip" while asking the same
## because a skip would end the ride.
var _step := ""
## Which offers are being asked about once more (see `OfferBar`).
var _asking := {}
var _offers: Array[CoreTypes.Offer] = []
## The core's question before the ride is ended; null before it has said it.
var _end_question: CoreTypes.EndQuestion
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
	_foot.set_anchors_preset(Control.PRESET_BOTTOM_WIDE)
	_foot.grow_vertical = Control.GROW_DIRECTION_BEGIN
	_foot.mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_foot(8.0)
	add_child(_foot)


## How far above the screen's foot the line of a race ends, in pixels.
func set_foot(above: float) -> void:
	_foot.add_theme_constant_override("margin_bottom", int(above))


## Asks how the ride is to end.
func ask_to_end() -> void:
	_ask("end")


## Asks the same before a skip that ends the ride: saving sends the skip.
func ask_to_skip() -> void:
	if _step != "skip":
		_ask("skip")


## Whether the rider is being asked whether to end the ride, or to discard it.
func is_asking() -> bool:
	return not _step.is_empty() or not _asking.is_empty()


## The question that is open, for `go_on_asking` of the next one: the screen is made anew
## when the ride's set-up changes, as with a pause. Before the start it goes as he sets off.
func question() -> Dictionary:
	return {} if _state == "ready" else {"step": _step, "asking": _asking}


func go_on_asking(question_of_before: Dictionary) -> void:
	_step = question_of_before.get("step", "")
	_asking = question_of_before.get("asking", {})


## Goes back one question; false if none is open.
func back() -> bool:
	if not is_asking():
		return false
	if _asking.is_empty():
		_step = ""
	_asking.clear()
	_make()
	return true


## What the core offers in the ride as it is now, what it asks before the end, and
## whether a skip ends it.
func show_offers(offers: Array[CoreTypes.Offer], end_question: CoreTypes.EndQuestion, skip_ends := false) -> void:
	_offers = offers
	if _step == "skip" and not skip_ends:
		_ask("")
	_end_question = end_question
	var seen := [] if end_question == null else [end_question.title, end_question.explanation]
	for offer in offers:
		seen.append([offer.action, offer.refused_text == null])
		if offer.action == Action.SKIP:
			seen.append(offer.label)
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
	var in_race := live.get("race") is Dictionary
	if in_race != _is_race:
		_is_race = in_race
		if progress == _state:
			_make()
	if progress != _state:
		var has_begun := _state != "ready"
		_state = progress
		# Who stops pedalling to answer pauses the ride: he is asked all the same.
		if not (has_begun and (progress == "riding" or _is_paused)):
			_step = ""
			_asking.clear()
		_make()
	var text := ""
	if connection != "ready":
		text = AwayWords.RIDE.get(connection, AwayWords.RIDE.lost)
	else:
		var alerts := PackedStringArray()
		for alert in live.get("alerts", []):
			alerts.append(str(alert.text))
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
	UI.clear(_foot)
	_dim.visible = _is_paused or _state == "finished"
	var end_ride := ["End ride", "", _ask.bind("end")]
	if not _step.is_empty():
		var title := "" if _end_question == null else _end_question.title
		var explanation := "" if _end_question == null else _end_question.explanation
		_centre.add_child(_box(title, explanation,
			[Action.SAVE, Action.DISCARD], Action.SAVE, [["Keep riding", "Quiet", _ask.bind("")]]))
	elif _state == "ready" and _is_race:
		# The riders are lined up around him: the words stand at the foot,
		# below them.
		_foot.add_child(_line(end_ride))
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


## The start of a race in a slim line: the core's title, explanation and offer
## to start, and the way out. Dark glass in both themes, over the world.
func _line(end_ride: Array) -> Control:
	var title := UI.label(Format.text(_standstill, "title"))
	title.add_theme_color_override("font_color", Tokens.ride("ink"))
	title.add_theme_font_override("font", Fonts.face("semibold"))
	var words := UI.label(Format.text(_standstill, "explanation"))
	words.add_theme_color_override("font_color", Tokens.ride("soft"))
	var start := _offers.filter(func(offer: CoreTypes.Offer) -> bool: return offer.action == Action.START)
	var offered: Array[CoreTypes.Offer] = []
	offered.assign(start)
	var row := UI.hbox(14, [title, words,
		OfferBar.new(offered, core, "", _asking).without_asides(),
		UI.button(end_ride[0], end_ride[1], end_ride[2])])
	for button: Button in row.find_children("*", "Button", true, false):
		for style in OverlayButton.dress(button):
			style.content_margin_left = 16.0
			style.content_margin_right = 16.0
	var glass := ThemeBuilder.box(Color(Tokens.DARK.surface_float), Tokens.ride("edge"), 10)
	glass.content_margin_left = 18.0
	glass.content_margin_right = 8.0
	glass.content_margin_top = 6.0
	glass.content_margin_bottom = 6.0
	var panel := PanelContainer.new()
	panel.name = "StartLine"
	panel.add_theme_stylebox_override("panel", glass)
	panel.add_child(row)
	panel.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	return panel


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
	# On the last step there is no next one: it ends the ride, and the core says so.
	if can.has(Action.SKIP):
		var where: String = can[Action.SKIP]
		keys.append("N  " + where.left(1).to_lower() + where.substr(1))
	for key: Array in [[Action.BACK, "B  back"], [Action.EXTEND, "E  one minute more"],
			[Action.SWITCH_POWER, "P  power meter"]]:
		if can.has(key[0]):
			keys.append(key[1])
	# The interface's own.
	keys.append("Z  zones")
	return keys


## An offer as the open question has it: to save, where a skip asked, is to skip.
func _as_asked(offer: CoreTypes.Offer) -> CoreTypes.Offer:
	if _step != "skip" or offer.action != Action.SAVE:
		return offer
	var saving := offer.raw.duplicate()
	for skip in _offers:
		if skip.action == Action.SKIP:
			saving.command = skip.command
			saving.refused_text = skip.refused_text
	return CoreTypes.Offer.new(saving)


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
			offered.append(_as_asked(offer))
	var list := UI.vbox(12, [heading, text,
		OfferBar.new(offered, core, "", _asking).stacked(Tokens.TARGET_LARGE, lead)])
	for entry in buttons:
		list.add_child(UI.button(entry[0], entry[1], entry[2], Tokens.TARGET_LARGE))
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
