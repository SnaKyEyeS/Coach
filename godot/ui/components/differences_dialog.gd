class_name DifferencesDialog
extends Popover
## What is different at intervals.icu, one row each: what it is, how it is here
## and how it is there. One of the two is pressed to choose it, and pressed again
## to take that back; "Settle" at the foot does all that is chosen. The choices,
## every word and every command are the core's (`sync`). Nothing is written by
## choosing, and closing the list forgets what was chosen.
##
## No row changes its height, and nothing moves under the pointer: a row that is
## not asked any more keeps its place and says so, and after "Settle" the dialog
## keeps its size while rows are left.

const WIDE := 860.0
## The name's share of the width, each value having 1.
const NAME_SHARE := 1.1
const VALUE_HEIGHT := 48.0
const TICK := 16.0
## In a window narrower than this the name's column has room for every row's
## second line to be two, so that what is said there later makes no row taller.
const NARROW := 830.0
const TWO_LINES := 36.0


## The mark of the value that is chosen. It has its place also while it is not
## shown, so that choosing wraps no text anew.
class Tick:
	extends Control

	func _init(is_shown: bool) -> void:
		custom_minimum_size = Vector2(TICK, TICK)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER
		mouse_filter = Control.MOUSE_FILTER_IGNORE
		modulate.a = 1.0 if is_shown else 0.0

	func _draw() -> void:
		draw_polyline(PackedVector2Array([Vector2(2, 8), Vector2(6, 12), Vector2(14, 4)]),
			Tokens.c("accent"), 2.0, true)


var _shell: Shell
var _list := VBoxContainer.new()
var _foot := VBoxContainer.new()
## The rows in the order they came, by the difference's id.
var _order: Array[String] = []
## The difference as it was last told.
var _told := {}
## Settled here: its row leaves, unless it is asked about once more.
var _settled := {}
## "Settle" is on its way.
var _sending := false
## The core's sentence where a whole command was refused.
var _failure := ""
## The press under way is the second of a double click: it answers nothing.
var _is_second := false
## The row to show first and to outline.
var _at := ""


func _init(shell: Shell, at := "") -> void:
	_shell = shell
	_at = at
	_list.add_theme_constant_override("separation", 0)
	super(_list, WIDE)
	steady()
	set_head(_head())
	set_foot(_foot)
	# In another window there are other sizes.
	resized.connect(func() -> void:
		_list.custom_minimum_size.y = 0
		_make())
	tree_exiting.connect(_forget)
	name = "Differences"
	_make()


func _ready() -> void:
	super()
	_shell.core.changed.connect(_on_changed)
	if not _at.is_empty():
		_show_row()


## Once the rows have their places.
func _show_row() -> void:
	for i in 3:
		await get_tree().process_frame
	var row := _list.find_child(_row_name(_at), false, false) as Control
	if row and is_inside_tree():
		_scroll.ensure_control_visible(row)


func _forget() -> void:
	if _shell.is_ready_for_commands():
		_shell.core.send("forget_difference_choices")


func _on_changed(area: String) -> void:
	if area == "sync" and not is_queued_for_deletion():
		_make()


func _row_name(id: String) -> String:
	return "Row " + id.validate_node_name()


func _make() -> void:
	var sync := _shell.core.object("sync")
	var now := {}
	for one: Dictionary in sync.get("differences", []):
		var id := str(one.id)
		now[id] = one
		if not _order.has(id):
			_order.append(id)
		_told[id] = one
		if not _sending:
			_settled.erase(id)
	var held: KeptFocus.Held = KeptFocus.hold(self) if is_inside_tree() else null
	var scrolled := _scroll.scroll_vertical
	UI.clear(_list)
	UI.clear(_foot)
	var foot: Dictionary = sync.get("foot", {})
	var shown := _order.filter(func(id: String) -> bool: return now.has(id) or not _settled.has(id))
	# Nothing to settle, and nothing was here to say it of.
	if shown.is_empty():
		_list.custom_minimum_size.y = 0
		_list.add_child(UI.rule())
		_list.add_child(UI.margin(UI.paragraph(str(foot.get("line", "")), "", 1.35), 10, 14))
	else:
		_list.add_child(_columns(null, UI.caps("Here"), UI.caps("intervals.icu"), 6))
	for id: String in shown:
		_list.add_child(UI.rule())
		_list.add_child(_row(id, now.get(id)))
	# What is not among the rows, as nothing is answered about it here.
	for key: String in ["held_back_text", "refused_text"]:
		var words := Format.text(sync, key)
		if words:
			_list.add_child(UI.rule())
			_list.add_child(UI.margin(UI.paragraph(words, "SmallMuted", 1.4), 10, 8))
	if not shown.is_empty():
		_make_foot(foot)
	if held and not KeptFocus.give_back(self, held):
		_panel.grab_focus()
	_scroll.set_deferred("scroll_vertical", scrolled)


## The line that says what is chosen, and "Settle". The button stands at the
## top of it, so that it stays where it is when the line takes a second one.
func _make_foot(foot: Dictionary) -> void:
	_foot.add_child(UI.rule())
	var said := UI.vbox(4, [])
	var line := UI.paragraph(str(foot.get("line", "")), "Small", 1.35)
	line.name = "Line"
	line.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	said.add_child(line)
	if not _failure.is_empty():
		var why := UI.paragraph(_failure, "SmallMuted", 1.35)
		why.name = "Failure"
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		said.add_child(why)
	said.alignment = BoxContainer.ALIGNMENT_CENTER
	said.custom_minimum_size.y = Tokens.BAR_BUTTON
	var parts: Array = [UI.expand(said)]
	var offer: Variant = foot.get("settle")
	if offer != null:
		var refused: Variant = offer.get("refused_text")
		var button := UI.button(str(offer.label), "Primary", Callable(), Tokens.BAR_BUTTON)
		button.name = "Settle"
		button.custom_minimum_size.x = 110
		button.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		button.set_meta("focus_key", "differences settle")
		button.disabled = refused != null or _sending or not _shell.is_ready_for_commands()
		button.tooltip_text = "" if refused == null else str(refused)
		_watch_clicks(button)
		button.pressed.connect(_settle.bind(offer))
		parts.append(button)
	_foot.add_child(UI.margin(UI.hbox(16, parts), 10, 8, 10, 2))


func _head() -> Control:
	var title := UI.paragraph("Differences with intervals.icu", "Title", 1.2)
	var close := UI.icon_button("×", "Close", func() -> void: close_requested.emit(), 22)
	close.set_meta("focus_key", "differences close")
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.margin(UI.hbox(16, [UI.expand(title), close]), 10, 4)


## Three columns of the same widths in every row: what stands in them wraps and
## asks for no width.
func _columns(named: Control, here: Control, there: Control, down: int) -> Control:
	var cells: Array = []
	for one: Array in [[named, NAME_SHARE], [here, 1.0], [there, 1.0]]:
		var cell := VBoxContainer.new()
		cell.alignment = BoxContainer.ALIGNMENT_CENTER
		cell.custom_minimum_size.x = 20
		if one[0]:
			cell.add_child(one[0])
		cells.append(UI.expand(cell, one[1]))
	var columns := UI.hbox(8, cells)
	columns.name = "Columns"
	return UI.margin(columns, 10, down)


## The row of `id`: as the core tells it `now`, or, once it tells it no more, as
## it was.
func _row(id: String, now: Variant) -> Control:
	var difference: Dictionary = _told[id] if now == null else now
	# Gone while "Settle" is on its way: what became of it is not told yet.
	var is_gone := now == null and not _sending
	var title := UI.paragraph(str(difference.name), "Subtitle", 1.2)
	var second := " · ".join([Format.text(difference, "day_text"), str(difference.what_text)].filter(
		func(part: String) -> bool: return not part.is_empty()))
	var note := Format.text(difference, "note_text")
	if is_gone:
		note = Format.text(_shell.core.object("sync"), "gone_text")
	# What is said of it takes the place of the second line: the row stays as tall.
	# Smaller, so that two lines of it fit under the name.
	var under := UI.paragraph(second, "SmallMuted", 1.35) if note.is_empty() \
		else UI.paragraph(note, "TinyMuted", 1.2)
	under.name = "Under"
	if size.x < NARROW:
		under.custom_minimum_size.y = TWO_LINES
	if not note.is_empty() and not is_gone:
		under.add_theme_color_override("font_color", Tokens.c("warning"))
	var named := UI.vbox(3, [title, under])
	var row := PanelContainer.new()
	row.name = _row_name(id)
	var outline: StyleBox = ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("accent"), 8, 2) \
		if id == _at else StyleBoxEmpty.new()
	row.add_theme_stylebox_override("panel", ThemeBuilder.pad(outline, 0, 0))
	var is_open: bool = now != null and not _sending
	row.add_child(_columns(named, _value(id, "here", difference.here, is_open),
		_value(id, "there", difference.there, is_open), 6))
	return row


## One side of a row: a button that chooses it, with what it has and, under
## that, what choosing it means where the two will not be the same.
func _value(id: String, side: String, told: Dictionary, is_open: bool) -> Control:
	var chosen: bool = told.get("chosen", false)
	var offer: Dictionary = told.offer
	var button := Button.new()
	button.name = "Value"
	button.theme_type_variation = "ChoiceChosen" if chosen else "Choice"
	button.set_meta("focus_key", "differences %s %s" % [id, side])
	var refused: Variant = offer.get("refused_text")
	button.disabled = not is_open or refused != null or not _shell.is_ready_for_commands()
	button.tooltip_text = str(offer.label) if refused == null else str(refused)
	_watch_clicks(button)
	button.pressed.connect(_choose.bind(offer))
	var text := UI.paragraph(str(told.text), "", 1.2)
	text.name = "Text"
	var words := UI.vbox(1, [text])
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	var caption := str(told.get("caption", ""))
	if not caption.is_empty():
		var meaning := UI.paragraph(caption, "TinyMuted", 1.2)
		meaning.name = "Caption"
		words.add_child(meaning)
	var tick := Tick.new(chosen)
	tick.name = "Tick"
	var inside := UI.margin(UI.hbox(8, [UI.expand(words), tick]), 12, 4)
	for one: Control in [inside] + inside.find_children("*", "Control", true, false):
		one.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var cell := MarginContainer.new()
	cell.custom_minimum_size.y = VALUE_HEIGHT
	cell.add_child(button)
	cell.add_child(inside)
	return cell


func _watch_clicks(button: Button) -> void:
	button.gui_input.connect(func(event: InputEvent) -> void:
		if event is InputEventMouseButton and (event as InputEventMouseButton).pressed:
			_is_second = (event as InputEventMouseButton).double_click
		elif event is InputEventKey:
			_is_second = false)


## Chooses a value, or takes the choice back, as the core offered it.
func _choose(offer: Dictionary) -> void:
	if _is_second:
		return
	stay()
	_failure = ""
	var result: Dictionary = await _shell.core.send(offer.command)
	if not result.get("ok", false):
		_say(result)


## Sends what is chosen, as it was shown.
func _settle(offer: Dictionary) -> void:
	if _is_second or _sending:
		return
	stay()
	_failure = ""
	_sending = true
	# Rows that leave take nothing from under the pointer.
	_list.custom_minimum_size.y = _list.size.y
	_make()
	var result: Dictionary = await _shell.core.send(offer.command)
	_sending = false
	if result.get("ok", false):
		var answer: Variant = result.get("answer")
		if answer is Dictionary:
			for one: Dictionary in answer.get("settled", []):
				if one.get("refused_text") == null:
					_settled[str(one.id)] = true
		_make()
	else:
		_say(result)


func _say(result: Dictionary) -> void:
	var failure: Dictionary = result.get("failure", {})
	_failure = str(failure.get("message", CoreProxy.REFUSED))
	_make()
