class_name EdgeGrip
extends Control
## The strip over a drawer's left line that it is made wider or narrower by.
## Its line shows under the pointer and while it is held. A press on it is its
## own: nothing is dragged and no text is selected from there.

## The line is wanted here, in the parent's coordinates.
signal moved(x: float)
## A double click: the width it has by itself.
signal reset
## It is no longer held.
signal released

## How wide the strip is, half of it on each side of the line.
const WIDE := 8.0
const LINE := 2.0

var _is_held := false
var _is_under_pointer := false
## Where on the strip it was taken.
var _taken := 0.0


func _init() -> void:
	name = "Grip"
	mouse_default_cursor_shape = Control.CURSOR_HSIZE
	mouse_entered.connect(_look.bind(true))
	mouse_exited.connect(_look.bind(false))
	visibility_changed.connect(func() -> void:
		if not visible:
			_let_go()
			_look(false))


## Whether its line is drawn.
func is_lit() -> bool:
	return _is_held or _is_under_pointer


## Whether it is being dragged.
func is_held() -> bool:
	return _is_held


func _let_go() -> void:
	if _is_held:
		_is_held = false
		queue_redraw()
		released.emit()


func _look(under: bool) -> void:
	_is_under_pointer = under
	queue_redraw()


func _gui_input(event: InputEvent) -> void:
	var button := event as InputEventMouseButton
	if button and button.button_index == MOUSE_BUTTON_LEFT:
		if button.pressed and button.double_click:
			reset.emit()
		elif button.pressed:
			_is_held = true
			_taken = button.position.x - WIDE / 2.0
		else:
			_let_go()
		queue_redraw()
		accept_event()
	var motion := event as InputEventMouseMotion
	if motion and _is_held:
		# A release that was never heard of ends it too.
		if not motion.button_mask & MOUSE_BUTTON_MASK_LEFT:
			_let_go()
			return
		moved.emit(position.x + motion.position.x - _taken)
		accept_event()


func _draw() -> void:
	if is_lit():
		draw_rect(Rect2(WIDE / 2.0, 0, LINE, size.y), Tokens.c("accent"))
