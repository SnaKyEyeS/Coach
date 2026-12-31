class_name LinkCard
extends PanelContainer
## The question whether rides from files were planned sessions: a card that lies
## over the page at its bottom right and moves nothing. The words, the ticks, the
## count and the commands are the core's (`link_question`); this only draws them
## and sends them as they are.

## An offer's command, to be sent as it is.
signal command_wanted(command: Variant)

const ONE_WIDE := 316.0
const SEVERAL_WIDE := 416.0
## The most of the window's height the card takes; its rows scroll then.
const MOST_HIGH := 0.34
const ROW_HIGH := 36.0

## What is drawn; {} while there is no question.
var _question := {}
var _rows: ScrollContainer
var _list: VBoxContainer
var _most := 0.0


func _init() -> void:
	name = "LinkCard"
	visible = false


## Draws `question`, or nothing if it is empty. It is made anew only when it has
## changed, so that the keyboard keeps its place.
func show_question(question: Dictionary) -> void:
	if question == _question:
		return
	var kept := KeptFocus.mark(self) if is_inside_tree() else null
	_question = question.duplicate(true)
	_build()
	if kept:
		KeptFocus.give_back(self, kept)


func has_question() -> bool:
	return not _question.is_empty()


## The window it lies in is so high: the rows take no more than leaves the card
## its share of it.
func fit(height: float) -> void:
	_most = height * MOST_HIGH
	_fit_rows()


## Again when the theme changes.
func restyle() -> void:
	_build()


func _build() -> void:
	UI.clear(self)
	_rows = null
	_list = null
	if _question.is_empty():
		reset_size()
		return
	var style := ThemeBuilder.box(Tokens.c("card"), Tokens.c("line_strong"), 10)
	style.shadow_color = Color(0, 0, 0, 0.25)
	style.shadow_size = 14
	style.shadow_offset = Vector2(0, 4)
	add_theme_stylebox_override("panel", ThemeBuilder.pad(style, 15, 13))
	var rows: Array = _question.get("rows", [])
	custom_minimum_size.x = ONE_WIDE if rows.is_empty() else SEVERAL_WIDE
	var put_off: Dictionary = _question.put_off
	var away := UI.icon_button("×", str(put_off.label),
		func() -> void: command_wanted.emit(put_off.command))
	away.custom_minimum_size = Vector2(24, 24)
	away.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	away.name = "PutOff"
	var words := UI.vbox(6, [])
	var caption := Format.text(_question, "caption_text")
	if caption:
		words.add_child(UI.paragraph(caption, "SmallMuted", 1.3))
	words.add_child(UI.paragraph(str(_question.title_text), "Subtitle", 1.25))
	UI.expand(words)
	var box := UI.vbox(12, [UI.hbox(8, [words, away])])
	if not rows.is_empty():
		_list = UI.vbox(0, [])
		for row: Dictionary in rows:
			_list.add_child(UI.rule())
			_list.add_child(_row(row))
		_list.add_child(UI.rule())
		_rows = UI.scroll(_list)
		box.add_child(_rows)
	var buttons: Array = [_button(_question.link, "Primary")]
	if _question.get("refuse") != null:
		buttons.append(_button(_question.refuse, ""))
	box.add_child(UI.hbox(8, buttons))
	add_child(box)
	_fit_rows()
	reset_size()


func _button(offer: Dictionary, variation: String) -> Button:
	var node := UI.button(str(offer.label), variation,
		func() -> void: command_wanted.emit(offer.command), 32)
	node.custom_minimum_size.x = 80 if variation == "Primary" else 64
	return node


## A tick, which ride, which session: the whole line ticks.
func _row(row: Dictionary) -> Control:
	var tick: Dictionary = row.tick
	var box := CheckBox.new()
	box.button_pressed = bool(row.is_ticked)
	box.focus_mode = Control.FOCUS_ALL
	box.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	box.set_meta("focus_key", "link %s" % row.ride)
	box.accessibility_name = "%s, %s" % [row.ride_text, row.session_text]
	box.custom_minimum_size.y = ROW_HIGH
	box.pressed.connect(func() -> void: command_wanted.emit(tick.command))
	var ride := UI.label(str(row.ride_text), "Small" if row.is_ticked else "SmallMuted")
	ride.custom_minimum_size.x = 138
	var session := UI.label(str(row.session_text), "Small" if row.is_ticked else "SmallMuted")
	session.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	session.clip_text = true
	session.tooltip_text = str(row.session_text)
	session.mouse_filter = Control.MOUSE_FILTER_PASS
	UI.expand(session)
	for word: Label in [ride, session]:
		word.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var line := UI.hbox(10, [box, ride, session])
	line.mouse_filter = Control.MOUSE_FILTER_STOP
	line.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	ride.mouse_filter = Control.MOUSE_FILTER_PASS
	line.gui_input.connect(func(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT:
			command_wanted.emit(tick.command))
	return line


func _fit_rows() -> void:
	if _rows == null:
		return
	var all := _list.get_combined_minimum_size().y
	# What stands around the rows: the title, the button and the padding.
	var others := 130.0
	_rows.custom_minimum_size.y = minf(all, maxf(_most - others, ROW_HIGH * 2.0))
	reset_size()
