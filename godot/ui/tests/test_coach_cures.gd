extends "res://ui/tests/coach_pane_bench.gd"
## What the try-out of the coach pass found, cured: what its own tests leave open.

const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
const OTHER := "01a29e96-9b40-7000-8000-00000000c009"
const SessionPopover := preload("res://ui/components/session_popover.gd")
const LOOKED := "Your coach looked at this ride when you finished it."


func _keyed(stage: Stage, key: String) -> Control:
	for node: Control in stage.shell.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


## A stage whose proposals are none, or the one waiting as the coach's.
func _quiet(waiting := false) -> Stage:
	var stage := await open(Vector2i(1280, 800))
	stage.fixture.chat().delay = 0.0
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	var pending: Array = proposals.pending.filter(func(p: Dictionary) -> bool: return str(p.id) == PROPOSAL)
	for one: Dictionary in pending:
		one.source = "coach"
	proposals.pending = pending if waiting else []
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(6)
	return stage


func _state(stage: Stage) -> String:
	var mark := _mark(stage)
	if not mark.visible:
		return "nothing"
	return "wave" if mark.get_meta("working") else "dot"


func _said(stage: Stage, event: Dictionary) -> void:
	stage.fixture.chat()._say(event)
	await stage.frames(4)


func _working_in(stage: Stage, waits: bool, conversation: String) -> void:
	await _said(stage, {"working": {"conversation": conversation, "working": {"text": "", "waits": waits}}})


func test_the_button_in_each_of_its_states() -> void:
	var stage := await _quiet()
	var size := _coach_button(stage).size
	equal(_state(stage), "nothing", "idle")
	await _working_in(stage, false, OTHER)
	equal(_state(stage), "wave", "a look at work")
	await _working_in(stage, true, OTHER)
	equal(_state(stage), "dot", "waiting for his answer")
	await _drawer(stage)
	equal(_state(stage), "dot", "also with the drawer open")
	await _drawer(stage, false)
	await _said(stage, {"working": {"conversation": OTHER, "working": null}})
	await _said(stage, {"turn_ended": {"conversation": OTHER, "outcome": "answered", "usage": null}})
	equal(_state(stage), "nothing", "a look that ended and proposed nothing")
	equal(_coach_button(stage).size, size, "the button never changes")

	stage = await _quiet(true)
	equal(_state(stage), "dot", "a change that waits")
	await _drawer(stage)
	await _drawer(stage, false)
	equal(_state(stage), "dot", "seen, and still waiting")


func test_a_look_that_ends_unseen_in_the_conversation_shown_lights_nothing() -> void:
	var stage := await _quiet()
	var coach := stage.fixture.chat()
	coach.messages[OTHER] = [coach._message("app", LOOKED)]
	await _drawer(stage)
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	await _drawer(stage, false)
	await _said(stage, {"text": {"conversation": OTHER, "text": "Steady."}})
	equal(_state(stage), "wave", "it writes")
	await _said(stage, {"message": {"conversation": OTHER, "message": coach._message("coach", "Steady.")}})
	await _said(stage, {"turn_ended": {"conversation": OTHER, "outcome": "answered", "usage": null}})
	equal(_state(stage), "nothing", "ready and unseen")


func test_what_is_sent_over_a_look_goes_first_and_nothing_is_said_of_the_look() -> void:
	var stage := await _quiet()
	var coach := stage.fixture.chat()
	coach.script_name = "quiet"
	coach.messages[OTHER] = [coach._message("app", LOOKED)]
	await _drawer(stage)
	stage.shell.chat.open(OTHER)
	await stage.frames(6)
	await _said(stage, {"text": {"conversation": OTHER, "text": "Looking so far"}})
	check(stage.find_text("Stop") == null, "no Stop for a look")
	check(stage.shell.chat.ask("was it too hard"), "taken")
	await stage.frames(4)
	# What the core says then: the look ends, the message is kept, the answer begins.
	await _said(stage, {"text": {"conversation": OTHER, "text": " and more"}})
	await _said(stage, {"turn_ended": {"conversation": OTHER, "outcome": "cancelled", "usage": null}})
	check(stage.shell.chat.is_busy and stage.shell.chat.holds(), "the rider's turn runs")
	await _said(stage, {"message": {"conversation": OTHER, "message": coach._message("rider", "was it too hard")}})
	await _said(stage, {"text": {"conversation": OTHER, "text": "Not too hard."}})
	check(stage.find_text("Stop") != null, "which can be stopped")
	var texts := stage.texts()
	check(not "You stopped" in texts and not "Looking so far" in texts and not "and more" in texts,
		"nothing of the look: %s" % texts)
	check("Not too hard." in texts, "the answer")


func test_a_refused_answer_says_why_and_a_taken_one_closes_the_card() -> void:
	var stage := await _quiet(true)
	await _drawer(stage)
	(_keyed(stage, "answer " + PROPOSAL) as Button).pressed.emit()
	await stage.frames(6)
	var field := _keyed(stage, "answer field " + PROPOSAL) as LineEdit
	field.text = "Too much"
	field.text_changed.emit(field.text)
	stage.fixture.fail_with = "This proposal is no longer waiting."
	field.text_submitted.emit(field.text)
	await stage.frames(10)
	check("This proposal is no longer waiting." in stage.texts(), "said")
	check(not stage.shell.chat.answered.has(PROPOSAL), "not marked")
	field = _keyed(stage, "answer field " + PROPOSAL) as LineEdit
	field.text_submitted.emit(field.text)
	await stage.frames(10)
	check(stage.shell.chat.answered.has(PROPOSAL), "marked once taken")
	check(_keyed(stage, "answer field " + PROPOSAL) == null, "the field goes")


func test_a_paste_that_is_cut_is_said_in_the_caption_s_place() -> void:
	var stage := await _quiet(true)
	await _drawer(stage)
	(_keyed(stage, "answer " + PROPOSAL) as Button).pressed.emit()
	await stage.frames(6)
	var field := _keyed(stage, "answer field " + PROPOSAL) as LineEdit
	equal(field.max_length, 500, "room")
	var caption := stage.find_text(ProposalPanel.CAPTION) as Label
	var around := [field.get_global_rect(), caption.get_global_rect().position]
	field.grab_focus()
	field.edit()
	field.insert_text_at_caret("x".repeat(600))
	await stage.frames(4)
	equal(field.text.length(), 500, "cut")
	equal(caption.text, ProposalPanel.CUT, "and said")
	equal([field.get_global_rect(), caption.get_global_rect().position], around, "nothing moved")
	field.delete_text(0, 10)
	field.text_changed.emit(field.text)
	await stage.frames(4)
	equal(caption.text, ProposalPanel.CAPTION, "gone with a change")


func test_the_selection_in_a_note_stays_as_another_arrives() -> void:
	var stage := await _quiet()
	await _drawer(stage)
	var note := func(id: String, words: String) -> Dictionary:
		return {"id": id, "heading_text": "Tue 22 Dec", "text": words, "offers": []}
	stage.fixture.set_area("coach_notes", {"notes": [note.call("n1", "Fridays are short.")], "older_text": null})
	stage.shell.coach_panel.show_view("notes")
	await stage.frames(6)
	var notes := stage.shell.coach_panel.find_child("Notes", true, false) as CoachNotesView
	notes._edit(stage.fixture.object_of("coach_notes").notes[0])
	await stage.frames(6)
	var field := notes.find_child("Field", true, false) as TextEdit
	field.select(0, 0, 0, 7)
	stage.fixture.set_area("coach_notes", {"notes": [note.call("n2", "New."), note.call("n1", "Fridays are short.")],
		"older_text": null})
	await stage.frames(8)
	equal(field.get_selected_text(), "Fridays", "selected")
	check(field.has_focus(), "with the keyboard")
	stage.fixture.set_area("coach_notes", {"notes": [note.call("n2", "New.")], "older_text": null})
	await stage.frames(8)
	check(notes.find_child("Field", true, false) == null, "a note that is gone takes its field")


func test_numbers_stay_with_their_units_and_words_do_not() -> void:
	var tie := Markdown.TIE
	equal(Markdown.tie("3 % at 150 W for 26 km"), "3%s%% at 150%sW for 26%skm" % [tie, tie, tie], "units")
	equal(Markdown.tie("1 h 15, 2 h 30, 45 min"), "1%sh%s15, 2%sh%s30, 45%smin" % [tie, tie, tie, tie, tie], "hours")
	equal(Markdown.tie("3 × 12 and 134 bpm"), "3%s×%s12 and 134%sbpm" % [tie, tie, tie], "sets")
	equal(Markdown.tie("2 more rides, 3 sets, 4 heavy days"), "2 more rides, 3 sets, 4 heavy days", "words")


func test_done_is_clicked_where_it_is_held_and_hides_nothing_from_the_keyboard() -> void:
	var stage := await open(Vector2i(1280, 720), "mockup", "ready", "light")
	Summary.finish(stage)
	await stage.frames(10)
	var review: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	review.ride.coach_look = {"state": "ready", "text": "Steady.", "problem_text": null, "retry": null,
		"ask": {"open": {"conversation": OTHER}}}
	stage.fixture.set_area("ride_review", review)
	await stage.frames(10)
	var done := stage.find_text("Done")
	var page := stage.shell.find_child("Summary", true, false) as ScrollContainer
	check(page.get_v_scroll_bar().visible, "the page goes on")
	var apply := stage.find_text("Apply")
	apply.grab_focus()
	await stage.frames(6)
	check(apply.get_global_rect().end.y + ShownRings.RING <= done.get_global_rect().position.y + 0.5
		or not apply.get_global_rect().intersects(done.get_global_rect()), "Apply is not under Done")
	stage.click(done.get_global_rect().get_center())
	await stage.frames(8)
	equal(stage.shell.screen_name, "home", "left")


func test_the_coach_stands_under_how_was_it_in_the_ride_s_pop_up() -> void:
	var stage := await open(Vector2i(1280, 720))
	var ride := Summary.rated_ride()
	ride.coach_look = {"state": "ready", "text": "Steady.", "problem_text": null, "retry": null, "ask": null}
	var body := SessionPopover.content({"open": ride}, str(ride.id))
	stage.shell.add_child(body)
	await stage.frames(6)
	var rating := body.find_children("*", "PanelContainer", true, false).filter(
		func(n: Node) -> bool: return n is RideRating)[0] as Control
	var card := body.find_child("CoachLook", true, false) as Control
	check(card.global_position.y >= rating.get_global_rect().end.y, "below")
	body.queue_free()


func _told(stage: Stage, name_of: String) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has(name_of)) \
		.map(func(c: Dictionary) -> Dictionary: return c[name_of])


func test_an_answer_nobody_waits_for_is_shown_where_it_is_sent() -> void:
	var stage := await _quiet(true)
	var coach := stage.fixture.chat()
	coach.answers_in = OTHER
	coach.script_name = "quiet"
	coach.messages[OTHER] = [coach._message("app", LOOKED), coach._message("coach", "Ease Saturday?")]
	await _drawer(stage)
	(_keyed(stage, "answer " + PROPOSAL) as Button).pressed.emit()
	await stage.frames(6)
	var field := _keyed(stage, "answer field " + PROPOSAL) as LineEdit
	field.text = "I am away"
	field.text_changed.emit(field.text)
	field.text_submitted.emit(field.text)
	await stage.frames(12)
	var sent := _told(stage, "answer")
	equal(sent.size(), 1, "one answer")
	equal([sent[0].proposal, sent[0].words, sent[0].at.page], [PROPOSAL, "I am away", "home"], "as the chat takes it")
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("decline")), [], "no decline of the app's")
	equal(stage.shell.chat.shown_conversation(), OTHER, "there")
	var texts := stage.texts()
	check("Ease Saturday?" in texts and "I am away" in texts, "with the message: %s" % texts)
	equal(texts.count("I am away"), 1, "once")
	# The fixture's working line is of its first conversation.
	await _working_in(stage, false, OTHER)
	check(stage.shell.coach_panel.find_child("Working", true, false) != null, "and the working line")
	check(stage.shell.chat.holds(), "it is the rider's turn")


func test_asking_about_a_plan_or_a_ride_tells_the_chat_after_the_drawer_opens() -> void:
	var stage := await _quiet()
	await _go(stage, "plan", {"open": {"open_plan": {"id": _plan_id(stage, "Base, 8 weeks")}}})
	(_keyed(stage, "ask the coach") as Button).pressed.emit()
	await stage.frames(8)
	var names := stage.fixture.chat().commands.map(
		func(c: Variant) -> String: return str(c) if c is String else str(c.keys()[0]))
	check(names.rfind("ask_about") > names.find("looking"), "after: %s" % str(names))
	equal(_told(stage, "ask_about"), [{"subject": {"page": "plan"}}], "the plan")


func test_the_look_s_question_is_sent_as_the_core_gives_it() -> void:
	var stage := await _quiet()
	var command := {"open": {"conversation": OTHER, "asked": true}}
	stage.shell.coach_command(command)
	await stage.frames(6)
	stage.shell.coach_command(command)
	await stage.frames(6)
	equal(_told(stage, "open").slice(-2), [command.open, command.open], "both times, shown or not")


func test_the_drawer_opens_on_the_latest_conversation_the_rider_had_a_part_in() -> void:
	for own: bool in [true, false]:
		var stage := await open(Vector2i(1280, 800), "mockup", "connecting")
		var coach := stage.fixture.chat()
		var mine: Dictionary = coach.conversations[0].duplicate()
		mine.riders_own = own
		var look: Dictionary = mine.duplicate()
		look.merge({"id": OTHER, "riders_own": false, "started_at_unix_ms": mine.started_at_unix_ms + 1000}, true)
		coach.conversations = [look, mine]
		stage.fixture.set_status("ready")
		await stage.frames(10)
		equal(stage.shell.chat.shown_conversation(), str(mine.id) if own else "", "his own: %s" % own)


func test_a_look_card_that_goes_leaves_the_page() -> void:
	var stage := await open(Vector2i(1280, 800))
	Summary.finish(stage)
	await stage.frames(10)
	for look: Variant in [{"state": "writing", "text": null, "problem_text": null, "retry": null, "ask": null}, null]:
		var review: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
		review.ride.coach_look = look
		stage.fixture.set_area("ride_review", review)
		await stage.frames(10)
		equal(stage.shell.find_child("CoachLook", true, false) != null, look != null, "as the core has it")
	check(stage.find_text("Done") != null, "the page")
