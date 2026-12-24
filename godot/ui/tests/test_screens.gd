extends TestCase
## Before the ride and the rider profile.


func test_start_shows_the_choice_and_sends_the_options() -> void:
	var stage := await open()
	stage.shell.go("start")
	await stage.frames()
	var texts := stage.texts()
	for wanted in ["Sweet spot 3 × 12 min", "1 h 10 · estimated load 72 · planned for Fri 25 Dec",
			"167–175 W", "Searching…", "ERG: the trainer holds the target", "100 %"]:
		check(texts.contains(wanted), wanted)
	stage.press("Trainer")
	await stage.frames()
	equal(stage.fixture.sent[-1], {"choose_power_source": {"source": "trainer"}}, "power source")
	stage.press("+")
	await stage.frames()
	equal(stage.fixture.sent[-1], {"choose_intensity": {"percent": 101}}, "intensity")
	check(stage.texts().contains("101 %"), "and shows it")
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
	for wanted in ["under 105 W", "105–143 W", "over 285 W", "Set on 7 Dec 2026. Next test planned Thu 31 Dec.",
			"3.2 W/kg", "Maximum heart rate 198 → 201 bpm", "FTP set to 190 W"]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("moves to Sat 26"), "calendar proposals stay with the coach")
	stage.press("Accept")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "accept", "accepted")
	check(not stage.texts().contains("PROPOSED UPDATE"), "and gone")


func test_rider_field_is_sent_when_changed() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames()
	var fields := stage.shell.find_children("*", "LineEdit", true, false)
	fields[0].text = "61,5"
	fields[0].text_submitted.emit("61,5")
	await stage.frames()
	equal(stage.fixture.sent[-1], {"set_figure": {"from": "2026-12-23", "value": {"weight_kg": 61.5}}}, "weight")
