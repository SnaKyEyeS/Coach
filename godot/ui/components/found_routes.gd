class_name FoundRoutes
extends Button
## What has turned up in the folder the rider has watched, as a slim line: the
## core's sentence. Pressed, a small list lies over the dialog, each file with
## the core's offers. It lies over the rest and in a room that is always there,
## so nothing moves when it appears or goes. Reads `found_routes`.

const WIDE := 440.0
## The tallest the files get before they scroll.
const FILES := 300.0

var core: CoreProxy
## Whether this is a place for them: routes taken in from there have no world.
var wanted := true:
	set(value):
		wanted = value
		if is_node_ready():
			_say()
var _shade: Button
var _list: PanelContainer


func _init(from: CoreProxy) -> void:
	core = from
	name = "Found"
	theme_type_variation = "Quiet"
	custom_minimum_size.y = 28
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	add_theme_color_override("font_color", Tokens.c("accent"))
	pressed.connect(func() -> void:
		if is_open():
			close()
		else:
			open())


func _ready() -> void:
	core.changed.connect(_on_changed)
	_say()


func _on_changed(area: String) -> void:
	if area == "found_routes":
		_say()


func _found() -> Dictionary:
	return core.object("found_routes")


func _say() -> void:
	var words := Format.text(_found(), "waiting_text")
	text = words
	visible = wanted and not words.is_empty()
	if not visible:
		close()
	elif is_open():
		_fill()


func is_open() -> bool:
	return _list != null


func open() -> void:
	# What lies beside the list closes it.
	_shade = Button.new()
	_shade.name = "Beside"
	_shade.top_level = true
	_shade.focus_mode = Control.FOCUS_NONE
	for state in ["normal", "hover", "pressed"]:
		_shade.add_theme_stylebox_override(state, StyleBoxEmpty.new())
	_shade.pressed.connect(close)
	add_child(_shade)
	_shade.position = Vector2.ZERO
	_shade.size = get_viewport_rect().size
	_list = PanelContainer.new()
	_list.name = "FoundList"
	_list.theme_type_variation = "PopMenu"
	_list.top_level = true
	_list.custom_minimum_size.x = WIDE
	add_child(_list)
	_fill()


func close() -> void:
	if not is_open():
		return
	remove_child(_shade)
	_shade.queue_free()
	_shade = null
	remove_child(_list)
	_list.queue_free()
	_list = null


func _fill() -> void:
	UI.clear(_list)
	var found := _found()
	var rows := UI.vbox(10)
	for one: Dictionary in found.get("arrived", []) + found.get("there_already", []):
		rows.add_child(_row(one))
	var scroll := UI.scroll(rows)
	var inside := UI.vbox(10, [scroll])
	var rest: Variant = found.get("put_away")
	if rest != null:
		var all := _button(rest)
		all.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		inside.add_child(UI.hbox(10, [all, UI.label(Format.text(rest, "about_text"), "TinyMuted")]))
	_list.add_child(UI.margin(inside, 10, 8))
	# As tall as its files, up to a height; then they scroll.
	scroll.custom_minimum_size.y = minf(rows.get_combined_minimum_size().y, FILES)
	_place.call_deferred()


func _row(one: Dictionary) -> Control:
	var title := UI.label(str(one.name), "Lead")
	title.clip_text = true
	title.tooltip_text = str(one.file_name)
	title.mouse_filter = Control.MOUSE_FILTER_STOP
	title.add_theme_font_size_override("font_size", Tokens.size("body"))
	var words := UI.vbox(1, [title,
		UI.label("%s · %s" % [one.length_text, one.ascent_text], "SmallMuted")])
	var row := UI.hbox(8, [UI.expand(words)])
	for offer: Dictionary in one.offers:
		var button := _button(offer)
		button.name = "%s %s" % [offer.action, one.id]
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(button)
	return row


func _button(offer: Dictionary) -> Button:
	var button := UI.button(str(offer.label),
		"" if offer.action == CoreTypes.Action.IMPORT else "Quiet", _take.bind(offer.command), 28)
	button.disabled = offer.refused_text != null
	button.tooltip_text = Format.text(offer, "refused_text")
	return button


func _take(command: Variant) -> void:
	var proxy := core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))


func _place() -> void:
	if not is_open():
		return
	_list.reset_size()
	var screen := get_viewport_rect().size
	var at := global_position + Vector2(0, size.y + 4)
	_list.position = Vector2(clampf(at.x, 8.0, maxf(screen.x - _list.size.x - 8.0, 8.0)), at.y)
