class_name DeviceStatus
extends PanelContainer
## The bar at the foot of every page: each device by its role with a dot that is
## full while it is connected, and where the sync stands, at the two ends of the
## window. Between the two is the room of the passing messages (`message`), which
## takes no room of its own: the bar is as tall, and the page above it as large,
## with a message as without.

class Dot extends Control:
	var colour: Color
	var hollow := false

	func _init(dot_colour: Color, is_hollow: bool, size_px := 8.0) -> void:
		colour = dot_colour
		hollow = is_hollow
		custom_minimum_size = Vector2(size_px, size_px)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER
		size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		mouse_filter = Control.MOUSE_FILTER_IGNORE

	func _draw() -> void:
		Draw.dot(self, size / 2.0, custom_minimum_size.x / 2.0, colour, hollow)


static func dot_of(connection: Variant, size_px := 8.0) -> Dot:
	if connection == "connected":
		return Dot.new(Tokens.c("good"), false, size_px)
	if connection == "lost":
		return Dot.new(Tokens.c("bad"), false, size_px)
	if connection == "silent":
		return Dot.new(Tokens.c("warning"), false, size_px)
	return Dot.new(Tokens.c("muted"), true, size_px)


## The least a message is given; where the devices leave less, it lies over their
## end while it lasts.
## The words of the sync were pressed, while differences wait.
signal differences_wanted

const MESSAGE_MIN := 240.0
const GAP := 22

var message := MessageLine.new()
var _content := MarginContainer.new()
var _room := Control.new()
var _row: HFlowContainer
var _sync: Control


func _init() -> void:
	name = "DeviceStatus"
	theme_type_variation = "Bare"
	_content.add_theme_constant_override("margin_left", Tokens.BAR_SIDE)
	_content.add_theme_constant_override("margin_right", Tokens.BAR_SIDE)
	_content.add_theme_constant_override("margin_top", 6)
	_content.add_theme_constant_override("margin_bottom", 6)
	_content.custom_minimum_size.y = Tokens.STATUS_BAR - 1
	add_child(UI.vbox(0, [UI.rule(), _content]))
	_room.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_room.add_child(message)
	add_child(_room)
	resized.connect(_place_later)
	message.visibility_changed.connect(_place_later)
	message.minimum_size_changed.connect(_place_later)


## Without the core (`is_live` false) no device is shown as connected.
func show_state(devices: CoreTypes.DevicesState, sync_state: Dictionary, is_live := true) -> void:
	UI.clear(_content)
	_row = UI.flow(GAP)
	# Nothing is said of the devices before the core has.
	var bar: Array[CoreTypes.StatusItem] = []
	if devices != null:
		bar = devices.bar
	for entry in bar:
		_row.add_child(UI.hbox(8, [dot_of(entry.connection if is_live else null),
			UI.label(entry.text, "SmallMuted")]))
	UI.expand(_row)
	var words := Format.text(sync_state, "state_text") if is_live else ""
	var said := "intervals.icu · " + words if words else ""
	var problem := Format.text(sync_state, "problem_text")
	if words and not (sync_state.get("differences", []) as Array).is_empty():
		_sync = _pressable(said)
	else:
		var label := UI.label(said, "SmallMuted")
		label.mouse_filter = Control.MOUSE_FILTER_PASS
		if problem:
			label.add_theme_color_override("font_color", Tokens.c("warning"))
		_sync = label
	_sync.tooltip_text = problem
	_row.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_sync.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_content.add_child(UI.hbox(GAP, [_row, _sync]))
	_row.sort_children.connect(_place_later)
	_place_later()


## The words as a button that looks like them, in the warm colour of what waits
## for the rider: the bar is as tall with it as without.
func _pressable(words: String) -> Button:
	var button := Button.new()
	button.text = words
	button.set_meta("focus_key", "differences")
	for style in ["normal", "hover", "pressed", "disabled"]:
		button.add_theme_stylebox_override(style, StyleBoxEmpty.new())
	button.add_theme_stylebox_override("focus", ThemeBuilder.focus_ring(4))
	button.add_theme_font_override("font", Fonts.face("regular"))
	button.add_theme_font_size_override("font_size", Tokens.size("small"))
	for colour in ["font_color", "font_focus_color"]:
		button.add_theme_color_override(colour, Tokens.c("warning"))
	for colour in ["font_hover_color", "font_pressed_color"]:
		button.add_theme_color_override(colour, Tokens.c("text"))
	button.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	button.pressed.connect(func() -> void: differences_wanted.emit())
	return button


func _place_later() -> void:
	_place.call_deferred()


## From the last device to the sync's words.
func _place() -> void:
	if not message.visible or not is_instance_valid(_row) or not is_inside_tree():
		return
	var origin := _room.get_global_rect().position
	# No further left than where the devices begin.
	var start := _content.get_global_rect().position.x - origin.x + Tokens.BAR_SIDE
	var left := start
	for child: Control in _row.get_children():
		if not child.is_queued_for_deletion():
			left = maxf(left, child.get_global_rect().end.x - origin.x + GAP)
	var right := _sync.get_global_rect().position.x - origin.x - GAP
	left = maxf(start, minf(left, right - MESSAGE_MIN))
	message.position = Vector2(left, 1.0)
	message.size = Vector2(maxf(0.0, right - left), _room.size.y - 1.0)
