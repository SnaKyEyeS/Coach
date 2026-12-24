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
