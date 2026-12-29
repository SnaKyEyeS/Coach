extends "res://ui/tests/coach_pane_bench.gd"
## The coach's drawer while he works, what may be asked, and his look at a ride
## beside the ride.

const OTHER := "01a29e96-9b40-7000-8000-00000000c009"
const CHIPS := ["How was my week?", "What should I ride tomorrow?", "Am I on track for Sat 3 April?"]


func _coach(stage: Stage, event: Dictionary) -> void:
	stage.fixture.chat()._say(event)
	await stage.frames(5)


func _working_said(stage: Stage, text: String, waits := false, conversation := "") -> void:
	var id: String = conversation if conversation else stage.fixture.chat().ID
	await _coach(stage, {"working": {"conversation": id, "working": {"text": text, "waits": waits}}})


func _done_working(stage: Stage, conversation := "") -> void:
	var id: String = conversation if conversation else stage.fixture.chat().ID
	await _coach(stage, {"working": {"conversation": id, "working": null}})


func _line(stage: Stage) -> Control:
	var lines := stage.shell.coach_panel.find_children("Working", "", true, false)
	equal(lines.size(), mini(lines.size(), 1), "never two lines")
	return lines[0] if lines else null


func _said(line: Control) -> String:
	if line == null:
		return "-"
	var labels := line.find_children("*", "Label", true, false)
	return "" if labels.is_empty() else (labels[0] as Label).text


func _dots(line: Control) -> bool:
	return line != null and line.get_children().any(func(n: Node) -> bool: return n is WorkingDots)


func _looked(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("looking")).map(
		func(c: Dictionary) -> Variant: return c.looking)


func _chips(stage: Stage) -> Array:
	return stage.shell.coach_panel.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool:
			return str(b.get_meta("focus_key", "")).begins_with("suggestion ") and b.is_visible_in_tree())


func _suggest(stage: Stage, texts: Array = CHIPS) -> void:
	await _coach(stage, {"suggestions": texts.map(func(t: String) -> Dictionary: return {"text": t})})


func _opened(window := Vector2i(1280, 800), theme := "light") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	stage.fixture.chat().delay = 0.0
	await _go(stage, "calendar")
	await _drawer(stage)
	return stage


func test_one_line_says_what_he_does_and_changes_in_place() -> void:
	var stage := await open()
	await _working(stage)
	await _working_said(stage, "Starting")
	equal(_said(_line(stage)), "Starting", "at first")
	check(_dots(_line(stage)), "with the dots")
	check(not "Connecting to your coach" in stage.texts(), "no words of the interface's")
	await _working_said(stage, "Reading your calendar")
	equal(_said(_line(stage)), "Reading your calendar", "what he does")
	await _working_said(stage, "Waiting for your answer", true)
	equal(_said(_line(stage)), "Waiting for your answer", "or that he waits")
	check(not _dots(_line(stage)), "and nothing moves then")
	await _working_said(stage, "")
	equal(_said(_line(stage)), "", "the dots alone")
	check(_dots(_line(stage)), "until words come")
	await _coach(stage, {"text": {"conversation": stage.fixture.chat().ID, "text": "Yes."}})
	equal(_line(stage), null, "nothing while the answer is written")
	await _done_working(stage)
	await _end(stage)
	equal(_line(stage), null, "nothing after")
	check(not _mark(stage).get_meta("working"), "and the button rests")


func test_the_tools_leave_no_lines_of_their_own() -> void:
	var stage := await _opened()
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames(20)
	check("Monday" in stage.texts(), "answered")
	check(not "Reading your calendar" in stage.texts(), "no tool line stays")
	check(not "Proposed a change" in stage.texts(), "none")


func test_work_in_another_conversation_is_only_the_button_s() -> void:
	var stage := await _opened()
	await _working_said(stage, "Reading a ride", false, OTHER)
	equal(_line(stage), null, "no line of it here")
	check(not "Reading a ride" in stage.texts(), "none")
	check(stage.shell.coach_panel.find_children("*", "Button", true, false).any(
		func(b: Button) -> bool: return b.text == "→" and b.is_visible_in_tree()), "one can send")
	check(_mark(stage).get_meta("working"), "the button says he works")
	await _done_working(stage, OTHER)
	check(not _mark(stage).get_meta("working"), "until he is done")


func test_an_answer_says_what_he_looked_at() -> void:
	var stage := await _opened()
	var coach := stage.fixture.chat()
	var message: Dictionary = coach._message("coach", "Yes: to Friday.")
	message.looked_text = "Looked at your calendar and a ride"
	coach.messages[OTHER] = [message]
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	var texts := stage.texts()
	check("Looked at your calendar and a ride" in texts, "said with an answer read again")


func test_one_that_arrives_says_it_too() -> void:
	var stage := await open()
	await _working(stage)
	var coach := stage.fixture.chat()
	await _coach(stage, {"text": {"conversation": coach.ID, "text": "Yes."}})
	var message: Dictionary = coach._message("coach", "Yes.")
	message.looked_text = "Looked at your calendar"
	await _coach(stage, {"message": {"conversation": coach.ID, "message": message}})
	check("Looked at your calendar" in stage.texts(), "said")


func test_the_page_beside_it_is_told_while_it_is_open() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	equal(_looked(stage), [], "nothing while it was never open")
	await _drawer(stage)
	equal(_looked(stage), [{"at": {"page": "calendar"}}], "at once")
	await _go(stage, "workouts")
	equal(_looked(stage)[-1], {"at": {"page": "workouts"}}, "at each change of page")
	await _drawer(stage, false)
	equal(_looked(stage)[-1], {}, "and that it is closed")
	var told := _looked(stage).size()
	await _go(stage, "calendar")
	equal(_looked(stage).size(), told, "nothing after that")


func test_a_ride_s_pop_up_is_told_by_its_ride() -> void:
	var stage := await _opened()
	preload("res://ui/components/ride_popup.gd").open(stage.shell, stage.core, Summary.RIDE)
	await stage.frames(6)
	equal(_looked(stage)[-1], {"at": {"page": "ride", "id": Summary.RIDE}}, "the ride")
	stage.shell.close_popover()
	await stage.frames(6)
	equal(_looked(stage)[-1], {"at": {"page": "calendar"}}, "then the page")


func test_the_summary_is_told_by_its_ride() -> void:
	var stage := await open()
	Summary.finish(stage)
	await stage.frames(10)
	await _drawer(stage)
	equal(_looked(stage)[-1], {"at": {"page": "ride", "id": Summary.RIDE}}, "the ride")


func test_what_may_be_asked_is_offered_and_sent_with_a_click() -> void:
	var stage := await _opened()
	stage.fixture.chat().script_name = "quiet"
	await _suggest(stage)
	equal(_chips(stage), [], "none in a conversation with messages")
	stage.shell.chat.start_anew()
	await stage.frames(5)
	await _suggest(stage)
	equal(_chips(stage).map(func(b: Button) -> String: return b.text), CHIPS, "three chips")
	stage.shell.chat.draft = "Half"
	(_chips(stage)[1] as Button).pressed.emit()
	await stage.frames(6)
	equal(_sends(stage)[-1], {"text": CHIPS[1], "at": {"page": "calendar"}}, "sent as the rider's")
	equal(_chips(stage), [], "and they go")
	equal(_field(stage).text, "Half", "what he was writing stays")


func test_a_new_list_takes_the_place_of_the_old_and_an_empty_one_takes_them_away() -> void:
	var stage := await _opened()
	stage.shell.chat.start_anew()
	await stage.frames(5)
	await _suggest(stage)
	await _suggest(stage, ["Plan a new goal"])
	equal(_chips(stage).size(), 1, "the new one")
	await _suggest(stage, [])
	equal(_chips(stage), [], "none")


func test_the_chips_stay_inside_the_drawer() -> void:
	for case: Array in [[Vector2i(1280, 720), 100], [Vector2i(1000, 700), 150], [Vector2i(1280, 720), 175]]:
		var stage := await _opened(case[0])
		stage.fixture.set_setting("interface.zoom", case[1])
		await stage.frames(6)
		stage.shell.chat.start_anew()
		await stage.frames(5)
		await _suggest(stage, CHIPS + [])
		var pane := _pane(stage)
		equal(_chips(stage).size(), 3, "three")
		for chip: Button in _chips(stage):
			check(pane.encloses(chip.get_global_rect()), "%s at %s: inside" % [chip.text, case])
			check(chip.size.x >= chip.get_combined_minimum_size().x, "whole words")


func _look(state: String, over := {}) -> Dictionary:
	var ready := state == "ready"
	var look := {"state": state,
		"text": "Steady and well paced: your heart rate drifted only 3 % over the hour." if ready else null,
		"problem_text": "Your coach could not look at this ride." if state == "failed" else null,
		"retry": {"look_again": {"ride": Summary.RIDE}} if state == "failed" else null,
		"ask": null if state == "failed" else {"open": {"conversation": OTHER}}}
	look.merge(over, true)
	return look


func _summary(look: Variant) -> Stage:
	var stage := await open(Vector2i(1280, 800))
	stage.fixture.chat().delay = 0.0
	Summary.finish(stage)
	await stage.frames(10)
	await _set_look(stage, look)
	return stage


func _set_look(stage: Stage, look: Variant) -> void:
	var review: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	review.ride.coach_look = look
	stage.fixture.set_area("ride_review", review)
	await stage.frames(10)


func _card_of(stage: Stage) -> Control:
	return stage.shell.find_child("CoachLook", true, false) as Control


func _button(stage: Stage, key: String) -> Button:
	for button: Button in stage.shell.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == key and button.is_visible_in_tree():
			return button
	return null


func test_without_a_look_there_is_no_card_and_the_one_way_to_ask() -> void:
	var stage := await _summary(null)
	check(_card_of(stage) == null, "no card")
	check(_button(stage, "ride coach") != null, "the way to ask")


func test_while_he_looks_the_card_says_so() -> void:
	var stage := await _summary(_look("writing"))
	check("Looking at your ride" in stage.texts() and "YOUR COACH" in stage.texts(), "said")
	check(not _card_of(stage).find_children("*", "Control", true, false).filter(
		func(n: Node) -> bool: return n is WorkingDots).is_empty(), "with the dots")
	check(_button(stage, "look ask") == null, "nothing to press yet")
	check(_button(stage, "ride coach") == null, "and no second way")
	var before := _card_of(stage).get_global_rect()
	await _set_look(stage, _look("ready"))
	equal(_card_of(stage).size.y, before.size.y, "a short look takes the same room")


func test_a_look_is_read_and_asked_about() -> void:
	var stage := await _summary(_look("ready"))
	check(("drifted only 3" + Markdown.TIE + "%") in stage.texts(), "the words")
	check(_button(stage, "ride coach") == null, "one way to ask")
	_button(stage, "look ask").pressed.emit()
	await stage.frames(10)
	check(stage.shell.coach_open and _shown(stage), "the drawer")
	check(stage.fixture.chat().commands.any(func(c: Variant) -> bool:
		return c is Dictionary and c.has("open") and c.open.conversation == OTHER), "on its conversation")


func test_a_look_that_failed_is_said_quietly_and_tried_again() -> void:
	var stage := await _summary(_look("failed"))
	var said := stage.find_text("Your coach could not look at this ride.") as Label
	equal(said.theme_type_variation, &"Muted", "in quiet ink")
	check(_button(stage, "ride coach") != null, "one can still ask")
	_button(stage, "look retry").pressed.emit()
	await stage.frames(6)
	equal(stage.fixture.chat().commands[-1], {"look_again": {"ride": Summary.RIDE}}, "the chat is told")


func test_the_ride_s_pop_up_has_the_card_too() -> void:
	var stage := await _opened()
	await _drawer(stage, false)
	preload("res://ui/components/ride_popup.gd").open(stage.shell, stage.core, Summary.RIDE)
	var ride := Summary.rated_ride()
	ride.coach_look = _look("ready")
	# The fixture answers the opening first.
	await stage.frames(6)
	stage.fixture.set_area("review", {"open": ride, "stage": "open", "problem_text": null})
	await stage.frames(10)
	check(_card_of(stage) != null, "the card")
	check(_button(stage, "ride coach") == null, "one way to ask")
	_button(stage, "look ask").pressed.emit()
	await stage.frames(10)
	check(stage.shell.popover == null and _shown(stage), "the pop-up goes and the drawer comes")


func test_the_home_page_says_the_latest_look() -> void:
	var stage := await open()
	var home: Dictionary = stage.fixture.object_of("home").duplicate(true)
	home.coach.line = {"text": "Steady and well paced.", "at_unix_ms": 1797957000000, "day": "Tue 22 Dec",
		"written_text": "Tue 22 Dec", "undo": null, "offers": []}
	stage.fixture.set_area("home", home)
	await stage.frames(8)
	check("Steady and well paced." in stage.texts(), "in the coach's row")


func test_the_setting_is_a_switch_in_the_coach_s_card() -> void:
	var stage := await open()
	await _go(stage, "coach_settings")
	check("After a ride, your coach looks at it" in stage.texts(), "the core's label")


func test_the_line_a_look_begins_with_is_nobody_s_words() -> void:
	var stage := await _opened()
	var coach := stage.fixture.chat()
	var line := "Your coach looked at this ride when you finished it."
	coach.messages[OTHER] = [coach._message("app", line), coach._message("coach", "Steady.")]
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	var label := stage.find_text(line) as Label
	check(label != null and label.horizontal_alignment == HORIZONTAL_ALIGNMENT_CENTER, "centred")
	check(not label.has_theme_color_override("font_color"), "no warning's colour")
	equal(label.theme_type_variation, &"SmallMuted", "quiet")


func test_a_look_under_way_gives_way_to_the_rider() -> void:
	var stage := await _opened()
	var coach := stage.fixture.chat()
	coach.messages[OTHER] = [coach._message("app", "Your coach looked at this ride when you finished it.")]
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	await _coach(stage, {"text": {"conversation": OTHER, "text": "Steady"}})
	check(stage.shell.chat.is_busy and not stage.shell.chat.holds(), "it can be stopped, and holds nothing")
	stage.shell.chat.open(coach.ID)
	await stage.frames(6)
	check(not stage.shell.chat.is_busy, "elsewhere one can send")
	check(not CoachChat.ELSEWHERE in stage.texts(), "and nothing is said of it")


func test_new_is_the_conversation_s_alone() -> void:
	var stage := await _opened()
	var is_new := func() -> bool:
		return stage.shell.coach_panel.find_children("*", "Button", true, false).any(
			func(b: Button) -> bool: return b.text == "New" and b.is_visible_in_tree())
	check(is_new.call(), "on the conversation")
	for view: String in ["earlier", "notes"]:
		stage.shell.coach_panel.show_view(view)
		await stage.frames(4)
		check(not is_new.call(), "not on " + view)
