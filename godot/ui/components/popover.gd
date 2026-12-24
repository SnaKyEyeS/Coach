class_name Popover
extends Control
## A dialog above a darkened page, in the middle of the window, at most `width`
## wide. Escape and a click beside it close it.

## A click beside it; the shell closes it then.
signal close_requested
## It has been closed, however that came about.
signal closed

## The least room left above and below; a taller content scrolls.
const EDGE := 12.0

var _panel := PanelContainer.new()
var _scroll := ScrollContainer.new()
var _width := 960.0
## Keeps the content clear of the scroll bar while there is one.
var _gutter := MarginContainer.new()


func _init(content: Control, width := 960.0) -> void:
	_width = width
	set_anchors_preset(Control.PRESET_FULL_RECT)
	var scrim := Button.new()
	scrim.set_anchors_preset(Control.PRESET_FULL_RECT)
	scrim.focus_mode = Control.FOCUS_NONE
	var dim := ThemeBuilder.box(Tokens.c("scrim"), Color.TRANSPARENT, 0)
	for state in ["normal", "hover", "pressed"]:
		scrim.add_theme_stylebox_override(state, dim)
	scrim.pressed.connect(func() -> void: close_requested.emit())
	scrim.name = "Scrim"
	add_child(scrim)
	_panel.theme_type_variation = "Modal"
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.follow_focus = true
	_gutter.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.add_child(_gutter)
	_add(content)
	_panel.add_child(_scroll)
	_panel.name = "Panel"
	add_child(_panel)
	resized.connect(_place)


func _ready() -> void:
	_place.call_deferred()


func set_content(content: Control) -> void:
	UI.clear(_gutter)
	_add(content)
	_place.call_deferred()


func _add(content: Control) -> void:
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.minimum_size_changed.connect(_place)
	_gutter.add_child(content)


func panel_rect() -> Rect2:
	return _panel.get_rect()


func _place() -> void:
	if _gutter.get_child_count() == 0 or size.x <= 0:
		return
	var content: Control = _gutter.get_child(0)
	var wide := minf(_width, size.x * 0.94)
	var padding := _panel.get_theme_stylebox("panel").get_minimum_size().y
	var tall := content.get_combined_minimum_size().y + padding
	var high := minf(tall, size.y - 2.0 * EDGE)
	_panel.position = ((size - Vector2(wide, high)) / 2.0).round()
	_panel.size = Vector2(wide, high)
	_gutter.add_theme_constant_override("margin_right", 14 if tall > _panel.size.y else 0)
