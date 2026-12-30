extends TestCase
## What a rider meets who starts with nothing: faults of a first start, each as
## it was seen.

const SummaryTest := preload("res://ui/tests/test_summary.gd")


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


func test_first_start_that_claude_is_missing_is_said_once() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:empty")
	stage.fixture.chat().readiness = "not_installed"
	stage.shell.toggle_coach(true)
	stage.shell.chat.check()
	await stage.frames(10)
	equal(stage.texts().count("Claude Code is not installed"), 1, "said once")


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
