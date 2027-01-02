class_name Stage
extends SubViewport
## The whole interface in a viewport of a given size and zoom, over its own
## fixture core. Tests drive it with events; the capture tool saves its picture.
## It draws the same as a window of that size would, whatever the desktop does
## with windows.

const Fixture := preload("res://ui/dev/fixture_core.gd")

var fixture: Fixture
var core: CoreProxy
var shell: Shell
var zoom := 1.0
var _window := Vector2i(1440, 900)


## `real` is a backend to draw instead of the fixtures, as the core's client.
func _init(window := Vector2i(1440, 900), scenario := "mockup", status := "ready", theme := "dark",
		real: Node = null) -> void:
	_window = window
	disable_3d = true
	gui_embed_subwindows = true
	msaa_2d = Viewport.MSAA_4X
	render_target_update_mode = SubViewport.UPDATE_ALWAYS
	fixture = null if real else Fixture.new(scenario, status)
	core = CoreProxy.new(real if real else fixture)
	add_child(core)
	shell = Shell.new(core, CoachChat.new(core))
	shell.forced_theme = theme
	shell.set_slide(0.0)
	TopBar.held_phase = 0.2
	shell.zoom_wanted.connect(set_zoom)
	set_zoom(1.0)


func _ready() -> void:
	add_child(shell)


func set_zoom(factor: float) -> void:
	zoom = factor
	size = _window
	size_2d_override = Vector2i((Vector2(_window) / factor).round())
	size_2d_override_stretch = true
	oversampling_override = factor


func set_window(window: Vector2i) -> void:
	_window = window
	set_zoom(zoom)


## `command` is the key of the system's shortcuts: Ctrl, and Cmd on a Mac.
func key(code: Key, command := false, echo := false) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.command_or_control_autoremap = command
		event.pressed = pressed
		event.echo = echo and pressed
		push_input(event, true)


## A click at a point of the logical layout.
func click(point: Vector2) -> void:
	notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	push_input(motion, true)
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.position = point
		event.global_position = point
		event.pressed = pressed
		push_input(event, true)


func frames(count := 3) -> void:
	for i in count:
		await get_tree().process_frame


## The first control that shows this text, buttons before labels.
func find_text(text: String, under: Node = null) -> Control:
	var root: Node = under if under else shell
	for type in ["Button", "Label"]:
		for node in root.find_children("*", type, true, false):
			if node.get("text") == text and (node as Control).is_visible_in_tree():
				return node
	return null


## The crosses in sight under a node, of that name if one is given.
func crosses(under: Node = null, name_of := "") -> Array:
	var root: Node = under if under else shell
	return root.find_children("*", "Button", true, false).filter(func(node: Node) -> bool:
		var sign := node as SignButton
		return (sign != null and sign.sign_of == SignButton.Sign.CROSS and sign.is_visible_in_tree()
			and (name_of.is_empty() or sign.tooltip_text == name_of)))


## Presses the first cross in sight, as a click would.
func press_cross(name_of := "") -> bool:
	var found := crosses(null, name_of)
	if found.is_empty() or (found[0] as Button).disabled:
		return false
	(found[0] as Button).pressed.emit()
	return true


## Every visible text, for asking what a screen says.
func texts() -> String:
	var all := PackedStringArray()
	for type in ["Button", "Label", "RichTextLabel", "LineEdit", "TextEdit"]:
		for node in shell.find_children("*", type, true, false):
			if node.is_visible_in_tree():
				all.append((node as RichTextLabel).get_parsed_text() if node is RichTextLabel else str(node.get("text")))
	return "\n".join(all)


## Presses a button by its text, as a click would.
func press(text: String) -> bool:
	var button := find_text(text) as BaseButton
	if not button or button.disabled:
		return false
	button.pressed.emit()
	return true
