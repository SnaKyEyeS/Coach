extends TestCase
## The library: what each workout amounts to, and "Ride" on it, by pointer or by
## keys.


func _library() -> Dictionary:
	var states: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	for name_of: String in states:
		if states[name_of].state.has("library") and not states[name_of].state.library.workouts.is_empty():
			return states[name_of].state.library.duplicate(true)
	return {}


func _at_the_workouts(library: Dictionary) -> Stage:
	var stage := await open()
	stage.fixture.set_area("library", library)
	stage.shell.go("workouts")
	await stage.frames(6)
	return stage


func _rides(stage: Stage) -> Array:
	return stage.shell.screen.find_children("Ride", "Button", true, false)


func test_each_workout_has_its_figures_and_its_button() -> void:
	var library := _library()
	check(not library.is_empty(), "an example library")
	var stage := await _at_the_workouts(library)
	equal(_rides(stage).size(), library.workouts.size(), "one each")
	for workout: Dictionary in library.workouts:
		check(stage.texts().contains(str(workout.name)), str(workout.name))
		check(stage.texts().contains(str(workout.preview.duration.text)), "its duration")
		if workout.plan:
			check(stage.texts().contains(str(workout.plan.name).to_upper()), "under its plan")
	check(stage.texts().contains("estimated load"), "the load")


func test_ride_chooses_the_workout_and_goes_on() -> void:
	var library := _library()
	var stage := await _at_the_workouts(library)
	var before := stage.fixture.sent.size()
	(_rides(stage)[1] as Button).pressed.emit()
	await stage.frames(6)
	equal(stage.fixture.sent[before], {"choose": {"ride": {"workout": library.workouts[1].id}}}, "chosen")
	equal(stage.shell.screen_name, "start", "before the ride")


func test_arrows_and_enter() -> void:
	var library := _library()
	var stage := await _at_the_workouts(library)
	equal(stage.gui_get_focus_owner(), _rides(stage)[0], "the first has the keyboard")
	stage.key(KEY_DOWN)
	await stage.frames(2)
	equal(stage.gui_get_focus_owner(), _rides(stage)[1], "down")
	stage.key(KEY_UP)
	await stage.frames(2)
	stage.key(KEY_DOWN)
	await stage.frames(2)
	var before := stage.fixture.sent.size()
	stage.key(KEY_ENTER)
	await stage.frames(6)
	equal(stage.fixture.sent[before], {"choose": {"ride": {"workout": library.workouts[1].id}}}, "Enter")


## Without an FTP the core gives no load and says why.
func test_why_it_cannot_be_ridden_is_said() -> void:
	var library := _library()
	library.workouts[0].preview.load = null
	library.workouts[0].preview.problem_text = "Set your FTP to ride this: its targets are a share of it."
	var stage := await _at_the_workouts(library)
	check(stage.texts().contains("Set your FTP to ride this"), "the core's sentence")


func test_an_empty_library_says_so() -> void:
	var library := _library()
	library.workouts = []
	var stage := await _at_the_workouts(library)
	check(stage.texts().contains("There are no workouts yet"), "said")
	check(stage.press("Ask your coach"), "and a way on")
	await stage.frames(5)
	equal(stage.shell.screen_name, "home", "to the coach")
	check(stage.find_text("Free ride", stage.shell.screen) == null, "who is open")


func _import_button(stage: Stage) -> Button:
	return stage.shell.screen.find_child("Import", true, false) as Button


func test_a_file_is_imported_once_and_said() -> void:
	var library := _library()
	var stage := await _at_the_workouts(library)
	var button := _import_button(stage)
	check(button != null and button.text == "Import…", "the button")
	button.pressed.emit()
	button.pressed.emit()
	var dialog: FileDialog = stage.shell.screen.get("file_dialog")
	check(dialog.filters[-1].ends_with("All files"), "any file may be chosen")
	var before := stage.fixture.sent.size()
	dialog.file_selected.emit("/home/rider/Openers.zwo")
	await stage.frames(8)
	equal(stage.fixture.sent.slice(before), [{"import_file": {"path": "/home/rider/Openers.zwo"}}], "sent once")
	check(stage.texts().contains("Imported “Openers”."), "said")
	equal(_rides(stage).size(), library.workouts.size() + 1, "listed")
	check(is_instance_valid(dialog) and dialog.is_inside_tree(), "the dialog outlives the rebuild")


func test_a_failed_import_says_why() -> void:
	var stage := await _at_the_workouts(_library())
	stage.fixture.fail_with = "notes.txt: is not a workout file this app knows"
	stage.shell.screen.call("import_file", "/home/rider/notes.txt")
	await stage.frames(8)
	check(stage.texts().contains("is not a workout file this app knows"), "the core's reason")
	check(not stage.texts().contains("Imported"), "nothing claimed")


func test_what_else_a_file_may_hold_is_said() -> void:
	var said := preload("res://ui/screens/workouts/workouts_screen.gd").said
	var none: Array[CoreTypes.WorkoutCard] = []
	equal(said.call({"plan": {"workouts": 13, "sessions": 1}}, none),
		"Imported a plan: 13 workouts, 1 session.", "a plan")
	equal(said.call({"workout": {"workout": "x", "left_out": ["the cadence"]}}, none),
		"Imported a workout. Left out: the cadence.", "what was left out")
	equal(said.call({"ride": {"ride": "x", "is_known": true}}, none),
		"That file is a ride you have already.", "a known ride")
