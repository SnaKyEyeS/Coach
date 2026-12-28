extends Control
## A day of the grid: its sessions under one another, or a quiet "+" where there
## is none. It is where a workout or a session is dropped.

const Tile := preload("res://ui/screens/plan_grid/grid_tile.gd")

signal add_wanted
signal session_pressed(tile: Tile)

var week: int
## The day as the core has it.
var day: Dictionary
## It is under what is carried: what the drop would do, else "".
var held := false:
	set(on):
		if on != held:
			held = on
			queue_redraw()

var _box := UI.vbox(3)
var add: Button


func _init(of_week: int, of_day: Dictionary) -> void:
	week = of_week
	day = of_day
	name = "Day %d %s" % [of_week, of_day.weekday]
	mouse_filter = Control.MOUSE_FILTER_STOP
	_box.set_anchors_preset(Control.PRESET_FULL_RECT)
	_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_box.minimum_size_changed.connect(update_minimum_size)
	add_child(_box)
	for session: Dictionary in of_day.sessions:
		var tile := Tile.new(session)
		tile.pressed.connect(func() -> void: session_pressed.emit(tile))
		_box.add_child(tile)
	if of_day.sessions.is_empty() and of_day.accepts:
		add = _plus()
		# The whole day, so that its outline is the one a drop draws.
		add.size_flags_vertical = Control.SIZE_EXPAND_FILL
		_box.add_child(add)


func _get_minimum_size() -> Vector2:
	return Vector2(40, maxf(_box.get_combined_minimum_size().y, Tile.HIGH))


## Shown under the pointer and to the keyboard.
func _plus() -> Button:
	var button := UI.button("", "Quiet", func() -> void: add_wanted.emit(), Tile.HIGH)
	button.name = "Add"
	button.mouse_filter = Control.MOUSE_FILTER_PASS
	button.set_meta("focus_key", "add %d %s" % [week, day.weekday])
	button.tooltip_text = str(day.add_text)
	button.accessibility_name = str(day.add_text)
	for state in ["normal", "hover", "pressed", "hover_pressed", "disabled", "focus"]:
		button.add_theme_stylebox_override(state, StyleBoxEmpty.new())
	button.draw.connect(func() -> void:
		if not (button.is_hovered() or button.has_focus(true)):
			return
		var rect := Rect2(Vector2.ZERO, button.size)
		Draw.dashed_box(button, rect, Tokens.c("dashed"), 6)
		var middle := (button.size / 2.0).floor()
		button.draw_rect(Rect2(middle - Vector2(6, 1), Vector2(12, 2)), Tokens.c("muted"))
		button.draw_rect(Rect2(middle - Vector2(1, 6), Vector2(2, 12)), Tokens.c("muted")))
	for changed in [button.mouse_entered, button.mouse_exited, button.focus_entered, button.focus_exited]:
		changed.connect(button.queue_redraw)
	return button


## Whether what is carried can be let go here.
func takes(data: Variant) -> bool:
	if not (data is Dictionary and day.accepts):
		return false
	if data.has("workout"):
		return true
	return data.has("session") and not day.sessions.any(
		func(session: Dictionary) -> bool: return str(session.id) == str(data.session))


func _draw() -> void:
	if held:
		Draw.rounded(self, Rect2(Vector2.ZERO, size), Color(Tokens.c("accent"), 0.16), 8, Tokens.c("accent"), 2)


func _can_drop_data(_at: Vector2, data: Variant) -> bool:
	return takes(data)


func _drop_data(_at: Vector2, data: Variant) -> void:
	dropped.emit(data)


signal dropped(data: Dictionary)
