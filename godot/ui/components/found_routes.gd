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
var _list: HangList
var _rows: MarginContainer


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
	return is_instance_valid(_list) and not _list.is_queued_for_deletion()


func open() -> void:
	_rows = MarginContainer.new()
	_list = HangList.new(self, _rows, WIDE, true)
	_list.name = "FoundList"
	add_child(_list)
	_fill()


func close() -> void:
	if is_open():
		_list.close()


func _fill() -> void:
	UI.clear(_rows)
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
	_rows.add_child(UI.margin(inside, 10, 8))
	# As tall as its files, up to a height; then they scroll.
	scroll.custom_minimum_size.y = minf(rows.get_combined_minimum_size().y, FILES)
	_list.place.call_deferred()


func _row(one: Dictionary) -> Control:
	var title := UI.label(str(one.name), "Lead")
	title.clip_text = true
	title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	title.tooltip_text = str(one.name)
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
