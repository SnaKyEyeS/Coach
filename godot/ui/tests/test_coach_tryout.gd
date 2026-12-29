extends "res://ui/tests/coach_pane_bench.gd"
## The coach pass as tried by a reader who did not write it, its faults cured.

const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
const OTHER := "01a29e96-9b40-7000-8000-00000000c009"
const LONG := "Steady and well paced: your heart rate drifted only 3 % over the hour, and the last " \
	+ "three efforts were as even as the first. The climbs were ridden a little above what was " \
	+ "planned, which the next days can absorb. Keep Saturday as it is and ride Sunday easy, " \
	+ "under 150 W all the way."


func _key_of(stage: Stage, key: String, under: Node = null) -> Control:
	var root: Node = under if under else stage.shell
	for node: Control in root.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


func _pane_with_calendar(window := Vector2i(1280, 800)) -> Stage:
	var stage := await open(window, "mockup", "ready", "light")
	stage.fixture.chat().delay = 0.0
	await _go(stage, "calendar")
	await _drawer(stage)
	return stage


func _look(state: String, text := LONG) -> Dictionary:
	var ready := state == "ready"
	return {"state": state, "text": text if ready else null, "problem_text": null, "retry": null,
		"ask": {"open": {"conversation": OTHER}}}


func _set_look(stage: Stage, look: Variant) -> void:
	var review: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	review.ride.coach_look = look
	stage.fixture.set_area("ride_review", review)
	await stage.frames(10)


func _summary(window: Vector2i, look: Variant, theme := "light") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	Summary.finish(stage)
	await stage.frames(10)
	await _set_look(stage, look)
	return stage


func _card_of(stage: Stage) -> Control:
	return stage.shell.find_child("CoachLook", true, false) as Control


func _decline_sent(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("answer"))


func _answering(stage: Stage, words: String) -> LineEdit:
	(_key_of(stage, "answer " + PROPOSAL) as Button).pressed.emit()
	await stage.frames(6)
	var field := _key_of(stage, "answer field " + PROPOSAL) as LineEdit
	field.text = words
	field.text_changed.emit(words)
	return field


## The rule: three waving dots while he works, one still dot when something waits
## for the rider. While he waits for an answer he does not work.
func test_the_dots_are_still_while_he_waits_for_the_rider_s_answer() -> void:
	var stage := await open()
	stage.fixture.chat().script_name = "waiting"
	stage.fixture.chat().delay = 0.0
	await _drawer(stage)
	stage.shell.chat.ask("Move Friday.")
	await stage.frames(10)
	check("Waiting for your answer" in stage.texts(), "he waits")
	await _drawer(stage, false)
	equal(_mark(stage).get_meta("working"), false, "no wave")
	equal(_mark(stage).get_meta("unread"), true, "one dot")


func test_the_dots_wave_while_he_looks_at_a_ride_and_rest_after() -> void:
	var stage := await open()
	var coach := stage.fixture.chat()
	coach._say({"working": {"conversation": OTHER, "working": {"text": "Starting", "waits": false}}})
	await stage.frames(4)
	equal(_mark(stage).get_meta("working"), true, "the wave")
	coach._say({"working": {"conversation": OTHER, "working": null}})
	coach._say({"turn_ended": {"conversation": OTHER, "outcome": "answered", "usage": null}})
	await stage.frames(4)
	equal(_mark(stage).get_meta("working"), false, "no wave after it")


func test_a_number_and_its_unit_are_not_parted() -> void:
	for pair: Array in [["3", "%"], ["200", "W"], ["40", "km"], ["2", "h"], ["45", "min"],
			["150", "bpm"], ["3 ×", "12"]]:
		var said := Markdown.to_bbcode("It drifted by %s %s today." % pair)
		check(not ("%s %s" % pair) in said, "may break between %s and %s" % pair)


func test_what_stands_under_the_look_does_not_move_when_it_arrives() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		var stage := await _summary(window, _look("writing"))
		var before := _card_of(stage).size.y
		await _set_look(stage, _look("ready"))
		equal(_card_of(stage).size.y, before, "%s: a look of %d characters" % [window, LONG.length()])


## With a change of the coach's on the summary "Done" is in sight without a look, and
## has to stay so with one.
func test_the_summary_with_a_look_keeps_done_on_the_screen() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1280, 800), Vector2i(1920, 1080)]:
		var stage := await _summary(window, null)
		var screen := Rect2(Vector2.ZERO, Vector2(window))
		check(screen.encloses(stage.find_text("Done").get_global_rect()), "%s: before" % window)
		for state: String in ["writing", "ready"]:
			await _set_look(stage, _look(state))
			var done := stage.find_text("Done").get_global_rect()
			check(screen.encloses(done), "%s, %s: Done at %s" % [window, state, done.position])


func test_words_of_an_answer_that_was_refused_are_kept() -> void:
	var stage := await _pane_with_calendar()
	var field := await _answering(stage, "Not Saturday, I'm away")
	stage.fixture.fail_with = "This proposal is no longer waiting."
	field.text_submitted.emit(field.text)
	await stage.frames(10)
	check(_key_of(stage, "answer field " + PROPOSAL) != null, "the field stays open")
	equal((_key_of(stage, "answer field " + PROPOSAL) as LineEdit).text, "Not Saturday, I'm away", "with them")
	equal(stage.shell.chat.answer_drafts.get(PROPOSAL, ""), "Not Saturday, I'm away", "the words")


func test_enter_twice_at_once_declines_once() -> void:
	var stage := await _pane_with_calendar()
	var field := await _answering(stage, "No")
	field.grab_focus()
	field.edit()
	stage.key(KEY_ENTER)
	stage.key(KEY_ENTER)
	await stage.frames(8)
	equal(_decline_sent(stage).size(), 1, "once")
	equal(_sends(stage), [], "and no message")


func test_a_chip_clicked_twice_sends_once() -> void:
	var stage := await _pane_with_calendar()
	stage.fixture.chat().script_name = "quiet"
	stage.shell.chat.start_anew()
	await stage.frames(5)
	stage.fixture.chat()._say({"suggestions": [{"text": "How was my week?"}]})
	await stage.frames(5)
	var chip := _key_of(stage, "suggestion 0") as Button
	chip.pressed.emit()
	chip.pressed.emit()
	await stage.frames(6)
	equal(_sends(stage).size(), 1, "once")


## The rider's own message goes first, also in the look's conversation: the chat
## takes it and gives the look up.
func test_the_rider_can_send_in_the_conversation_of_a_look_that_runs() -> void:
	var stage := await _pane_with_calendar()
	var coach := stage.fixture.chat()
	coach.script_name = "quiet"
	coach.messages[OTHER] = [coach._message("app", "Your coach looked at this ride when you finished it.")]
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	coach._say({"working": {"conversation": OTHER, "working": {"text": "Looking", "waits": false}}})
	coach._say({"tool": {"conversation": OTHER, "call": "c", "tool": "get_ride", "state": "running",
		"text": "Studying a ride", "waiting_text": null}})
	await stage.frames(6)
	await _type_and_enter(stage, "was it too hard")
	equal(_sends(stage).size(), 1, "sent")


func _type_and_enter(stage: Stage, words: String) -> void:
	var field := _field(stage)
	field.grab_focus()
	field.edit()
	await _type(stage, words)
	stage.key(KEY_ENTER)
	await stage.frames(5)


func _note(id: String, words: String) -> Dictionary:
	return {"id": id, "heading_text": "Tue 22 Dec", "text": words, "offers": [
		{"action": "edit", "label": "Edit", "command": null, "about_text": null, "confirm_text": null,
			"refused_text": null, "is_advised": false, "is_chosen": false}]}


func test_a_note_added_while_one_is_changed_leaves_the_caret_where_it_was() -> void:
	var stage := await _pane_with_calendar()
	stage.fixture.set_area("coach_notes", {"notes": [_note("n1", "Fridays are short.")], "older_text": null})
	stage.shell.coach_panel.show_view("notes")
	await stage.frames(6)
	var notes := stage.shell.coach_panel.find_child("Notes", true, false) as CoachNotesView
	notes._edit(stage.fixture.object_of("coach_notes").notes[0])
	await stage.frames(6)
	var field := notes.find_child("Field", true, false) as TextEdit
	field.set_caret_column(7)
	stage.fixture.set_area("coach_notes", {"notes": [_note("n2", "A new one."), _note("n1", "Fridays are short.")],
		"older_text": null})
	await stage.frames(8)
	field = notes.find_child("Field", true, false) as TextEdit
	await _type(stage, "x")
	equal(field.text, "Fridaysx are short.", "typed where the caret was")


func test_fifty_conversations_and_a_long_title_stay_in_the_drawer() -> void:
	var stage := await _pane_with_calendar(Vector2i(1280, 720))
	var coach := stage.fixture.chat()
	var lines: Array = []
	for i in 50:
		var line: Dictionary = coach.conversations[0].duplicate()
		line.id = "c%d" % i
		line.title = "A very long title of a conversation ".repeat(6) if i == 0 else "Talk %d" % i
		lines.append(line)
	coach.conversations = lines
	stage.shell.coach_panel.show_view("earlier")
	await stage.frames(10)
	var pane := _pane(stage)
	var first := _key_of(stage, "conversation c0")
	check(first != null and first.get_global_rect().end.x <= pane.end.x + 0.5, "cut inside the drawer")
	var fresh := stage.find_text("New conversation")
	check(fresh != null and pane.encloses(fresh.get_global_rect()), "the way to a new one stays")



## `test_boxes` now lets a ring be cut where a page goes on: whoever has the keyboard
## must still be seen whole.
func test_a_control_at_a_page_s_edge_is_seen_whole_once_it_has_the_keyboard() -> void:
	# Low enough for the coach's lists to stand at the edge of a page that goes on.
	var stage := await open(Vector2i(1440, 420))
	await _go(stage, "coach_settings")
	for node: Control in stage.shell.screen.find_children("*", "OptionButton", true, false):
		if not node.is_visible_in_tree():
			continue
		node.grab_focus()
		await stage.frames(4)
		var up := node.get_parent()
		while up and not up is ScrollContainer:
			up = up.get_parent()
		if up:
			var room := (up as Control).get_global_rect().grow(0.5)
			var ring := node.get_theme_stylebox("focus") as StyleBoxFlat
			var around := node.get_global_rect()
			if ring:
				around = around.grow_individual(ring.expand_margin_left, ring.expand_margin_top,
					ring.expand_margin_right, ring.expand_margin_bottom)
			check(room.encloses(around), "%s %s in %s" % [node.name, around, room])
