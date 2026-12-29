extends TestCase
## Before the ride and the rider profile.

const StravaData := preload("res://ui/tests/strava_data.gd")


func test_start_shows_the_choice_and_sends_the_options() -> void:
	var stage := await open()
	stage.shell.go("start")
	await stage.frames()
	var texts := stage.texts()
	for wanted in ["Sweet spot 3 × 12 min", "1 h 10 · estimated load 72 · planned for Fri 25 Dec",
			"167–175 W", "Searching…", "ERG: the trainer holds the target", "100"]:
		check(texts.contains(wanted), wanted)
	stage.press("Trainer")
	await stage.frames()
	equal(stage.fixture.sent[-1], {"choose_power_source": {"source": "trainer"}}, "power source")
	var intensity: Stepper = stage.shell.find_children("*", "", true, false).filter(
		func(n: Node) -> bool: return n is Stepper and n.is_visible_in_tree())[0]
	intensity.more.pressed.emit()
	await stage.frames()
	equal(stage.fixture.sent[-1], {"choose_intensity": {"percent": 101}}, "intensity")
	check(stage.texts().contains("101"), "and shows it")
	check(stage.press("Start"), "Start")
	await stage.frames(5)
	equal(stage.shell.screen_name, "ride", "the ride screen")


func test_start_cannot_be_pressed_with_something_missing() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:empty")
	stage.shell.go("start")
	await stage.frames()
	check(stage.texts().contains("Nothing is chosen yet."), "the reason in words")
	check(not stage.press("Start"), "Start is off")


func test_rider_shows_figures_zones_history_and_answers_a_proposal() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames()
	var texts := stage.texts()
	for wanted in ["under 105 W", "105–143 W", "over 285 W", "Set on Mon 7 Dec 2026. Next test planned Thu 31 Dec.",
			"3.2 W/kg", "Maximum heart rate 198 → 201 bpm", "FTP set to 190 W"]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("moves to Sat 26"), "calendar proposals stay with the coach")
	stage.press("Apply")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "accept", "accepted")
	check(not stage.texts().contains("PROPOSED UPDATE"), "and gone")


func test_rider_field_is_sent_when_changed() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames()
	var fields := stage.shell.find_children("*", "LineEdit", true, false)
	var field := fields[0] as LineEdit
	field.text = "61,5"
	field.text_submitted.emit("61,5")
	await stage.frames()
	equal(stage.fixture.sent[-1], {"set_figure": {"from": "2026-12-23", "value": {"weight_kg": 61.5}}}, "weight")


func test_an_interrupted_ride_takes_the_calendars_place() -> void:
	var stage := await open()
	stage.fixture.interrupt()
	await stage.frames()
	equal(stage.shell.screen_name, "recover", "the screen")
	check(stage.texts().contains("did not finish"), "it says so")
	stage.shell.go("rider")
	stage.shell.go("home")
	equal(stage.shell.screen_name, "recover", "there is no calendar before it is decided")
	check(stage.press("Discard ride"), "Discard ride")
	await stage.frames()
	check(stage.texts().contains("cannot be undone"), "it asks first")
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("discard_unfinished")), [], "nothing yet")
	check(stage.press("Cancel") and stage.press("Carry on where it stopped"), "Carry on")
	await stage.frames()
	equal(stage.fixture.sent[-1].carry_on.from, "same_second", "from where it stopped")
	equal(stage.shell.screen_name, "home", "decided: the calendar")


## Both ways of carrying on, and a reason that holds for both said once.
func test_the_interrupted_ride_draws_the_core_s_offers() -> void:
	var stage := await open()
	stage.fixture.interrupt()
	await stage.frames(5)
	var launch: Dictionary = stage.core.object("launch").duplicate(true)
	var why := "The trainer is not connected yet."
	for offer: Dictionary in launch.unfinished[0].offers:
		if offer.action == "go_on":
			offer.refused_text = why
	stage.fixture.set_area("launch", launch)
	await stage.frames(5)
	for words in ["Carry on where it stopped", "Carry on from the beginning of the step"]:
		var button := stage.find_text(words) as BaseButton
		check(button != null and button.disabled, words + ": refused")
	equal(stage.texts().count(why), 1, "said once")
	check(stage.press("Carry on from the beginning of the step") == false, "not pressable")
	check(stage.press("Save ride"), "it can be saved")
	await stage.frames(3)
	equal(stage.fixture.sent[-1].keys()[0], "save_unfinished", "sent as it is")


func test_a_ride_just_saved_is_sent_from_its_row() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(4)
	stage.fixture.send({"act": {"action": "save"}})
	await stage.frames(8)
	var said: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	var id := str(said.ride.id)
	said.ride.services = [StravaData.intervals_cases(id).asks]
	stage.fixture.set_area("ride_review", said)
	await stage.frames(8)
	check(stage.press("Send"), "its row")
	await stage.frames(4)
	equal(stage.fixture.sent[-1], {"answer_upload": {"id": id, "send": true}}, "sent")
	check(stage.press("Done"), "done")
	await stage.frames(4)
	equal(stage.shell.screen_name, "home", "home")


func test_an_applied_change_of_the_profile_can_be_undone() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames()
	check(stage.press("Apply"), "Apply")
	await stage.frames(4)
	check(stage.press("Undo"), "Undo")
	await stage.frames(4)
	equal(stage.fixture.sent[-1].keys()[0], "undo", "undo")
	check(stage.find_text("Undo") == null, "once")
