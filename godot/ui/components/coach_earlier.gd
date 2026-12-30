class_name CoachEarlier
extends VBoxContainer
## The drawer's list of earlier conversations, under the headings the core gives
## them, and the way to a new one. A row's bin deletes it, after asking.

signal chosen(id: String)
signal new_wanted
signal delete_wanted(id: String)
## A question to hang under `corner`, and its end.
signal menu_wanted(content: Control, corner: Vector2)
signal menu_done

const ROW_HEIGHT := 34
## The least room for the day at a row's end.
const DAY_WIDTH := 72

var _chat: CoachChat
var _list := VBoxContainer.new()
var _new: Button
var _shape := ""


func _init(chat: CoachChat) -> void:
	_chat = chat
	name = "Earlier"
	size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_theme_constant_override("separation", 0)
	_list.add_theme_constant_override("separation", 2)
	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var inner := UI.margin(_list, 10, 14)
	inner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(inner)
	ShownRings.on(scroll)
	_new = UI.button("New conversation", "", func() -> void: new_wanted.emit(), 32)
	add_child(scroll)
	add_child(UI.rule())
	add_child(UI.margin(_new, 12, 12))


## Brings it up to the chat; the keyboard stays where it was if that is still
## there.
func refresh() -> void:
	_new.disabled = _chat.holds()
	var shape := str([_chat.conversations, _chat.has_conversations, _chat.shown_conversation(),
		_chat.answering_conversation(), _chat.is_available()])
	if shape == _shape:
		return
	_shape = shape
	var held := KeptFocus.hold(self)
	UI.clear(_list)
	if not _chat.is_available():
		_say("Connecting to Coach…")
	elif _chat.has_conversations and _chat.conversations.is_empty():
		_say("No earlier conversations.")
	var group := ""
	for line: Dictionary in _chat.conversations:
		var heading := str(line.get("group_text", ""))
		if heading != group:
			_list.add_child(UI.margin(UI.caps(heading), 8, 0 if group.is_empty() else 12, 8, 4))
			group = heading
		var id := str(line.id)
		var row := Row.new(line, id == _chat.shown_conversation())
		# The chat refuses it while it is answering in it.
		if id == _chat.answering_conversation():
			row.bin.disabled = true
			row.bin.tooltip_text = "The coach is still answering in it."
		row.chosen.connect(func() -> void: chosen.emit(id))
		row.bin.pressed.connect(func() -> void: _ask(row, line))
		_list.add_child(row)
	KeptFocus.give_back(self, held)


## Made anew in the colours of the theme.
func restyle() -> void:
	_shape = ""


func _say(words: String) -> void:
	_list.add_child(UI.margin(UI.paragraph(words, "Muted"), 8, 0))


func _ask(row: Row, line: Dictionary) -> void:
	var id := str(line.id)
	var offer := CoreTypes.Offer.new({"action": CoreTypes.Action.DELETE, "label": "Delete",
		"command": {"delete": id}, "confirm_text": str(line.get("delete_confirm_text", "")),
		"refused_text": null, "about_text": null, "is_advised": false, "is_chosen": false})
	var question := OfferMenu.question(offer)
	question.picked.connect(func(_command: Variant) -> void:
		menu_done.emit()
		delete_wanted.emit(id))
	question.declined.connect(func() -> void: menu_done.emit())
	var at := row.bin.get_global_rect()
	menu_wanted.emit(question, Vector2(at.end.x, at.end.y))


## One conversation: its title, cut with an ellipsis, and the day, in whose place
## the bin shows under the pointer or with the keyboard.
class Row extends Control:
	signal chosen

	const BIN_EXTENT := Vector2(36, 27)

	var bin: BinButton
	var _title: Button
	var _day: Label
	var _current := false
	var _active := false

	func _init(line: Dictionary, current: bool) -> void:
		_current = current
		var id := str(line.id)
		_title = UI.button(str(line.title), "Quiet", func() -> void: chosen.emit(), 0)
		_title.set_meta("focus_key", "conversation " + id)
		_title.alignment = HORIZONTAL_ALIGNMENT_LEFT
		_title.clip_text = true
		_title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		_title.tooltip_text = str(line.title)
		_title.add_theme_color_override("font_color", Tokens.c("text"))
		for state in ["normal", "hover", "pressed", "hover_pressed"]:
			var box := StyleBoxEmpty.new()
			box.content_margin_left = 8
			_title.add_theme_stylebox_override(state, box)
		_day = UI.label(str(line.get("day_text", "")), "SmallMuted")
		_day.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		_day.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		_day.mouse_filter = Control.MOUSE_FILTER_IGNORE
		bin = BinButton.new(BIN_EXTENT)
		bin.set_meta("focus_key", "delete " + id)
		bin.accessibility_name = "Delete: " + str(line.title)
		for one: Control in [_title, _day, bin]:
			add_child(one)
		custom_minimum_size.y = ROW_HEIGHT
		size_flags_horizontal = Control.SIZE_EXPAND_FILL
		for one: Control in [self, _title, bin]:
			one.mouse_entered.connect(_look_later)
			one.mouse_exited.connect(_look_later)
			one.focus_entered.connect(_look_later)
			one.focus_exited.connect(_look_later)
		resized.connect(_place)

	func _ready() -> void:
		_place()
		_look()

	func _place() -> void:
		var font := _day.get_theme_font("font")
		var wide := maxf(DAY_WIDTH, ceilf(font.get_string_size(_day.text, HORIZONTAL_ALIGNMENT_LEFT, -1,
			_day.get_theme_font_size("font_size")).x) + 4.0)
		_title.position = Vector2.ZERO
		_title.size = Vector2(maxf(0.0, size.x - wide - 16.0), size.y)
		_day.position = Vector2(size.x - wide - 8.0, 0)
		_day.size = Vector2(wide, size.y)
		var button := bin.get_combined_minimum_size()
		bin.position = Vector2(size.x - button.x - 2.0, (size.y - button.y) / 2.0).round()
		bin.size = button

	func _look_later() -> void:
		_look.call_deferred()

	func _look() -> void:
		if not is_inside_tree():
			return
		_active = _title.has_focus(true) or bin.has_focus(true) \
			or get_global_rect().has_point(get_global_mouse_position())
		_day.visible = not _active
		# Unseen it can still be reached with Tab.
		bin.modulate.a = 1.0 if _active else 0.0
		queue_redraw()

	func is_active() -> bool:
		return _active

	func _draw() -> void:
		if _active:
			draw_style_box(ThemeBuilder.box(Color(Tokens.c("text"), 0.06), Color.TRANSPARENT, 6),
				Rect2(Vector2.ZERO, size))
		if _current:
			draw_style_box(ThemeBuilder.box(Tokens.c("accent"), Color.TRANSPARENT, 1),
				Rect2(0, 8, 2, size.y - 16))
