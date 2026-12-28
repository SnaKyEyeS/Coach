class_name StepList
extends VBoxContainer
## The steps and repeats of the draft as slim rows. A repeat's steps stand
## indented under its row, beside a bracket. A row is pressed to choose it and
## dragged by its grip to another place; Delete removes the chosen step, Alt
## with the arrows moves a row, and "…" has what else can be done with it.

## `change` is one of the draft's changes.
signal changed(change: Variant)
## The "…" of a row was pressed.
signal menu_wanted(offers: Array[CoreTypes.Offer], at: Vector2)

const ROW := 32.0
const INDENT := 18.0
## The part of a row from its left in which it is taken hold of.
const GRIP_WIDE := 22.0
const SLACK := 4.0

var _rows: Array = []
var _enabled := true
## {id, pressed} while a row is held by its grip; {is_moved} once it moves.
var _held := {}
## Where it would go: {before, into, y, x, text}.
var _drop := {}
## The insertion line and its words, above the rows.
var _over := Control.new()


func _init() -> void:
	add_theme_constant_override("separation", 2)
	_over.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_over.draw.connect(_draw_drop)
	add_child(_over, false, Node.INTERNAL_MODE_BACK)
	sort_children.connect(func() -> void:
		_over.position = Vector2.ZERO
		_over.size = size
		queue_redraw())
	draw.connect(_draw_brackets)


## Makes the rows anew if they say something else than before.
func show_rows(rows: Array[CoreTypes.Row], enabled: bool) -> void:
	var said := rows.map(func(row: CoreTypes.Row) -> Dictionary: return row.raw)
	if said == _rows and enabled == _enabled:
		return
	_rows = said.duplicate(true)
	_enabled = enabled
	_held = {}
	_drop = {}
	UI.clear(self)
	for row in rows:
		add_child(UI.margin(_row(row), int(INDENT) * row.depth, 0, 0, 0))
	queue_redraw()
	_over.queue_redraw()


## The row's button, by the step's or repeat's number.
func row_of(id: int) -> Button:
	for holder in get_children():
		var button := holder.get_child(0) as Button
		if int(button.get_meta("id")) == id:
			return button
	return null


func is_carrying() -> bool:
	return not _held.is_empty() and _held.is_moved


## Lets the carried row go back.
func give_up() -> void:
	var id: Variant = _held.get("id")
	_held = {}
	_drop = {}
	if id != null and row_of(id):
		row_of(id).modulate.a = 1.0
	_over.queue_redraw()


func _row(row: CoreTypes.Row) -> Button:
	var button := Button.new()
	button.theme_type_variation = "StepRowChosen" if row.is_chosen else "StepRow"
	button.custom_minimum_size.y = ROW
	button.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	button.set_meta("id", row.id)
	button.set_meta("focus_key", "row %d" % row.id)
	button.accessibility_name = "%s %s %s" % [row.length_text, row.target_text, row.cue]
	button.disabled = not _enabled
	button.pressed.connect(func() -> void:
		if not is_carrying():
			changed.emit({"choose": row.id}))
	button.gui_input.connect(_on_row_input.bind(row, button))
	var line := UI.hbox(8)
	line.mouse_filter = Control.MOUSE_FILTER_IGNORE
	line.set_anchors_preset(Control.PRESET_FULL_RECT)
	line.offset_left = 4
	line.offset_right = -4
	var grip := Control.new()
	grip.custom_minimum_size = Vector2(12, ROW)
	grip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	grip.draw.connect(func() -> void:
		for column in 2:
			for dot in 3:
				grip.draw_circle(Vector2(3 + 5 * column, ROW / 2.0 - 5 + 5 * dot), 1.6, Tokens.c("muted"),
					true, -1.0, true))
	line.add_child(grip)
	var is_repeat := row.kind == CoreTypes.RowKind.REPEAT
	if not is_repeat:
		var bar := ColorRect.new()
		bar.color = Tokens.c("muted") if row.is_free else Tokens.zone(row.zone)
		bar.custom_minimum_size = Vector2(5, 18)
		bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
		line.add_child(bar)
	line.add_child(_word(row.length_text, "", 0 if is_repeat else 70, row.is_length_wrong))
	if is_repeat:
		line.add_child(UI.expand(_word(row.target_text, "SmallMuted", 0, row.is_wrong)))
	else:
		line.add_child(_word(row.target_text, "", 86, row.is_target_wrong))
		var cue := _word(row.cue, "SmallMuted", 0, false)
		cue.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		cue.custom_minimum_size.x = 20
		line.add_child(UI.expand(cue))
		if row.cadence_text != null:
			line.add_child(_word(str(row.cadence_text), "SmallMuted", 0, false))
	var more := UI.button("…", "Quiet", Callable(), ROW - 4)
	more.name = "More"
	more.custom_minimum_size.x = 28
	more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	more.accessibility_name = "More: " + button.accessibility_name
	more.tooltip_text = "More"
	more.set_meta("focus_key", "more %d" % row.id)
	more.disabled = not _enabled
	more.pressed.connect(func() -> void:
		menu_wanted.emit(row.offers, more.get_global_rect().end))
	line.add_child(more)
	button.add_child(line)
	return button


static func _word(text: String, variation: String, wide: int, is_wrong: bool) -> Label:
	var word := UI.label(text, variation)
	word.mouse_filter = Control.MOUSE_FILTER_IGNORE
	word.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	word.custom_minimum_size.x = wide
	if is_wrong:
		word.add_theme_color_override("font_color", Tokens.c("warning"))
	return word


func _on_row_input(event: InputEvent, row: CoreTypes.Row, button: Button) -> void:
	var key := event as InputEventKey
	if key and key.pressed:
		if key.keycode == KEY_DELETE and row.is_chosen and row.kind == CoreTypes.RowKind.STEP:
			changed.emit({"remove": row.id})
			button.accept_event()
		elif key.alt_pressed and key.keycode in [KEY_UP, KEY_DOWN]:
			changed.emit({"nudge": {"id": row.id, "down": key.keycode == KEY_DOWN}})
			button.accept_event()
		return
	var mouse := event as InputEventMouseButton
	if mouse and mouse.button_index == MOUSE_BUTTON_LEFT:
		if mouse.pressed and mouse.position.x <= GRIP_WIDE:
			_held = {"id": row.id, "pressed": mouse.global_position, "is_moved": false}
		elif not mouse.pressed and is_carrying():
			var drop := _drop
			give_up()
			if not drop.is_empty():
				changed.emit({"carry": {"id": row.id, "before": drop.before, "into": drop.into}})
			button.accept_event()
		elif not mouse.pressed:
			_held = {}
		return
	var motion := event as InputEventMouseMotion
	if motion and not _held.is_empty():
		if not is_carrying() and motion.global_position.distance_to(_held.pressed) < SLACK:
			return
		_held.is_moved = true
		button.modulate.a = 0.35
		_drop = drop_at(get_global_transform().affine_inverse() * motion.global_position, row.id)
		_over.queue_redraw()


## Where the carried row would go from here; {} for nowhere: beside the list, or
## in itself.
func drop_at(at: Vector2, carried: int) -> Dictionary:
	if at.x < -40.0 or at.x > size.x + 40.0 or at.y < -ROW or at.y > size.y + ROW:
		return {}
	var index := 0
	for holder: Control in get_children():
		if at.y < holder.position.y + holder.size.y / 2.0:
			break
		index += 1
	var above: Dictionary = _rows[index - 1] if index > 0 else {}
	var below: Dictionary = _rows[index] if index < _rows.size() else {}
	var before: Variant = null
	var into: Variant = null
	var depth := 0
	# Past the last step of a repeat, the pointer's indent says whether it
	# stays in it.
	var deepest := 0
	if not above.is_empty():
		deepest = int(above.depth) + (1 if above.kind == CoreTypes.RowKind.REPEAT else 0)
	var least: int = 0 if below.is_empty() else int(below.depth)
	depth = clampi(int(at.x / INDENT), least, maxi(least, deepest))
	if not below.is_empty() and int(below.depth) == depth:
		before = int(below.id)
	elif depth > 0:
		# At the end of the repeat of that depth: the one that holds what is above.
		var holder := above
		while not holder.is_empty() and int(holder.depth) >= depth:
			holder = _by_id(holder.parent_id)
		if not holder.is_empty() and int(holder.depth) == depth - 1 \
				and holder.kind == CoreTypes.RowKind.REPEAT:
			into = int(holder.id)
		else:
			into = int(above.id)
	else:
		# Before the next one of the list itself, or at its end.
		for later in range(index, _rows.size()):
			if int(_rows[later].depth) == 0:
				before = int(_rows[later].id)
				break
	if _is_within(before, carried) or _is_within(into, carried):
		return {}
	var y := size.y if index >= get_child_count() else (get_child(index) as Control).position.y - 1.0
	return {"before": before, "into": into, "y": y, "x": depth * INDENT, "text": _said(before, into)}


func _by_id(id: Variant) -> Dictionary:
	for row: Dictionary in _rows:
		if id != null and int(row.id) == int(id):
			return row
	return {}


func _is_within(id: Variant, carried: int) -> bool:
	var row := _by_id(id)
	while not row.is_empty():
		if int(row.id) == carried:
			return true
		row = _by_id(row.parent_id)
	return false


func _said(before: Variant, into: Variant) -> String:
	if before != null:
		var row := _by_id(before)
		return "Before %s%s" % [row.name_text, ", in the repeat" if row.parent_id != null else ""]
	if into != null:
		return "At the end of %s" % _by_id(into).name_text
	return "At the end"


func _draw_drop() -> void:
	if _drop.is_empty():
		return
	var y: float = clampf(_drop.y, 1.0, size.y - 1.0)
	_over.draw_line(Vector2(_drop.x, y), Vector2(size.x, y), Tokens.c("accent"), 2.0)
	var small := Tokens.size("small")
	var wide := Draw.width(_drop.text, small) + 24.0
	var at := Vector2(maxf(0.0, size.x - wide - 8.0), y - 34.0 if y > 34.0 else y + 6.0)
	Draw.rounded(_over, Rect2(at, Vector2(wide, 28)), Tokens.c("card_head"), 6, Tokens.c("line_strong"))
	Draw.text(_over, at + Vector2(12, 19), _drop.text, small, Tokens.c("text"))


## Beside the steps of each repeat, from under its row to its last step.
func _draw_brackets() -> void:
	for index in _rows.size():
		if _rows[index].kind != CoreTypes.RowKind.REPEAT or index >= get_child_count():
			continue
		var depth := int(_rows[index].depth)
		var last := index
		while last + 1 < _rows.size() and int(_rows[last + 1].depth) > depth:
			last += 1
		if last == index:
			continue
		var top := get_child(index) as Control
		var bottom := get_child(last) as Control
		var x := depth * INDENT + 7.5
		var from := top.position.y + top.size.y
		var to := bottom.position.y + bottom.size.y / 2.0 + 8.0
		draw_line(Vector2(x, from), Vector2(x, to), Tokens.c("line_strong"), 1.0)
		draw_line(Vector2(x, to), Vector2(x + 6, to), Tokens.c("line_strong"), 1.0)
