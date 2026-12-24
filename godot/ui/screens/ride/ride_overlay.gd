extends Control
## What lies over the ride: the start prompt, the pause with its way out, the
## workout's end, alerts and the word that the core is away.

signal act(action: Variant)

## The ride follows a workout: it has steps to skip, repeat and lengthen.
var has_steps := false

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
## "" for the pause itself, "end" while asking how to end, "discard" while
## asking once more.
var _step := ""
var _state := ""
## The core's words for why the ride stands still; {} while it does not.
var _standstill := {}
var _is_paused := false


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


## Whether the rider is being asked whether to end the ride.
func is_asking() -> bool:
	return not _step.is_empty()


## Goes back one question; false if none is open.
func back() -> bool:
	if _step.is_empty():
		return false
	_step = "" if _step == "end" else "end"
	_make()
	return true


func show_state(live: Dictionary, connection: String) -> void:
	var progress := str(live.get("progress", ""))
	if connection != "ready":
		progress = "away"
	var still: Variant = live.get("standstill")
	_standstill = still if still is Dictionary else {}
	_is_paused = bool(live.get("is_paused", false)) and connection == "ready"
	if progress != _state:
		_state = progress
		_step = ""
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


func _make() -> void:
	UI.clear(_centre)
	_dim.visible = _is_paused or _state == "finished"
	if _state == "ready":
		_still([["Start now", "Primary", func() -> void: act.emit("start")], ["End ride", "", _ask.bind("end")]])
	elif _step == "end":
		_centre.add_child(_box("End the ride?", "Saving keeps what you have ridden.",
			[["Save ride", "Primary", func() -> void: act.emit("save")],
			["Discard", "", _ask.bind("discard")], ["Keep riding", "Quiet", _ask.bind("")]]))
	elif _step == "discard":
		_centre.add_child(_box("Discard this ride?", "It is deleted and cannot be brought back.",
			[["Discard for good", "", func() -> void: act.emit("discard")], ["Back", "Primary", _ask.bind("end")]]))
	elif _is_paused:
		# Only a pause he asked for waits for a press: the others end with his
		# pedalling, as the core's words say.
		var buttons: Array = [["End ride", "", _ask.bind("end")]]
		if _state == "paused":
			buttons.push_front(["Resume", "Primary", func() -> void: act.emit("resume")])
		_still(buttons)
	elif _state == "finished":
		_still([["Save ride", "Primary", func() -> void: act.emit("save")], ["Discard", "", _ask.bind("discard")]])


## A question under the core's title and explanation of the standstill.
func _still(buttons: Array) -> void:
	_centre.add_child(_box(Format.text(_standstill, "title"), Format.text(_standstill, "explanation"),
		buttons, _keys()))


## The ride's keys, told where it stands still and there is time to read.
func _keys() -> String:
	var keys := PackedStringArray(["Space  pause", "↑ ↓  intensity"])
	if has_steps:
		keys.append_array(["N  next step", "B  back", "E  one minute more"])
	keys.append_array(["P  power meter", "Z  zones"])
	return "     ".join(keys)


func _ask(step: String) -> void:
	_step = step
	_make()


func _box(title: String, words: String, buttons: Array, keys := "") -> Control:
	var heading := UI.label(title, "H1")
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var text := UI.paragraph(words, "Muted")
	text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var list := UI.vbox(12, [heading, text])
	for entry in buttons:
		var button := UI.button(entry[0], entry[1], entry[2], 46)
		list.add_child(button)
	if keys:
		var told := UI.paragraph(keys, "SmallMuted", 1.6)
		told.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(told)
	list.custom_minimum_size.x = 340
	return UI.panel("Modal", list)
