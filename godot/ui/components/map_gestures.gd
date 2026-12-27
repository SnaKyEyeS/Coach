class_name MapGestures
extends RefCounted
## How a map is moved by hand and by keyboard: the wheel and a pinch zoom about
## the pointer, a drag with the left button moves, `+`, `-` and the arrows do
## the same from the keyboard, `0` and Home ask for the whole. It only says what
## was meant, in parts of the control; whoever draws the map does it.

## `by` times as large, the place `at` of the control staying where it is.
signal zoomed(by: float, at: Vector2)
## What is seen moves by so much of the control's width and height.
signal moved(by: Vector2)
## A drag has begun, or has been let go.
signal dragged(is_dragging: bool)
## The whole is wanted again.
signal whole_wanted
## The button was pressed and let go in one place.
signal clicked

## One notch of the wheel.
const WHEEL := 1.25
## One press of `+` or `-`.
const KEY := 1.5
## One press of an arrow, in parts of the picture.
const STEP := 0.2
## How far the pointer goes, in pixels, before a press is a drag and no click.
const SLOP := 4.0

var is_dragging := false

var _pressed := false
var _from := Vector2.ZERO
var _last := Vector2.ZERO


## Takes an event of `on`; an event that is used goes no further.
func handle(event: InputEvent, on: Control) -> void:
	if event is InputEventMouseButton:
		_button(event, on)
	elif event is InputEventMouseMotion:
		_motion(event, on)
	elif event is InputEventMagnifyGesture:
		var pinch := event as InputEventMagnifyGesture
		zoomed.emit(pinch.factor, pinch.position / on.size)
		on.accept_event()
	elif event is InputEventKey and event.is_pressed():
		_key(event, on)


## The wheel is the page's where the page has something to scroll: there the map
## is zoomed by a pinch, the keys, or in the large one.
static func scrolls_around(on: Control) -> bool:
	var at := on.get_parent()
	while at != null:
		var scroll := at as ScrollContainer
		if scroll != null and scroll.vertical_scroll_mode != ScrollContainer.SCROLL_MODE_DISABLED:
			var bar := scroll.get_v_scroll_bar()
			if bar.max_value > bar.page + 0.5:
				return true
		at = at.get_parent()
	return false


func _button(event: InputEventMouseButton, on: Control) -> void:
	if event.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
		if scrolls_around(on):
			return
		if event.pressed:
			# A touchpad says how much of a notch.
			var notches := event.factor if event.factor > 0.0 else 1.0
			var by := pow(WHEEL, notches if event.button_index == MOUSE_BUTTON_WHEEL_UP else -notches)
			zoomed.emit(by, event.position / on.size)
		on.accept_event()
	elif event.button_index == MOUSE_BUTTON_LEFT:
		if event.pressed:
			_pressed = true
			_from = event.position
			_last = event.position
		elif _pressed:
			_pressed = false
			if is_dragging:
				is_dragging = false
				dragged.emit(false)
			elif Rect2(Vector2.ZERO, on.size).has_point(event.position):
				clicked.emit()
		on.accept_event()


func _motion(event: InputEventMouseMotion, on: Control) -> void:
	if not _pressed:
		return
	# Let go where nobody was told of it.
	if not event.button_mask & MOUSE_BUTTON_MASK_LEFT:
		_pressed = false
		if is_dragging:
			is_dragging = false
			dragged.emit(false)
		return
	if not is_dragging:
		if event.position.distance_to(_from) <= SLOP:
			return
		is_dragging = true
		dragged.emit(true)
	moved.emit((event.position - _last) / on.size)
	_last = event.position
	on.accept_event()


func _key(event: InputEventKey, on: Control) -> void:
	# With these a key is the app's: its zoom, for one.
	if event.ctrl_pressed or event.meta_pressed or event.alt_pressed:
		return
	var sign_typed := char(event.unicode) if event.unicode > 0 else ""
	var centre := Vector2(0.5, 0.5)
	if event.keycode in [KEY_PLUS, KEY_EQUAL, KEY_KP_ADD] or sign_typed == "+":
		zoomed.emit(KEY, centre)
	elif event.keycode in [KEY_MINUS, KEY_KP_SUBTRACT] or sign_typed == "-":
		zoomed.emit(1.0 / KEY, centre)
	elif event.keycode in [KEY_0, KEY_KP_0, KEY_HOME] or sign_typed == "0":
		whole_wanted.emit()
	elif event.keycode == KEY_LEFT:
		moved.emit(Vector2(STEP, 0))
	elif event.keycode == KEY_RIGHT:
		moved.emit(Vector2(-STEP, 0))
	elif event.keycode == KEY_UP:
		moved.emit(Vector2(0, STEP))
	elif event.keycode == KEY_DOWN:
		moved.emit(Vector2(0, -STEP))
	else:
		return
	on.accept_event()
