extends TestCase
## Settings > Rider: the power zones and the heart-rate zones, as the core tells them.

const MISSING := "Set your threshold heart rate to see your heart-rate zones."


func _rider_page(changed: Dictionary, window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	var rider: Dictionary = stage.fixture.object_of("rider").duplicate(true)
	rider.merge(changed, true)
	stage.fixture.set_area("rider", rider)
	stage.shell.go("rider")
	await stage.frames(5)
	return stage


func _zone(number: int, name: String, text: String) -> Dictionary:
	return {"zone": number, "name": name, "low": 0, "high": null, "text": text}


func _at(stage: Stage, text: String) -> Rect2:
	var found := stage.find_text(text) as Control
	check(found != null, "shown: " + text)
	return found.get_global_rect() if found else Rect2()


func test_both_kinds_of_zones_are_shown_one_under_the_other() -> void:
	var stage := await _rider_page({})
	var power := _at(stage, "Power zones")
	var heart := _at(stage, "Heart-rate zones")
	check(heart.position.y > power.end.y, "the heart's under the power's")
	equal(heart.position.x, power.position.x, "in one column")
	_at(stage, "Z7 Sprint")
	_at(stage, "Z5 VO2 max")
	_at(stage, "163–181 bpm")
	check(stage.find_text(MISSING) == null, "nothing is missing")


func test_without_the_heart_rate_one_line_says_what_is_missing() -> void:
	var stage := await _rider_page({"heart_rate_zones": [],
		"heart_rate_zones_missing": "threshold", "heart_rate_zones_missing_text": MISSING})
	var line := _at(stage, MISSING)
	check(line.position.y > _at(stage, "Heart-rate zones").position.y, "under its heading")
	check(stage.find_text("163–181 bpm") == null, "no zones")


func test_zones_of_another_count_are_numbered_and_have_no_names() -> void:
	var stage := await _rider_page({"heart_rate_zones": [_zone(1, "", "under 114 bpm"),
		_zone(2, "", "115–152 bpm"), _zone(3, "", "over 152 bpm")]}, Vector2i(1280, 720))
	for text in ["under 114 bpm", "115–152 bpm", "over 152 bpm"]:
		_at(stage, text)
	var third := _at(stage, "Z3")
	check(third.end.x <= 1280.0, "inside the window")
