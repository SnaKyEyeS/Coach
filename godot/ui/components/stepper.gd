class_name Stepper
extends HBoxContainer
## A number with a button to lower it and one to raise it, in one frame, and its
## unit after it. The number is typed into, or only shown.

## −1 or 1.
signal stepped(direction: int)
## What was typed, when the number can be typed into.
signal committed(text: String)

## Inside the frame; with its line the control is two higher.
const HEIGHT := 34
const BUTTON := 34
const FIELD := 52

var less: Button
var more: Button
## Null where the number is only shown.
var field: TextField
## Draws the buttons as pressable as the number allows; see `count`.
var _limit: Callable


## `name_of` is what a screen reader says of the buttons; `key` marks what has
## the keyboard across a rebuild and is never shown.
func _init(name_of: String, value: String, key: String, unit := "", editable := true) -> void:
	add_theme_constant_override("separation", 6)
	size_flags_vertical = Control.SIZE_SHRINK_CENTER
	less = _button(false, "Less: " + name_of, "Less: " + key)
	more = _button(true, "More: " + name_of, "More: " + key)
	var row := UI.hbox(0, [less, _line(), _middle(value, key, editable), _line(), more])
	var frame := PanelContainer.new()
	frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line_strong"), 8), 1, 1))
	frame.add_child(row)
	add_child(frame)
	if unit:
		var after := UI.label(unit, "Muted")
		after.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		after.custom_minimum_size.x = 18
		add_child(after)


func _middle(value: String, key: String, editable: bool) -> Control:
	if not editable:
		var shown := UI.label(value)
		shown.name = "Value"
		shown.custom_minimum_size = Vector2(FIELD, HEIGHT)
		shown.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		shown.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		return shown
	field = TextField.new("", value, key)
	(field.get_child(0) as CanvasItem).visible = false
	field.edit.custom_minimum_size = Vector2(FIELD, HEIGHT)
	field.edit.alignment = HORIZONTAL_ALIGNMENT_CENTER
	field.edit.add_theme_font_size_override("font_size", Tokens.size("body"))
	for state in ["normal", "read_only"]:
		field.edit.add_theme_stylebox_override(state, ThemeBuilder.pad(StyleBoxEmpty.new(), 4, 0))
	field.edit.add_theme_stylebox_override("focus", _ring(0, 0))
	field.committed.connect(func(text: String) -> void: committed.emit(text))
	return field


## Counts presses for a number the core keeps: each goes on from what was last
## asked for, so that quick ones all count however long the answers take, and
## none goes past the limits. A number that is shown while answers are out and
## was not asked for here has been changed elsewhere: it is the newer one, and
## the next press goes on from it. (One changed elsewhere to a number that was
## asked for cannot be told from the core's answer to that: then what was asked
## last stands.) The buttons are worked out again when an answer is in.
##
## `send` is given the number and returns the signal of the core's answer
## (`core.send`); it must not itself wait, for a coroutine within a coroutine
## that is never answered brings the engine down when it quits. `answered` is
## told the result; without one a refusal is announced. `key` is the number's
## own, and what was asked is kept with `core`, for this control may be made
## anew meanwhile.
func count(core: CoreProxy, key: String, value: float, least: float, most: float, by: float, send: Callable,
		enabled := true, answered := Callable()) -> void:
	# {key: {to, waiting, values: the number before and those asked for}}
	var asked: Dictionary = core.get_meta("stepping", {})
	core.set_meta("stepping", asked)
	# The control that shows the number now, by its key.
	var shown: Dictionary = core.get_meta("steppers", {})
	core.set_meta("steppers", shown)
	shown[key] = weakref(self)
	if asked.has(key) and not (asked[key].values as Array).any(
			func(one: float) -> bool: return is_equal_approx(one, value)):
		asked[key].to = value
		asked[key].values.append(value)
	_limit = func() -> void:
		var aim: float = asked[key].to if asked.has(key) else value
		less.disabled = not enabled or aim <= least
		more.disabled = not enabled or aim >= most
	_limit.call()
	stepped.connect(func(direction: int) -> void:
		var entry: Dictionary = asked.get(key, {"to": value, "waiting": 0, "values": [value]})
		var to := clampf(float(entry.to) + direction * by, least, most)
		if to == float(entry.to):
			return
		entry.to = to
		entry.waiting += 1
		entry.values.append(to)
		asked[key] = entry
		_limit.call()
		_ask(core, asked, shown, key, to, send, answered))


## Static, so that the answer is heard when the control is gone.
static func _ask(core: CoreProxy, asked: Dictionary, shown: Dictionary, key: String, to: float, send: Callable,
		answered: Callable) -> void:
	var result: Dictionary = await send.call(to)
	if asked.has(key):
		asked[key].waiting -= 1
		if asked[key].waiting <= 0:
			asked.erase(key)
	var control: Variant = (shown[key] as WeakRef).get_ref()
	if control != null:
		(control as Stepper)._limit.call()
	if answered.is_valid():
		answered.call(result)
	elif not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", "The core refused the command.")))


## The signs are drawn, not written: a font sets them above or below the middle.
func _button(raises: bool, spoken: String, key: String) -> Button:
	var button := UI.button("", "Quiet", func() -> void: stepped.emit(1 if raises else -1), HEIGHT)
	button.custom_minimum_size.x = BUTTON
	button.accessibility_name = spoken
	button.set_meta("focus_key", key)
	var left := 0 if raises else 7
	var right := 7 if raises else 0
	for state in ["normal", "hover", "pressed", "hover_pressed", "disabled"]:
		var wash := 0.11 if state.ends_with("pressed") else 0.06 if state == "hover" else 0.0
		var style := ThemeBuilder.box(Color(Tokens.c("text"), wash), Color.TRANSPARENT, 0)
		style.corner_radius_top_left = left
		style.corner_radius_bottom_left = left
		style.corner_radius_top_right = right
		style.corner_radius_bottom_right = right
		button.add_theme_stylebox_override(state, style)
	button.add_theme_stylebox_override("focus", _ring(left, right))
	button.draw.connect(func() -> void:
		var ink := Color(Tokens.c("text"), 0.3 if button.disabled else 1.0)
		var middle := (button.size / 2.0).floor()
		button.draw_rect(Rect2(middle - Vector2(5, 1), Vector2(10, 2)), ink)
		if raises:
			button.draw_rect(Rect2(middle - Vector2(1, 5), Vector2(2, 10)), ink))
	return button


## The keyboard's ring, inside the frame so that it covers no neighbour.
func _ring(left: int, right: int) -> StyleBoxFlat:
	var ring := ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("accent"), 0, 2)
	ring.corner_radius_top_left = left
	ring.corner_radius_bottom_left = left
	ring.corner_radius_top_right = right
	ring.corner_radius_bottom_right = right
	return ring


func _line() -> ColorRect:
	var line := UI.rule(true)
	line.color = Tokens.c("line_strong")
	return line
