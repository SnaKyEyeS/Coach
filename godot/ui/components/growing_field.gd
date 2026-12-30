class_name GrowingField
extends TextEdit
## A field for a sentence to the coach: its words wrap, and it grows with them
## from one line to `most` of them, then scrolls. Enter sends, Shift+Enter makes
## a new line, Tab goes on. While an input method is composing, the keys are its
## own. The room above and under its words is its own, from its theme's type
## "Message".

## Enter was pressed. Whether what is there is worth sending is the hearer's
## question.
signal submitted
## What stands in it has changed, by typing or by being set. It comes at once,
## unlike `text_changed`.
signal typed(words: String)
## So many characters were left out, over `longest`.
signal cut(count: int)

## The most lines it shows.
const MOST := 8

## The most lines it shows where it is: fewer than `MOST` where there is no room.
var most := MOST:
	set(value):
		if value != most:
			most = value
			_fit_soon()

## The most characters it holds; 0 for no end to them.
var longest := 0

## Its height with one line.
var _one := 0
var _is_due := false
var _is_dressing := false


func _init(one_line: int) -> void:
	_one = one_line
	theme_type_variation = "Message"
	wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	custom_minimum_size = Vector2(80, one_line)
	lines_edited_from.connect(func(_from: int, _to: int) -> void:
		typed.emit(text)
		_fit_soon())
	text_set.connect(_fit_soon)
	text_changed.connect(_keep_short)
	resized.connect(_fit_soon)


## Has these words, with the caret after them.
func put(words: String) -> void:
	text = words
	set_caret_line(get_line_count() - 1)
	set_caret_column(get_line(get_line_count() - 1).length())


## How many lines the words take as they are wrapped.
func shown_lines() -> int:
	var lines := 0
	for i in get_line_count():
		lines += get_line_wrap_count(i) + 1
	return lines


func _notification(what: int) -> void:
	if what == NOTIFICATION_THEME_CHANGED or what == NOTIFICATION_ENTER_TREE:
		_dress()


func _gui_input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed or has_ime_text():
		return
	if key.keycode in [KEY_ENTER, KEY_KP_ENTER] \
			and not (key.ctrl_pressed or key.meta_pressed or key.alt_pressed):
		accept_event()
		if key.shift_pressed:
			if editable:
				insert_text_at_caret("\n")
		elif not key.echo:
			submitted.emit()
		return
	var next: Control = null
	if key.is_action_pressed("ui_focus_next", true, true):
		next = find_next_valid_focus()
	elif key.is_action_pressed("ui_focus_prev", true, true):
		next = find_prev_valid_focus()
	if next:
		accept_event()
		next.grab_focus()


## The room above and under the words is what makes one line as high as asked.
func _dress() -> void:
	if _is_dressing:
		return
	_is_dressing = true
	remove_theme_stylebox_override("normal")
	remove_theme_stylebox_override("read_only")
	for state in ["normal", "read_only"]:
		var box := get_theme_stylebox(state).duplicate() as StyleBox
		var spare := maxi(0, _one - get_line_height())
		box.content_margin_top = spare / 2
		box.content_margin_bottom = spare - spare / 2
		add_theme_stylebox_override(state, box)
	_is_dressing = false
	_fit_soon()


func _fit_soon() -> void:
	if not _is_due:
		_is_due = true
		_fit.call_deferred()


func _fit() -> void:
	_is_due = false
	if not is_inside_tree():
		return
	var lines := shown_lines()
	var high := float(_one + (mini(lines, most) - 1) * get_line_height())
	if custom_minimum_size.y != high:
		# The new size brings it here once more.
		custom_minimum_size.y = high
	elif lines <= most:
		# It had scrolled to the caret before it had grown.
		scroll_vertical = 0
	else:
		adjust_viewport_to_caret()


## What goes over the end is left out where it was put in.
func _keep_short() -> void:
	var over := text.length() - longest
	if longest <= 0 or over <= 0:
		return
	var to_line := get_caret_line()
	var to_column := get_caret_column()
	var line := to_line
	var column := to_column
	var left := over
	while left > column and line > 0:
		# The line's start and the break before it.
		left -= column + 1
		line -= 1
		column = get_line(line).length()
	var from := maxi(0, column - left)
	remove_text(line, from, to_line, to_column)
	set_caret_line(line)
	set_caret_column(from)
	# Undoing the cut would bring back what is cut again.
	clear_undo_history()
	cut.emit(over)
