extends "res://ui/tests/coach_pane_bench.gd"
## Faults of the coach's drawer found by a reader who did not write it. Each of
## these fails on the code as it was reviewed, and says what should be so.

const RIDE := Summary.RIDE
const HALF := "Half a question I was writing"


func _click_on(stage: Stage, control: Control) -> void:
	stage.click(control.get_global_rect().get_center())
	await stage.frames(5)


func _send_button(stage: Stage) -> Button:
	for button: Button in stage.shell.coach_panel.find_children("*", "Button", true, false):
		if button.text == "→":
			return button
	return null


func _enter_in_field(stage: Stage, text: String) -> void:
	var field := _field(stage)
	field.grab_focus()
	field.edit()
	await _type(stage, text)
	stage.key(KEY_ENTER)
	await stage.frames(5)


func test_enter_while_it_works_keeps_what_was_typed() -> void:
	var stage := await open()
	await _working(stage)
	await _enter_in_field(stage, "and friday")
	equal(_field(stage).text, "and friday", "not sent, so still in the field")


func _ask_from_pop_up(stage: Stage) -> void:
	await _go(stage, "calendar")
	preload("res://ui/components/ride_popup.gd").open(stage.shell, stage.core, RIDE)
	stage.fixture.set_area("review", {"open": stage.fixture.object_of("ride_review").get("ride",
		Summary.rated_ride())})
	await stage.frames(10)


func test_asking_about_a_ride_from_its_pop_up_keeps_an_earlier_draft() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	stage.shell.chat.draft = HALF
	await _ask_from_pop_up(stage)
	check(stage.press("Ask the coach about this ride"), "the button")
	await stage.frames(6)
	check(_field(stage).text.contains(HALF), "the draft is kept: " + _field(stage).text)


func test_asking_about_a_ride_from_its_summary_keeps_an_earlier_draft() -> void:
	var stage := await open()
	stage.shell.chat.draft = HALF
	Summary.finish(stage)
	await stage.frames(10)
	check(stage.press("Ask the coach about this ride"), "the button")
	await stage.frames(6)
	check(_field(stage).text.contains(HALF), "the draft is kept: " + _field(stage).text)


func test_asking_for_a_plan_from_home_keeps_an_earlier_draft() -> void:
	var stage := await open()
	stage.shell.chat.draft = HALF
	stage.shell.screen.call("ask_for_plan")
	await stage.frames(6)
	check(_field(stage).text.contains(HALF), "the draft is kept: " + _field(stage).text)


func test_a_prefill_nobody_touched_follows_to_the_next_plan() -> void:
	var stage := await open()
	var first := _plan_id(stage, "Base, 8 weeks")
	var other := _plan_id(stage, "Ronde van Vlaanderen 160 km")
	await _go(stage, "plan_grid", {"open": first})
	(_named(stage, "Ask") as Button).pressed.emit()
	await _drawer(stage, false)
	stage.fixture.set_area("plan_grid", {"grid": null})
	await _go(stage, "plan", {"open": {"open_plan": {"id": other}}})
	(_named(stage, "Ask") as Button).pressed.emit()
	await stage.frames(6)
	check(_field(stage).text.contains("Ronde"), "the draft names the plan asked about: " + _field(stage).text)


func test_a_ride_asked_about_and_then_dropped_is_not_told_with_another_question() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	await _ask_from_pop_up(stage)
	check(stage.press("Ask the coach about this ride"), "the button")
	await stage.frames(6)
	# He wipes the prefill, closes the drawer and asks something else later.
	var field := _field(stage)
	field.text = ""
	field.text_changed.emit("")
	await _drawer(stage, false)
	await _drawer(stage)
	await _enter_in_field(stage, "what should i eat")
	equal(_sends(stage)[-1].at, {"page": "calendar"}, "where he is")


func test_tab_does_not_go_to_what_lies_hidden_under_the_drawer() -> void:
	var stage := await open(Vector2i(1280, 720))
	await _go(stage, "plan_grid", {"open": _plan_id(stage, "Base, 8 weeks")})
	await _drawer(stage)
	var hidden := {}
	var outside := 0
	for i in 140:
		stage.key(KEY_TAB)
		await stage.frames(1)
		var focus := _owner(stage)
		if focus == null or stage.shell.coach_panel.is_ancestor_of(focus):
			continue
		outside += 1
		if _pane(stage).encloses(focus.get_global_rect()):
			hidden["%s %s" % [focus.get_class(), str(focus.get_meta("focus_key", focus.name))]] = true
	check(outside > 0, "Tab leaves the drawer")
	equal(hidden.keys().slice(0, 6), [], "the keyboard is never on what cannot be seen (%d such)" % hidden.size())


func test_after_send_is_clicked_escape_still_belongs_to_the_drawer() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().script_name = "quiet"
	await _drawer(stage)
	await _type(stage, "hello")
	await _click_on(stage, _send_button(stage))
	equal(_sends(stage).size(), 1, "sent")
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	equal(stage.shell.screen_name, "calendar", "the page is not left")
	check(not _shown(stage), "the drawer closes")


func test_after_send_is_clicked_the_next_words_are_not_shortcuts() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	stage.fixture.chat().delay = 0.0
	await _drawer(stage)
	await _type(stage, "hello")
	await _click_on(stage, _send_button(stage))
	await _type(stage, "can")
	check(_shown(stage), "a c typed does not close the drawer")
	equal(_field(stage).text, "can", "and is in the field")


func test_after_enter_the_next_words_go_into_the_field() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	stage.fixture.chat().delay = 0.0
	await _drawer(stage)
	await _enter_in_field(stage, "hello")
	await _type(stage, "thanks")
	equal(_field(stage).text, "thanks", "typed")


## The chat as it answers once the core has been started anew in the middle of
## an answer: the conversation ends with the rider's question, and nothing more
## will come.
class Restarted extends "res://ui/dev/fixture_core.gd".FixtureChat:
	func told(command: Variant) -> void:
		var name_of: String = command if command is String else command.keys()[0]
		commands.append(command)
		if name_of == "open":
			_say.call_deferred({"opened": {"conversation": ID, "messages": [_message("rider", "How was my week?")]}})


func test_a_core_started_anew_during_an_answer_does_not_leave_the_coach_working() -> void:
	var stage := await open()
	await _working(stage)
	var old := stage.fixture.chat()
	var fresh := Restarted.new(stage.fixture)
	fresh.commands = old.commands
	stage.fixture.add_child(fresh)
	stage.fixture.set("_chat", fresh)
	stage.fixture.set_status("ended")
	await stage.frames(4)
	stage.fixture.set_status("ready")
	await stage.frames(10)
	check(not stage.shell.chat.is_busy, "not working for ever")


func test_an_answer_read_again_after_events_were_missed_is_marked_unread() -> void:
	var stage := await open()
	await _working(stage)
	await _drawer(stage, false)
	stage.fixture.events_missed.emit()
	await stage.frames(10)
	check(not stage.shell.chat.is_busy, "the answer is over")
	check(_mark(stage).visible and _mark(stage).get_meta("unread"), "and marked")


func test_a_coach_that_dies_while_closed_is_marked() -> void:
	var stage := await open()
	await _working(stage)
	await _drawer(stage, false)
	var system: Dictionary = stage.fixture.object_of("system").duplicate(true)
	system.services_down = [{"service": "chat", "text": "The coach stopped working."}]
	stage.fixture.set_area("system", system)
	await _go(stage, "workouts")
	check(_mark(stage).visible and _mark(stage).get_meta("unread"),
		"the dots went: something says that no answer comes")


## Changed with the cure: the drawer is out of the way while something is
## carried, so the day under it is one that can be seen and takes the drop.
func test_no_day_under_the_drawer_is_marked_for_a_drop() -> void:
	var stage := await open(Vector2i(1000, 700), "mockup", "ready", "light")
	await _go(stage, "plan_grid", {"open": _plan_id(stage, "Base, 8 weeks")})
	await _drawer(stage)
	var found := _day_under_the_drawer(stage)
	check(not found.is_empty(), "a day lies under the drawer")
	await _carry_workout(stage, found[1])
	await _picture(stage, "drag-over-the-drawer")
	check(not _shown(stage), "the drawer is out of the way while it is carried")
	check((found[0] as DayCell).held, "the day, now seen, is where it would drop")
	stage.gui_cancel_drag()
	await stage.frames(6)
	check(_shown(stage), "and the drawer is back after")


func test_after_a_proposal_is_declined_in_the_drawer_escape_still_belongs_to_it() -> void:
	var stage := await open(Vector2i(1440, 900))
	await _go(stage, "calendar")
	await _drawer(stage)
	var decline: Button = null
	for button: Button in stage.shell.coach_panel.find_children("*", "Button", true, false):
		if button.text.begins_with("Decline") and button.is_visible_in_tree():
			decline = button
	check(decline != null, "a card with Decline")
	var scroll := stage.shell.coach_panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	scroll.ensure_control_visible(decline)
	await stage.frames(3)
	await _click_on(stage, decline)
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	proposals.pending = []
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(6)
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	equal(stage.shell.screen_name, "calendar", "the page is not left")
