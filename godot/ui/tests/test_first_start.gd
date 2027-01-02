extends TestCase
## What a rider meets who starts with nothing: faults of a first start, each as
## it was seen.

const SummaryTest := preload("res://ui/tests/test_summary.gd")
const Questions := preload("res://ui/dev/link_states.gd")


func _field(stage: Stage, key: String) -> LineEdit:
	for node in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == key:
			return node
	return null


## The date of a new plan's goal stands empty, or says how to write one: it does
## not show somebody's event.
func test_first_start_a_new_plan_shows_no_date_of_its_own() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:empty")
	stage.shell.go("plans")
	await stage.frames(3)
	stage.press("New plan")
	await stage.frames(3)
	var field := _field(stage, "GoalDate")
	check(field != null, "the field of the date")
	if field:
		check(field.placeholder_text != "3 Apr 2027", "it shows " + field.placeholder_text)


func test_first_start_that_the_coach_is_missing_is_said_once() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:empty")
	stage.fixture.chat().readiness = "not_installed"
	stage.shell.toggle_coach(true)
	stage.shell.chat.check()
	await stage.frames(10)
	equal(stage.texts().count("The coach is not installed"), 1, "said once")


## A ride without a strap has no heart rate to give a key to.
func test_first_start_a_ride_without_a_heart_rate_has_no_key_for_one() -> void:
	var stage := await open()
	var ride := SummaryTest.rated_ride()
	var series: Dictionary = ride.series
	series.heart_rate = series.heart_rate.map(func(_beat: Variant) -> Variant: return null)
	series.heart_rate_legend_text = "Heart rate, 60–200 bpm"
	stage.fixture.set_area("ride_review", {"stage": "open", "ride": ride, "problem_text": null})
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": ride.id, "problems": [], "offers": []}})
	await stage.frames(10)
	check(stage.texts().contains(str(series.power_legend_text)), "the chart is there")
	check(not stage.texts().contains("Heart rate, 60"), "a key without its line")


func test_first_start_the_quick_starts_keep_their_names_at_150() -> void:
	var stage := await open()
	stage.fixture.show_home("plan")
	stage.set_zoom(1.5)
	await stage.frames(10)
	var names := {}
	for start: Dictionary in stage.core.object("home").quick_starts:
		names[str(start.title)] = true
	var seen := 0
	for label: Label in stage.shell.find_children("*", "Label", true, false):
		if not label.is_visible_in_tree() or not names.has(label.text):
			continue
		seen += 1
		var wide := label.get_theme_font("font").get_string_size(label.text, HORIZONTAL_ALIGNMENT_LEFT, -1,
			label.get_theme_font_size("font_size")).x
		check(wide <= label.size.x + 1.0, "%s is cut: %d of %d" % [label.text, label.size.x, wide])
	check(seen > 0, "the names are looked at")


## A world that builds when the test says so.
class SlowWorld extends Control:
	signal progress(value: float)
	signal world_ready(info: Dictionary)
	signal error(message: String)

	var paused := false
	var race_camera := Vector2.ZERO
	var riders_expected := false
	var moved: Array = []

	func prepare(_id: String, _route := "", _quality := "medium") -> void:
		pass

	func expect_riders() -> void:
		riders_expected = true

	func set_motion(speed: float, cadence: float, slope: float, distance: float) -> void:
		moved.append([speed, cadence, slope, distance])

	func set_free_rect(_rect: Rect2) -> void:
		pass

	func set_gap(_gap: Rect2) -> void:
		pass

	func pause() -> void:
		paused = true

	func resume() -> void:
		paused = false


var _worlds: Array = []


## The page before a ride in a world, with "Start" pressed.
func _started_in_a_world(stage: Stage = null) -> Stage:
	_worlds = []
	WorldSlot.stand_in = func() -> Control:
		var world := SlowWorld.new()
		_worlds.append(world)
		return world
	if stage == null:
		stage = await open()
	var preparation := stage.fixture.object_of("preparation").duplicate(true)
	preparation.chosen_place = {"world_id": "holloway", "world_name": "Holloway",
		"route_id": "main", "route_name": "Holloway"}
	preparation.start_offer.refused_text = null
	stage.fixture.set_area("preparation", preparation)
	stage.shell.go("start")
	await stage.frames(5)
	stage.press("Start" if stage.find_text("Start") else str(preparation.start_offer.label))
	await stage.frames(5)
	return stage


func _starts(stage: Stage) -> int:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has("start_ride")).size()


## The clock does not run while the world is built: the core is asked to start only
## once the world is there.
func test_first_start_a_ride_in_a_world_starts_once_the_world_is_built() -> void:
	var stage := await _started_in_a_world()
	equal(stage.shell.screen_name, "getting_ready", "the world first")
	equal(_worlds.size(), 1, "one world")
	_worlds[0].progress.emit(0.4)
	await stage.frames(30)
	equal(_starts(stage), 0, "nothing is started")
	equal(_worlds[0].moved, [], "nobody moves")
	_worlds[0].world_ready.emit({})
	await stage.frames(10)
	equal(_starts(stage), 1, "started")
	stage.fixture.set_area("ride", "starting")
	await stage.frames(10)
	equal(stage.shell.screen_name, "ride", "riding")
	equal(_worlds.size(), 1, "the world that was built")
	WorldSlot.stand_in = Callable()


func test_first_start_going_back_while_the_world_is_built_starts_nothing() -> void:
	var stage := await _started_in_a_world()
	stage.press("Back")
	await stage.frames(5)
	equal(stage.shell.screen_name, "start", "the page before the ride")
	await stage.frames(30)
	equal(_starts(stage), 0, "nothing is started")
	WorldSlot.stand_in = Callable()


## Once the start is asked the ride comes: there is no way back that would not be one.
func test_first_start_there_is_no_way_back_once_the_start_is_asked() -> void:
	var stage := await _started_in_a_world()
	var back := stage.shell.screen.find_child("Back", true, false) as Button
	check(not back.disabled, "back while the world is built")
	var line := stage.shell.screen.find_child("SetOff", true, false) as Label
	var stood := line.get_global_rect()
	var bar := stage.shell.screen.find_child("Progress", true, false) as Control
	var bar_stood := bar.get_global_rect()
	_worlds[0].world_ready.emit({})
	while _starts(stage) == 0:
		await stage.frames(1)
	equal(stage.shell.screen_name, "getting_ready", "asked, and not answered")
	check(back.disabled, "not after")
	equal(line.text, str(stage.core.object("preparation").starting_text), "and the line says so")
	equal([line.get_global_rect(), bar.get_global_rect()], [stood, bar_stood], "where it stood")
	stage.shell.screen.escape()
	equal(stage.shell.screen_name, "getting_ready", "and not by Escape")
	# The page may be made anew meanwhile.
	stage.shell.screen.refresh()
	back = stage.shell.screen.find_child("Back", true, false) as Button
	check(back != null and back.disabled, "nor on the page made anew")
	line = stage.shell.screen.find_child("SetOff", true, false) as Label
	equal(line.text, str(stage.core.object("preparation").starting_text), "nor has the line gone back")
	await stage.frames(10)
	equal(stage.shell.screen_name, "ride", "the ride comes")
	equal(_worlds.size(), 1, "in the world that was built")
	WorldSlot.stand_in = Callable()


func test_first_start_a_world_that_cannot_be_built_does_not_hold_the_ride() -> void:
	var stage := await _started_in_a_world()
	_worlds[0].error.emit("no")
	await stage.frames(10)
	equal(_starts(stage), 1, "started all the same")
	WorldSlot.stand_in = Callable()


func test_first_start_a_refused_figure_is_said_at_its_field() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(5)
	var field := _field(stage, "max_heart_rate")
	var why := "The maximum heart rate must be from 100 to 240."
	stage.fixture.fail_with = why
	field.grab_focus()
	field.text = "0"
	field.text_submitted.emit("0")
	await stage.frames(10)
	field = _field(stage, "max_heart_rate")
	equal(field.text, "0", "what was typed stays")
	var note := field.find_child("Refused", false, false) as Control
	check(note != null and note.find_children("*", "Label", true, false).any(
		func(label: Label) -> bool: return label.text == why), "said at the field")
	check(note != null and note.size.y < 60.0, "as tall as its words: %s" % (note.size if note else null))
	field.text = "18"
	field.text_changed.emit("18")
	await stage.frames(3)
	check(field.find_child("Refused", false, false) == null, "gone once he types")


func test_first_start_the_pages_say_that_the_trainer_s_power_counts() -> void:
	var stage := await open()
	var words := "No power meter: the trainer's power counts for now."
	var devices := stage.fixture.object_of("devices").duplicate(true)
	devices.stand_in_text = words
	stage.fixture.set_area("devices", devices)
	for page in ["devices", "settings"]:
		stage.shell.go(page)
		await stage.frames(5)
		check(stage.texts().contains(words), page)


func test_first_start_an_empty_calendar_leads_on() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:empty")
	var calendar := stage.fixture.object_of("calendar").duplicate(true)
	calendar.empty_text = "Nothing here yet. Follow a plan, or just ride."
	stage.fixture.set_area("calendar", calendar)
	stage.shell.go("calendar")
	await stage.frames(5)
	check(stage.texts().contains(str(calendar.empty_text)), "said")
	stage.press("Plans")
	await stage.frames(5)
	equal(stage.shell.screen_name, "plans", "and the way is taken")


## With no coach installed every place that offers him says so, and one press
## leads to where he is installed.
func test_first_start_without_a_coach_every_offer_leads_to_his_settings() -> void:
	var stage := await open()
	var system := stage.fixture.object_of("system").duplicate(true)
	system.coach_state = "not_installed"
	system.coach_text = "The coach is not installed. Install it in Settings > Coach."
	stage.fixture.set_area("system", system)
	var button := Button.new()
	button.theme_type_variation = "Primary"
	UI.asks_coach(button, stage.core.object("system"))
	equal([button.disabled, button.theme_type_variation == "Primary", button.tooltip_text],
		[false, false, str(system.coach_text)], "not the thing to do, and says why")
	button.free()
	await stage.frames(6)
	check(stage.find_text("Ask your coach…") == null, "no field to nobody")
	check(stage.press("Install your coach ›"), "the home page says it")
	await stage.frames(6)
	equal([stage.shell.screen_name, stage.shell.coach_open], ["coach_settings", false], "one press")
	for page: String in ["home", "plans"]:
		stage.shell.go(page)
		await stage.frames(4)
		stage.shell.ask_coach()
		await stage.frames(4)
		equal(stage.shell.screen_name, "coach_settings", "asked on " + page)


func test_first_start_the_drawer_leads_to_the_coach_s_settings() -> void:
	for readiness: String in ["not_installed", "not_logged_in"]:
		var stage := await open()
		stage.fixture.chat().delay = 0.0
		stage.fixture.chat().readiness = readiness
		stage.shell.toggle_coach(true)
		stage.shell.chat.check()
		await stage.frames(10)
		check(stage.press("Coach settings"), "the way is there: " + readiness)
		await stage.frames(6)
		equal([stage.shell.screen_name, stage.shell.coach_open], ["coach_settings", false], readiness)


func test_first_start_a_look_that_wants_the_coach_leads_to_his_settings() -> void:
	var told: Array = []
	var ride := {"coach_look": {"state": "failed", "problem_text": "Not looked at.", "wants_settings": true,
		"retry": null, "ask": null}}
	var card := CoachLookCard.card(ride, func(command: Dictionary) -> void: told.append(command))
	var stage := await open()
	var found := card.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return b.text == "Coach settings")
	equal(found.size(), 1, "the way is on the card")
	(found[0] as Button).pressed.emit()
	stage.shell.coach_command(told[0])
	await stage.frames(6)
	equal(stage.shell.screen_name, "coach_settings", "and leads there")
	card.free()


func test_first_start_a_refused_figure_does_not_follow_the_rider() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(5)
	stage.fixture.fail_with = "The maximum heart rate must be from 100 to 240."
	var field := _field(stage, "max_heart_rate")
	field.grab_focus()
	field.text = "0"
	field.text_submitted.emit("0")
	await stage.frames(10)
	check(_messages(stage).is_empty(), "at the field only: %s" % [_messages(stage)])
	stage.shell.go("home")
	await stage.frames(5)
	check(_messages(stage).is_empty(), "nothing on the next page: %s" % [_messages(stage)])
	await _started_in_a_world(stage)
	equal(stage.shell.screen_name, "getting_ready", "the world first")
	check(_messages(stage).is_empty(), "nothing over the world: %s" % [_messages(stage)])
	WorldSlot.stand_in = Callable()


## Every message the app shows, over the page and in the bar.
func _messages(stage: Stage) -> Array:
	var said: Array = []
	for strip: Node in [stage.shell.notices, stage.shell.status.message]:
		for label: Label in strip.find_children("*", "Label", true, false):
			if label.is_visible_in_tree() and label.text:
				said.append(label.text)
	return said


## The question about rides and sessions lies over every page but neither the loading
## screen nor the ride, also in a window too low for the bar at the foot.
func test_first_start_the_question_about_rides_stays_off_the_loading_screen() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(960, 600)]:
		var stage := await open(window)
		stage.fixture.set_area("link_question", Questions.question(false))
		await stage.frames(5)
		var card := stage.shell.link_card
		check(card.visible, "over the home page")
		await _started_in_a_world(stage)
		equal(stage.shell.screen_name, "getting_ready", "the world first")
		check(not card.visible, "not over the loading screen")
		stage.fixture.set_area("link_question", Questions.question(true))
		await stage.frames(5)
		check(not card.visible, "nor when it changes meanwhile")
		_worlds.back().world_ready.emit({})
		await stage.frames(10)
		stage.shell.go("ride")
		await stage.frames(5)
		check(not card.visible, "nor over the ride")
		stage.shell.go("start")
		await stage.frames(5)
		check(card.visible, "there again after it")
		WorldSlot.stand_in = Callable()


## In a low window the picture gives way, and the page asks for no more than there is.
func test_first_start_the_loading_screen_fits_a_low_window() -> void:
	var stage := await open(Vector2i(960, 600))
	await _started_in_a_world(stage)
	await stage.frames(20)
	equal(stage.shell.screen_name, "getting_ready", "the world first")
	var back := stage.shell.screen.find_child("Back", true, false) as Control
	check(back != null and back.get_global_rect().end.y <= 600.0,
		"the way back is in the window: %s" % (back.get_global_rect() if back else null))
	WorldSlot.stand_in = Callable()
