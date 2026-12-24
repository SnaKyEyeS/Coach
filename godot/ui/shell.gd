class_name Shell
extends Control
## The window's content: the top bar, the screen, the device bar, and what lies
## above them. It owns navigation, the theme, the zoom and the keys that work
## everywhere. It does not know its window: `main.gd` (or a capture) scales it.

signal zoom_wanted(factor: float)
## Told before the screen named is made: whatever must give way to it does now.
signal going(to: String)

const SCREENS := {
	"home": "res://ui/screens/home/home_screen.gd",
	"start": "res://ui/screens/start/start_screen.gd",
	"rider": "res://ui/screens/rider/rider_screen.gd",
	"ride": "res://ui/screens/ride/ride_screen.gd",
	"recover": "res://ui/screens/recover/recover_screen.gd",
	"workouts": "res://ui/screens/placeholder_screen.gd",
	"devices": "res://ui/screens/devices/devices_screen.gd",
	"settings": "res://ui/screens/settings/settings_screen.gd",
}
## Screens without the top bar and the device bar.
const FULL := ["ride"]
## In a window lower than this (design pixels) the device bar gives its room to
## the screen; the devices are still shown before a ride.
const SHORT := 560.0

var core: CoreProxy
var chat: CoachChat
var screen: Screen
var screen_name := ""
var popover: Popover
## Forces dark or light whatever the settings say (captures).
var forced_theme := ""

## The 3D world behind the ride screen, while there is one.
var world: WorldSlot
## The one slot, kept from the first world on (see `WorldSlot`).
var _slot: WorldSlot
var _args := {}
var _back := ColorRect.new()
var _top := VBoxContainer.new()
var _banner := VBoxContainer.new()
var _body := MarginContainer.new()
## What is being got ready behind the screens, in a line above the device bar.
var _preparing := Label.new()
var _preparing_box := MarginContainer.new()
var _foot := VBoxContainer.new()
var _layers := Control.new()
var _failure := ""
var _short := false


func _init(with_core: CoreProxy, with_chat: CoachChat) -> void:
	core = with_core
	chat = with_chat
	set_anchors_preset(Control.PRESET_FULL_RECT)
	_back.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(_back)
	_preparing.theme_type_variation = "SmallMuted"
	_preparing.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_preparing_box.add_theme_constant_override("margin_left", 24)
	_preparing_box.add_theme_constant_override("margin_bottom", 6)
	_preparing_box.add_child(_preparing)
	_preparing_box.visible = false
	var column := UI.vbox(0, [_top, _banner, _body, _preparing_box, _foot])
	column.set_anchors_preset(Control.PRESET_FULL_RECT)
	_body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(column)
	_layers.set_anchors_preset(Control.PRESET_FULL_RECT)
	_layers.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_layers)


func _ready() -> void:
	core.changed.connect(_on_changed)
	core.connection_changed.connect(_on_connection)
	core.failed.connect(_on_failure)
	DisplayServer.set_system_theme_change_callback(_apply_theme)
	resized.connect(_on_resized)
	_apply_zoom()
	screen_name = "home"
	_apply_theme()
	_follow_ride()


func setting(key: String, otherwise: Variant) -> Variant:
	for item in core.object("settings").get("items", []):
		if item.key == key:
			return item.value
	return otherwise


## Shows a screen.
func go(to: String, args := {}) -> void:
	# An interrupted ride is decided on before the calendar.
	if to in ["home", "recover"]:
		to = "recover" if _is_interrupted() else "home"
	close_popover()
	going.emit(to)
	screen_name = to
	_args = args
	if to != "ride":
		release_world()
	if screen:
		screen.get_parent().remove_child(screen)
		screen.queue_free()
	screen = (load(SCREENS[to]) as GDScript).new()
	screen.setup(core, self, args)
	screen.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_body.add_child(screen)
	refresh_chrome()


## The world of the ride, behind everything but the plain background. It stays
## while the ride screen is made anew.
func world_for(id: String, title: String, quality := "") -> WorldSlot:
	if not _slot:
		_slot = WorldSlot.new()
		add_child(_slot)
		move_child(_slot, _back.get_index() + 1)
	world = _slot
	world.quality = quality
	world.visible = true
	world.show_world(id, title)
	return world


func release_world() -> void:
	if world:
		world.release()
		world.visible = false
		world = null


func _is_interrupted() -> bool:
	return not core.object("launch").get("unfinished", []).is_empty()


## The top bar, the banner and the device bar.
func refresh_chrome() -> void:
	if not screen:
		return
	var full := screen_name in FULL
	UI.clear(_top)
	UI.clear(_foot)
	_preparing_box.visible = not _preparing.text.is_empty() and not full
	if not full:
		var bar := TopBar.new(screen_name, screen.top_bar_extra())
		bar.chosen.connect(func(to: String) -> void: go(to))
		_top.add_child(bar)
		_add_status()
	_refresh_banner()


func _add_status() -> void:
	_short = size.y < SHORT
	if not _short:
		_foot.add_child(DeviceStatus.new(core.object("devices"), core.object("sync")))


func _on_resized() -> void:
	if (size.y < SHORT) != _short and screen:
		refresh_chrome()


func open_popover(layer: Popover) -> void:
	if popover:
		_layers.remove_child(popover)
		popover.queue_free()
	popover = layer
	layer.close_requested.connect(close_popover)
	_layers.add_child(layer)


func close_popover() -> void:
	if popover:
		var was := popover
		popover = null
		was.closed.emit()
		_layers.remove_child(was)
		was.queue_free()


## `text` empty takes the line away. Not over a ride.
func say_preparing(text: String) -> void:
	_preparing.text = text
	_preparing_box.visible = not text.is_empty() and not screen_name in FULL


## Whether the core can be asked for anything now.
func is_ready_for_commands() -> bool:
	return core.status() == "ready"


func _refresh_banner() -> void:
	UI.clear(_banner)
	var text := ""
	match core.status():
		"connecting":
			text = "Connecting to the core…"
		"lost":
			text = "Connection to the core lost. Trying again…  What is shown may be out of date."
		"version_mismatch":
			text = "This interface and the core are of different versions. Restart Coach."
	if screen_name == "ride":
		return  # The ride screen says it in its own words.
	if text.is_empty():
		text = _failure
	if text.is_empty():
		return
	var label := UI.paragraph(text, "", 1.3)
	var banner := UI.panel("Banner", label)
	_banner.add_child(UI.margin(banner, 24, 10, 24, 0))


func _on_connection(_status: String) -> void:
	refresh_chrome()
	if screen:
		screen.queue_refresh()


func _on_failure(message: String) -> void:
	_failure = message
	_refresh_banner()
	get_tree().create_timer(6.0).timeout.connect(func() -> void:
		if _failure == message:
			_failure = ""
			_refresh_banner())


func _on_changed(area: String) -> void:
	match area:
		"settings":
			_apply_zoom()
			if _wanted_dark() != Tokens.dark:
				_apply_theme()
		"devices", "sync":
			if not screen_name in FULL:
				UI.clear(_foot)
				_add_status()
		"ride":
			_follow_ride()
		"launch":
			if (screen_name == "home" and _is_interrupted()) \
					or (screen_name == "recover" and not _is_interrupted()):
				go("home")


## The ride decides which screen there is while it lasts.
func _follow_ride() -> void:
	var stage: Variant = core.content("ride")
	var riding: bool = stage is String and stage in ["starting", "riding", "ending"]
	var over: bool = stage is Dictionary and stage.has("over")
	if (riding or over) and screen_name != "ride":
		go("ride")
	elif stage is String and stage == "idle" and screen_name == "ride":
		go("home")


func _wanted_dark() -> bool:
	var choice := forced_theme if forced_theme else str(setting("interface.theme", "system"))
	if choice == "system":
		return DisplayServer.is_dark_mode() if DisplayServer.is_dark_mode_supported() else true
	return choice == "dark"


func _apply_theme() -> void:
	Tokens.dark = _wanted_dark()
	theme = ThemeBuilder.build()
	_back.color = Tokens.c("bg")
	RenderingServer.set_default_clear_color(Tokens.c("bg"))
	go(screen_name, _args)


func zoom_percent() -> int:
	return clampi(int(setting("interface.zoom", 100)), Tokens.ZOOM_RANGE.x, Tokens.ZOOM_RANGE.y)


func _apply_zoom() -> void:
	zoom_wanted.emit(zoom_percent() / 100.0)


func _zoom(step: String) -> void:
	# The core keeps the size; at the ends of what the layouts hold it stays.
	var now := int(setting("interface.zoom", 100))
	if (step == "in" and now >= Tokens.ZOOM_RANGE.y) or (step == "out" and now <= Tokens.ZOOM_RANGE.x):
		return
	core.act("zoom", {"zoom": step})


func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed:
		return
	if key.ctrl_pressed:
		match key.keycode:
			KEY_PLUS, KEY_EQUAL, KEY_KP_ADD:
				_zoom("in")
			KEY_MINUS, KEY_KP_SUBTRACT:
				_zoom("out")
			KEY_0, KEY_KP_0:
				_zoom("reset")
			_:
				return
	elif key.keycode == KEY_ESCAPE and not key.echo:
		if popover:
			close_popover()
		elif screen:
			screen.escape()
	elif screen_name == "ride" and screen.handle_key(key):
		pass
	elif key.keycode == KEY_TAB and get_viewport().gui_get_focus_owner() == null:
		var first := _first_focusable(popover if popover else self)
		if first:
			first.grab_focus()
	else:
		return
	get_viewport().set_input_as_handled()


func _first_focusable(under: Node) -> Control:
	for node in under.find_children("*", "Control", true, false):
		if node.focus_mode == Control.FOCUS_ALL and node.is_visible_in_tree():
			return node
	return null
