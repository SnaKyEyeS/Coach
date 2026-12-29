class_name TestCase
extends Node
## One file of tests: every method named `test_…` is run, each on a fresh stage
## if it asks for one with `open`.

var failures: Array[String] = []
var checks := 0
var _stage: Stage


func check(ok: bool, what: String) -> void:
	checks += 1
	if not ok:
		failures.append(what)


func equal(got: Variant, wanted: Variant, what: String) -> void:
	check(typeof(got) == typeof(wanted) and got == wanted, "%s: got %s, wanted %s" % [what, got, wanted])


func open(window := Vector2i(1440, 900), scenario := "mockup", status := "ready", theme := "dark") -> Stage:
	close()
	_stage = Stage.new(window, scenario, status, theme)
	add_child(_stage)
	await _stage.frames(4)
	return _stage


func close() -> void:
	if _stage:
		remove_child(_stage)
		_stage.queue_free()
		_stage = null


# The pointer, as a rider drags with it.

var _pointer := Vector2.ZERO


func middle_of(control: Control) -> Vector2:
	return control.get_global_rect().get_center()


func pointer(stage: Stage, at: Vector2, pressed: Variant = null) -> void:
	var event: InputEventMouse
	if pressed == null:
		event = InputEventMouseMotion.new()
	else:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.pressed = pressed
		event = button
	event.button_mask = 0 if pressed == false else MOUSE_BUTTON_MASK_LEFT
	event.position = at
	event.global_position = at
	# A drag begins once the pointer has gone some way.
	if event is InputEventMouseMotion:
		(event as InputEventMouseMotion).relative = at - _pointer
	_pointer = at
	stage.push_input(event, true)


## Takes a control and carries it, without letting go.
func carry(stage: Stage, what: Control, to: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var from := middle_of(what)
	pointer(stage, from, true)
	pointer(stage, from + Vector2(20, 4))
	await stage.frames(2)
	pointer(stage, to)
	await stage.frames(2)


func let_go(stage: Stage, at: Vector2) -> void:
	pointer(stage, at, false)
	await stage.frames(8)
