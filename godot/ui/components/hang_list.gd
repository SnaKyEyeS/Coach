class_name HangList
extends Control
## A small list that hangs under a button and lies over the rest: nothing moves
## when it comes or goes, and a click beside it closes it. A node of whoever
## opens it, so that it goes with him and stays inside his pop-up; a control, as
## the theme comes down through controls alone.

signal closed

var panel := PanelContainer.new()
var _shade := Button.new()
var _under: Control
var _from_left: bool


## The list hangs under `under`, its right edge at the button's, or with
## `from_left` its left edge at the button's left.
func _init(under: Control, content: Control, width: float, from_left := false) -> void:
	_under = under
	_from_left = from_left
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_shade.name = "Beside"
	_shade.top_level = true
	_shade.focus_mode = Control.FOCUS_NONE
	for state in ["normal", "hover", "pressed"]:
		_shade.add_theme_stylebox_override(state, StyleBoxEmpty.new())
	_shade.pressed.connect(close)
	add_child(_shade)
	panel.theme_type_variation = "PopMenu"
	panel.top_level = true
	panel.custom_minimum_size.x = width
	panel.add_child(content)
	panel.minimum_size_changed.connect(place)
	add_child(panel)


func _ready() -> void:
	_shade.position = Vector2.ZERO
	_shade.size = _under.get_viewport_rect().size
	place.call_deferred()


func place() -> void:
	if not is_inside_tree() or is_queued_for_deletion():
		return
	panel.reset_size()
	var screen := _under.get_viewport_rect().size
	var button := _under.get_global_rect()
	var wide := panel.size.x
	var left := button.position.x if _from_left else button.end.x - wide
	panel.position = Vector2(clampf(left, 8.0, maxf(screen.x - wide - 8.0, 8.0)), button.end.y + 4.0).round()


func close() -> void:
	if is_queued_for_deletion():
		return
	get_parent().remove_child(self)
	queue_free()
	closed.emit()


## Escape closes the list and nothing under it.
func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if key and key.pressed and not key.echo and key.keycode == KEY_ESCAPE:
		get_viewport().set_input_as_handled()
		close()
