extends TestCase
## The FTP test: its tests side by side with the past ones, and the page after it.

const Summary := preload("res://ui/tests/test_summary.gd")
const FtpChoice := preload("res://ui/screens/ftp/ftp_choice.gd")
const FtpResult := preload("res://ui/screens/ftp/ftp_result.gd")


## What a core said of the page of the tests.
static func _page() -> Dictionary:
	return Stage.Fixture.read("mockup.json").test_page.duplicate(true)


## The ride and the proposals a core said of the day after a 20-minute test:
## [the ride, the proposal of the new FTP].
static func _after_test() -> Array:
	var after: Dictionary = Stage.Fixture.read("mockup.json").after_test.duplicate(true)
	var ride: Dictionary = after.ride_review.ride
	var asked: Array = after.proposals.pending.filter(
		func(one: Dictionary) -> bool: return one.id in ride.proposals)
	return [ride, asked[0]]


## The component in the screen's place, as the page that will host it has it.
func _place(stage: Stage, node: Control) -> void:
	stage.shell.screen.visible = false
	node.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(stage.shell.get("_body") as Container).add_child(node)
	await stage.frames(6)


func _choice(stage: Stage, page: Dictionary, heard: Array) -> Control:
	var choice := FtpChoice.new(page, false, false)
	choice.command_wanted.connect(func(command: Variant) -> void: heard.append(command))
	choice.ride_wanted.connect(func(id: String) -> void: heard.append(id))
	await _place(stage, choice)
	return choice


func _take(choice: Control, protocol: String) -> Button:
	return choice.find_child("Take " + protocol, true, false) as Button


func test_both_tests_are_shown_with_the_past_ones() -> void:
	var stage := await open()
	var page := _page()
	await _choice(stage, page, [])
	var past: Dictionary = page.past_tests[0]
	for words: String in [page.head_text, "Ramp test", "20-minute test", page.tests[1].offer.about_text,
			past.date_text, past.ftp_text]:
		check(stage.texts().contains(words), "it shows %s" % words)


func test_a_card_sends_its_offer_and_the_chosen_one_does_not() -> void:
	var stage := await open()
	var page := _page()
	var heard: Array = []
	var choice := await _choice(stage, page, heard)
	_take(choice, "ramp").pressed.emit()
	equal(heard, [], "the chosen one already holds")
	_take(choice, "twenty_minutes").pressed.emit()
	equal(heard, [page.tests[1].offer.command], "the other one")
	check(stage.press("Open"), "a past test opens")
	equal(heard.back(), page.past_tests[0].ride, "its ride")


func test_a_test_that_cannot_be_ridden_says_why() -> void:
	var stage := await open()
	var page := _page()
	page.tests[1].offer.refused_text = "Not on this trainer."
	var choice := await _choice(stage, page, [])
	check(stage.texts().contains("Not on this trainer."), "the core's sentence")
	check(_take(choice, "twenty_minutes").disabled, "not to be taken")


func _result(stage: Stage, ride: Dictionary, proposals: Array) -> FtpResult:
	var page := FtpResult.new({"title": "Test saved", "ride": ride.id, "problems": [], "offers": []},
		ride, proposals, false, false, false)
	await _place(stage, page)
	return page


func test_after_a_test_the_ride_the_stretch_and_the_update_are_shown() -> void:
	var stage := await open()
	var said := _after_test()
	var proposal: Dictionary = said[1]
	var page := await _result(stage, said[0], [proposal])
	var answers: Array = []
	page.proposal_answered.connect(func(id: String, accept: bool) -> void: answers.append([id, accept]))
	for words: String in [said[0].test_text, str(proposal.power_zones_after_text).to_upper(),
			str(proposal.power_zones_after[3].text), "How was it?".to_upper()]:
		check(stage.texts().contains(words), "it shows %s" % words)
	var mark := page.find_child("Stretch", true, false)
	check(mark != null and mark.get_parent() is LineChart, "marked on the ride's chart")
	check(stage.press("Decline"), "declined")
	check(stage.press("Accept"), "accepted")
	equal(answers, [[proposal.id, false], [proposal.id, true]], "both answers")


func test_without_an_update_or_a_stretch_neither_is_shown() -> void:
	var stage := await open()
	var ride: Dictionary = _after_test()[0]
	ride.test_stretch = null
	ride.test_text = "Not ridden far enough to say anything."
	var page := await _result(stage, ride, [])
	check(stage.texts().contains(ride.test_text), "what the core says")
	check(page.find_child("Stretch", true, false) == null, "nothing marked")
	check(page.find_child("ZonesAfter", true, false) == null, "no zones")


func test_the_rider_page_leads_to_the_tests_and_back() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	check(not stage.texts().contains("PAST TESTS"), "the past ones live with the tests")
	check(stage.texts().contains(str(stage.fixture.object_of("rider").ftp_text)), "the FTP with its date")
	check(stage.press("FTP test"), "the way there")
	await stage.frames(8)
	equal(stage.shell.screen_name, "start", "before the ride")
	check(stage.shell.screen.find_child("FtpChoice", true, false) != null, "the tests")
	check(stage.texts().contains("PAST TESTS"), "with the past ones")
	_take(stage.shell.screen, "twenty_minutes").pressed.emit()
	await stage.frames(4)
	equal(stage.fixture.sent.back(), {"choose": {"ride": {"ftp_test": "twenty_minutes"}}}, "the other test")
	check(stage.press("Open"), "a past test")
	await stage.frames(6)
	check(stage.shell.popover != null and stage.shell.popover.find_child("Session", true, false) != null, "its ride")
	stage.shell.close_popover()
	await stage.frames(3)
	equal(stage.fixture.sent.back().keys(), ["close_ride"], "let go")
	check(stage.press("‹ Calendar"), "back")
	await stage.frames(6)
	equal(stage.shell.screen_name, "home", "the calendar")


func test_a_saved_test_has_its_own_result() -> void:
	var stage := await open()
	var said := _after_test()
	stage.fixture.set_area("ride_review", {"stage": "open", "ride": said[0], "problem_text": null})
	stage.fixture.set_area("ride", {"over": {"title": "Test saved", "ride": said[0].id, "problems": [], "offers": []}})
	await stage.frames(10)
	check(stage.shell.find_child("Stretch", true, false) != null, "the result page")


func test_a_past_ride_is_rated_in_its_pop_up() -> void:
	var stage := await open()
	stage.shell.screen.call("open_ride", Summary.RIDE)
	await stage.frames(8)
	check(stage.press("Normal"), "how it felt")
	await stage.frames(4)
	equal(stage.fixture.sent.back(), {"annotate_ride": {"id": Summary.RIDE, "annotation": {"feel": 3.0}}}, "sent")
	var note := stage.shell.popover.find_child("Note", true, false) as TextField
	note.edit.grab_focus()
	note.edit.text = "Half typed"
	stage.shell.close_popover()
	await stage.frames(4)
	var last := stage.fixture.sent.slice(-2)
	equal(last, [{"annotate_ride": {"id": Summary.RIDE, "annotation": {"note": "Half typed"}}}, {"close_ride": null}],
		"the note, then the ride is let go")


func test_in_a_low_window_the_rating_is_reached_without_scrolling() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1440, 900)]:
		var stage := await open(window)
		stage.shell.screen.call("open_ride", Summary.RIDE)
		await stage.frames(10)
		var note := stage.shell.popover.find_child("Note", true, false) as TextField
		var panel := stage.shell.popover.panel_rect()
		check(note.edit.get_global_rect().end.y <= panel.end.y - 8.0, "the note is inside at %s" % window)
		var plot := stage.shell.popover.find_children("*", "Control", true, false).filter(
			func(node: Node) -> bool: return node is LineChart)
		equal((plot[0] as LineChart).custom_minimum_size.y, 90.0 if window.y == 720 else 200.0, "the chart's height")


## The page before the ride with a test chosen: where the column on the right
## is, and Start in it.
func _column_with(stage: Stage, protocol: String, kind_text: String) -> Array[Rect2]:
	await stage.fixture.send({"choose": {"ride": {"ftp_test": protocol}}})
	var preparation := stage.fixture.object_of("preparation").duplicate(true)
	preparation.ride.kind_text = kind_text
	stage.fixture.set_area("preparation", preparation)
	stage.shell.go("start")
	await stage.frames(8)
	var mode := stage.shell.screen.find_child("Mode", true, false) as Control
	var column: Node = mode
	while not column is PreRideColumn:
		column = column.get_parent()
	var start: Control = null
	for button: Button in column.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "Start":
			start = button
	check((column as Control).get_global_rect().encloses(mode.get_global_rect()), "the mode is inside the column")
	return [(column as Control).get_global_rect(), start.get_global_rect()]


func test_the_column_on_the_right_does_not_move_with_the_test_chosen() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(1920, 1080)]:
		for zoom: float in [1.0, 1.5]:
			var stage := await open(window)
			stage.set_zoom(zoom)
			# The core's two sentences.
			var ramp := await _column_with(stage, "ramp", "FTP test: the trainer holds the target")
			var twenty := await _column_with(stage, "twenty_minutes",
				"FTP test: the trainer holds the targets, but for your 20 minutes")
			var at := "at %s and %s" % [window, zoom]
			equal(twenty[0].position, ramp[0].position, "the column's place " + at)
			equal(twenty[0].size.x, ramp[0].size.x, "its width " + at)
			equal(twenty[1], ramp[1], "Start " + at)
