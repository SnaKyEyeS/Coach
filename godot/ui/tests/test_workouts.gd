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
	equal(dialog.file_mode, FileDialog.FILE_MODE_OPEN_FILES, "several may be chosen")
	dialog.files_selected.emit(PackedStringArray(["/home/rider/Openers.zwo"]))
	await stage.frames(8)
	equal(stage.fixture.sent.slice(before), [{"import_file": {"path": "/home/rider/Openers.zwo"}}], "sent once")
	check(stage.texts().contains("Imported “Openers”."), "said")
	equal(_rides(stage).size(), library.workouts.size() + 1, "listed")
	check(is_instance_valid(dialog) and dialog.is_inside_tree(), "the dialog outlives the rebuild")


func test_a_failed_import_says_why() -> void:
	var stage := await _at_the_workouts(_library())
	stage.fixture.fail_with = "notes.txt: is not a workout file this app knows"
	stage.shell.screen.call("import_files", PackedStringArray(["/home/rider/notes.txt"]))
	await stage.frames(8)
	check(stage.texts().contains("is not a workout file this app knows"), "the core's reason")
	check(not stage.texts().contains("Imported"), "nothing claimed")


## The core answers each file for itself; the fixture's answers are given in
## place of its own.
class Answers extends Node:
	var given: Array = []
	var asked: Array = []

	signal reply(result: Dictionary)

	## The fixture, whose states are still shown.
	var states: Node

	func state(area: String) -> Dictionary:
		return states.state(area)

	func send(command: Variant) -> Signal:
		asked.append(command)
		(func() -> void: reply.emit(given.pop_front())).call_deferred()
		return reply


static func _came(imported: Dictionary) -> Dictionary:
	return {"ok": true, "answer": {"imported": imported}}


static func _refused(why: String, kind := "bad_file") -> Dictionary:
	return {"ok": false, "failure": {"kind": kind, "message": why, "details": []}}


func test_several_files_are_said_together() -> void:
	var stage := await _at_the_workouts(_library())
	var answers := Answers.new()
	answers.given = [_came({"ride": {"ride": "a", "is_known": false}}), _came({"ride": {"ride": "b", "is_known": true}}),
		_refused("c.fit: is cut short"), _came({"course": {"course": "d", "has_altitude": false, "left_out": []}}),
		_came({"ride": {"ride": "e", "is_known": false}})]
	var proxy: CoreProxy = stage.shell.core
	var real: Node = proxy.backend
	answers.states = real
	proxy.backend = answers
	var said_to_fail: Array[String] = []
	proxy.failed.connect(func(message: String) -> void: said_to_fail.append(message))
	var paths := PackedStringArray(["/r/a.fit", "/r/b.fit", "/r/c.fit", "/r/d.gpx", "/r/e.fit"])
	stage.shell.screen.call("import_files", paths)
	await stage.frames(12)
	var asked: Array = answers.asked.duplicate()
	proxy.backend = real
	answers.free()
	equal(asked.map(func(command: Dictionary) -> String: return command.import_file.path),
		Array(paths), "one command a file, in order")
	for line: String in ["Imported 3 of 5 files: 2 rides, 1 route.", "1 ride was there already.",
			"d.gpx has no altitude, so its route is flat.", "1 file was refused:", "c.fit: is cut short"]:
		check(stage.texts().contains(line), "said: " + line)
	equal(said_to_fail, [] as Array[String], "no notice a file")


func test_a_lost_core_ends_an_import_and_it_outlives_the_screen() -> void:
	var stage := await _at_the_workouts(_library())
	var answers := Answers.new()
	answers.given = [_came({"ride": {"ride": "a", "is_known": false}}),
		_refused("The core is not connected.", "disconnected")]
	var proxy: CoreProxy = stage.shell.core
	var real: Node = proxy.backend
	answers.states = real
	proxy.backend = answers
	stage.shell.screen.call("import_files", PackedStringArray(["/r/a.fit", "/r/b.fit", "/r/c.fit"]))
	stage.shell.go("home")
	await stage.frames(12)
	var tried := answers.asked.size()
	proxy.backend = real
	answers.free()
	equal(tried, 2, "the third is not tried")
	equal(stage.shell.imports.refused, PackedStringArray(["Stopped at b.fit: The core is not connected."]), "said")
	check(not stage.shell.imports.is_running(), "over")


func test_what_else_a_file_may_hold_is_said() -> void:
	var said := preload("res://ui/screens/workouts/workouts_screen.gd").said
	var none: Array[CoreTypes.WorkoutCard] = []
	equal(said.call({"plan": {"workouts": 13, "sessions": 1}}, none),
		"Imported a plan: 13 workouts, 1 session.", "a plan")
	equal(said.call({"workout": {"workout": "x", "left_out": ["the cadence"]}}, none),
		"Imported a workout. Left out: the cadence.", "what was left out")
	equal(said.call({"ride": {"ride": "x", "is_known": true}}, none),
		"That file is a ride you have already.", "a known ride")
