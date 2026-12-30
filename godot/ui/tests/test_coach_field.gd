extends "res://ui/tests/coach_pane_bench.gd"
## The fields of the coach's drawer that take a sentence: the message and the
## answer in words to a proposal. They wrap, grow to eight lines and then
## scroll; Enter sends and Shift+Enter makes a new line.

const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
const LINE := Tokens.TARGET_LARGE


func _enter(stage: Stage, shift := false, code := KEY_ENTER, echo := false) -> void:
	for pressed: bool in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.shift_pressed = shift
		event.pressed = pressed
		event.echo = echo and pressed
		stage.push_input(event, true)
	await stage.frames(5)


func _type(stage: Stage, text: String) -> void:
	for letter in text:
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	await stage.frames(3)


func _send_button(stage: Stage) -> Button:
	for button: Button in stage.shell.coach_panel.find_children("*", "Button", true, false):
		if button.text == "→":
			return button
	return null


func _ready_to_write(look := "dark") -> Stage:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", look)
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().script_name = "quiet"
	stage.shell.ask_coach()
	await stage.frames(10)
	return stage


func _lines(count: int) -> String:
	var lines := PackedStringArray()
	for i in count:
		lines.append("Line %d" % (i + 1))
	return "\n".join(lines)


func _write(stage: Stage, words: String) -> GrowingField:
	var field := _field(stage)
	field.clear()
	field.insert_text_at_caret(words)
	await stage.frames(6)
	return field


func _high(field: GrowingField, lines: int) -> float:
	return float(LINE + (lines - 1) * field.get_line_height())


func test_enter_sends_once_and_the_keypad_s_too() -> void:
	for code: Key in [KEY_ENTER, KEY_KP_ENTER]:
		var stage := await _ready_to_write()
		await _type(stage, "How was it?")
		await _enter(stage, false, code)
		await _enter(stage, false, code)
		equal(_sends(stage).map(func(one: Dictionary) -> String: return one.text), ["How was it?"], "once")
		equal(_field(stage).text, "", "gone from the field")
		check(_field(stage).has_focus(), "which keeps the keyboard")


func test_a_held_enter_sends_nothing_more() -> void:
	var stage := await _ready_to_write()
	await _type(stage, "Once")
	await _enter(stage, false, KEY_ENTER, true)
	equal(_sends(stage), [], "an echo is no press")
	equal(_field(stage).text, "Once", "and no new line")


func test_shift_enter_makes_a_line_and_sends_nothing() -> void:
	var stage := await _ready_to_write()
	await _type(stage, "First")
	await _enter(stage, true)
	await _type(stage, "Second")
	await _enter(stage, true, KEY_KP_ENTER)
	await _type(stage, "Third")
	equal(_field(stage).text, "First\nSecond\nThird", "three lines")
	equal(_sends(stage), [], "nothing sent")
	equal(stage.shell.chat.draft, "First\nSecond\nThird", "the draft has them")
	await _enter(stage)
	equal(_sends(stage).map(func(one: Dictionary) -> String: return one.text),
		["First\nSecond\nThird"], "sent with its breaks")


func test_a_blank_message_is_not_sent() -> void:
	var stage := await _ready_to_write()
	await _enter(stage)
	await _write(stage, "  \n \n")
	await _enter(stage)
	equal(_sends(stage), [], "nothing")
	equal(_field(stage).text, "  \n \n", "and it stays")


func test_it_grows_to_eight_lines_then_scrolls_and_shrinks_again() -> void:
	var stage := await _ready_to_write()
	var field := _field(stage)
	equal(field.size.y, float(LINE), "one line at rest")
	equal(field.placeholder_text, "Ask your coach…", "what it is for")
	var send := _send_button(stage)
	var foot := field.get_global_rect().end.y
	var thread := stage.shell.coach_panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	var room := thread.size.y
	var around := stage.shell.coach_panel.get_global_rect()
	for count: int in [1, 3, 8, 12]:
		await _write(stage, _lines(count))
		var shown := mini(count, GrowingField.MOST)
		var how := "%d lines" % count
		equal(field.size.y, _high(field, shown), how + ": as high")
		equal(field.get_global_rect().end.y, foot, how + ": its foot stays")
		equal([send.size.y, send.get_global_rect().end.y], [float(LINE), foot], how + ": Send at the foot")
		equal(room - thread.size.y, field.size.y - LINE, how + ": the thread gives way")
		equal(stage.shell.coach_panel.get_global_rect(), around, how + ": the drawer stays")
		equal(field.scroll_vertical > 0.0, count > GrowingField.MOST, how + ": scrolls")
		if count <= GrowingField.MOST:
			equal(field.get_visible_line_count(), count, how + ": all seen")
	await _enter(stage)
	equal(field.size.y, float(LINE), "one line once sent")
	equal(thread.size.y, room, "and the thread has its room")


func test_in_a_low_window_it_stops_before_the_drawer_is_too_high() -> void:
	var stage := await _ready_to_write()
	stage.set_window(Vector2i(1280, 720))
	stage.fixture.set_setting("interface.zoom", 200)
	await stage.frames(8)
	stage.shell.chat.start_anew()
	await stage.frames(5)
	stage.fixture.chat()._say({"suggestions": [{"text": "How was my week?"},
		{"text": "What should I ride today if I only have an hour?"}, {"text": "Move my long ride to Sunday"}]})
	await stage.frames(5)
	var field := await _write(stage, _lines(12))
	await stage.frames(6)
	var panel := stage.shell.coach_panel
	equal(panel.size.y, (panel.get_parent() as Control).size.y, "as high as its place")
	check(field.most < GrowingField.MOST and field.most > 1, "fewer lines: %d" % field.most)
	equal(field.size.y, _high(field, field.most), "as high as those")
	stage.fixture.set_setting("interface.zoom", 100)
	await stage.frames(10)
	equal(field.size.y, _high(field, GrowingField.MOST), "eight again with room")


func test_typed_line_by_line_the_first_stays_in_sight() -> void:
	var stage := await _ready_to_write()
	await _type(stage, "One")
	await _enter(stage, true)
	await _type(stage, "Two")
	await stage.frames(5)
	var field := _field(stage)
	equal([field.size.y, field.scroll_vertical], [_high(field, 2), 0.0], "grown, not scrolled")
	field.select_all()
	field.delete_selection()
	await stage.frames(5)
	equal(field.size.y, float(LINE), "shrunk with what is deleted")


func test_a_long_line_counts_as_the_lines_it_is_wrapped_into() -> void:
	var stage := await _ready_to_write()
	var field := await _write(stage, "the legs felt heavy on the climb ".repeat(4).strip_edges())
	equal(field.get_line_count(), 1, "one line of text")
	check(field.shown_lines() >= 3, "shown as several: %d" % field.shown_lines())
	equal(field.size.y, _high(field, mini(field.shown_lines(), GrowingField.MOST)), "as high")


func test_several_lines_put_in_at_once_are_all_there() -> void:
	var stage := await _ready_to_write()
	var field := await _write(stage, "Monday: 1 h\nTuesday: rest\nWednesday: 2 h")
	equal(field.size.y, _high(field, 3), "three lines high")
	equal(stage.shell.chat.draft, "Monday: 1 h\nTuesday: rest\nWednesday: 2 h", "kept")


func test_a_draft_of_several_lines_is_there_again() -> void:
	var stage := await _ready_to_write()
	await _write(stage, _lines(3))
	stage.shell.toggle_coach(false)
	await stage.frames(5)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	var field := _field(stage)
	equal([field.text, field.size.y], [_lines(3), _high(field, 3)], "as it was")
	equal([field.get_caret_line(), field.get_caret_column()], [2, 6], "the caret after it")


func test_a_sent_message_is_shown_with_its_breaks() -> void:
	var stage := await _ready_to_write()
	await _write(stage, "Two things:\nsleep\nfood")
	await _enter(stage)
	var words := stage.find_text("Two things:\nsleep\nfood") as Label
	check(words != null, "as written")
	if words:
		equal(words.get_visible_line_count(), 3, "on three lines")
		check(words.size.x < 100.0, "no wider than its longest line: %s" % words.size.x)


func test_keys_in_it_are_its_own() -> void:
	var stage := await _ready_to_write()
	await _write(stage, "a\nb")
	stage.key(KEY_UP)
	stage.key(KEY_LEFT)
	await stage.frames(3)
	check(_field(stage).has_focus(), "the arrows move the caret")
	stage.key(KEY_C)
	stage.key(KEY_R)
	await stage.frames(3)
	check(stage.shell.coach_open and stage.shell.popover == null, "letters open nothing")
	stage.key(KEY_TAB)
	await stage.frames(3)
	check(not _field(stage).has_focus(), "Tab goes on")
	equal(_field(stage).text, "a\nb", "and writes nothing")


func _answer(stage: Stage) -> GrowingField:
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	proposals.pending = proposals.pending.filter(func(p: Dictionary) -> bool: return str(p.id) == PROPOSAL)
	proposals.pending[0].source = "coach"
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(8)
	(_keyed(stage, "answer " + PROPOSAL) as Button).pressed.emit()
	await stage.frames(8)
	return _keyed(stage, "answer field " + PROPOSAL) as GrowingField


func _keyed(stage: Stage, key: String) -> Control:
	for node: Control in stage.shell.coach_panel.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


func _declines(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("answer"))


func test_the_answer_to_a_proposal_is_such_a_field() -> void:
	var stage := await _ready_to_write()
	var field := await _answer(stage)
	check(field != null and field.has_focus(), "there, with the keyboard")
	if not field:
		return
	var slim := float(ProposalPanel.SLIM)
	equal(field.size.y, slim, "one line")
	await _type(stage, "Not Saturday")
	await _enter(stage, true)
	await _type(stage, "I am away")
	await stage.frames(5)
	field = _keyed(stage, "answer field " + PROPOSAL) as GrowingField
	equal(_declines(stage), [], "nothing sent")
	equal(field.size.y, slim + field.get_line_height(), "two lines")
	for key: String in ["answer send ", "answer back "]:
		var button := _keyed(stage, key + PROPOSAL)
		equal([button.size.y, button.get_global_rect().end.y], [slim, field.get_global_rect().end.y],
			key + "at the foot")
	await _write_answer(stage, field, _lines(12))
	equal(field.size.y, slim + 7 * field.get_line_height(), "eight at most")
	var caption := stage.find_text(ProposalPanel.CAPTION)
	var thread := stage.shell.coach_panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	check(thread.get_global_rect().encloses(caption.get_global_rect()), "the whole of it in sight")
	await _write_answer(stage, field, "Not Saturday\nI am away")
	await _enter(stage)
	await _enter(stage)
	equal(_declines(stage).map(func(c: Dictionary) -> String: return c.answer.words),
		["Not Saturday\nI am away"], "declined once, with its breaks")


func _write_answer(stage: Stage, field: GrowingField, words: String) -> void:
	field.clear()
	field.insert_text_at_caret(words)
	await stage.frames(8)


func test_a_blank_answer_declines_nothing() -> void:
	var stage := await _ready_to_write()
	var field := await _answer(stage)
	await _enter(stage, true)
	await _enter(stage)
	equal(_declines(stage), [], "nothing")
	equal(field.text, "\n", "it stays")


func test_an_answer_keeps_its_caret_as_the_card_is_made_anew() -> void:
	var stage := await _ready_to_write()
	var field := await _answer(stage)
	await _write_answer(stage, field, "one\ntwo")
	field.set_caret_line(0)
	field.set_caret_column(2)
	stage.shell.coach_panel.restyle()
	await stage.frames(8)
	var again := _keyed(stage, "answer field " + PROPOSAL) as GrowingField
	check(again != field and again.has_focus(), "another one, with the keyboard")
	equal([again.text, again.get_caret_line(), again.get_caret_column()], ["one\ntwo", 0, 2], "as it was")


func test_a_paste_of_lines_over_the_end_is_cut_where_it_was_put() -> void:
	var stage := await _ready_to_write()
	var field := await _answer(stage)
	await _write_answer(stage, field, "a".repeat(495))
	field.set_caret_column(0)
	field.insert_text_at_caret("12\n345\n6789\n")
	await stage.frames(5)
	equal(field.text, "12\n34" + "a".repeat(495), "the rest of it is as it was")


func test_it_is_right_in_both_themes() -> void:
	for look: String in ["dark", "light"]:
		var stage := await _ready_to_write(look)
		var field := _field(stage)
		var box := field.get_theme_stylebox("normal") as StyleBoxFlat
		equal([box.bg_color, box.border_color], [Tokens.c("bg"), Tokens.c("line_strong")], look + ": the box")
		equal(field.get_theme_color("font_color"), Tokens.c("text"), look + ": the words")
		equal(field.get_theme_color("font_placeholder_color"), Tokens.c("muted"), look + ": the hint")
		close()
