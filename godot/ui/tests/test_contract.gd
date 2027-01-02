extends TestCase
## The interface reads only what the core's golden examples have. The examples
## are the crate's own (`refresh_fixtures.sh` copies them).
##
## Two checks. Every screen is made over every golden phase: a `state.key` that
## is not there is a script error, which fails the run. A read that would pass in
## silence (`get`, `has`, `Format.text`, `["key"]`) must name a key that some
## golden example has, or be listed below with where it comes from. The second
## check knows names, not whole paths.

const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const GOLDEN := ["states.json", "answers.json", "commands.json", "failures.json", "pages.json",
	"follow.json", "editor.json", "link.json", "fitness.json"]
## The chat's, which the core's crate does not hold: the providers' cards.
const CHAT_GOLDEN := ["providers.json"]
const PHASES := ["empty", "before the ride", "in the ride", "after the ride", "after a crash",
	"after a crash in a workout", "in a world", "connected", "changed without asking", "after a test", "paused"]
## Read, but in no golden example: a field the core's source declares, which the
## examples never show. Named with that source, where the field is looked for.
const DECLARED := {
	"coach_text": "coach-app-core/src/system.rs",
	"backup_text": "coach-app-core/src/system.rs",
	"not_listed_text": "coach-app-core/src/coach/preview.rs",
	"day_text": "coach-app-core/src/coach.rs",
	"delete_confirm_text": "coach-app-core/src/coach.rs",
	"riders_own": "coach-app-core/src/coach.rs",
}
## Not the core's states: what the chat service tells, a command's result, and
## the interface's own dictionaries.
const NOT_STATES := ["area", "ok", "conversation", "live",
	"message", "messages", "speaker", "summary", "sessions", "coach_settings",
	"retry_text", "is_home", "picker", "move", "answering", "edit_here", "looked", "working", "looked_text"]


static func _crates() -> String:
	return ProjectSettings.globalize_path("res://").path_join("../crates")


func test_the_golden_examples_are_the_crate_s() -> void:
	for file in GOLDEN:
		var ours := FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/" + file)
		var theirs := FileAccess.get_file_as_string(_crates().path_join("coach-app-core/tests/golden/" + file))
		check(not theirs.is_empty() and ours == theirs, file + ": run ui/dev/refresh_fixtures.sh")
	for file in CHAT_GOLDEN:
		var ours := FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/" + file)
		var theirs := FileAccess.get_file_as_string(_crates().path_join("coach-chat/tests/golden/" + file))
		check(not theirs.is_empty() and ours == theirs, file + ": run ui/dev/refresh_fixtures.sh")


func test_every_key_read_in_silence_exists() -> void:
	var known := {}
	for file in GOLDEN + CHAT_GOLDEN:
		_gather(JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/" + file)), known)
	for key: String in DECLARED:
		var source := FileAccess.get_file_as_string(_crates().path_join(DECLARED[key]))
		check(source.contains("pub %s:" % key), "%s is still a field in %s" % [key, DECLARED[key]])
	var reads := RegEx.create_from_string("\\.(?:get|has)\\(\\s*\"([A-Za-z_]+)\"|Format\\.text\\([^,\\n]+,\\s*\"([A-Za-z_]+)\"|\\w\\[\\s*\"([a-z_]+)\"\\s*\\]")
	var unknown := PackedStringArray()
	var read := {}
	for path in _scripts("res://ui"):
		for found in reads.search_all(FileAccess.get_file_as_string(path)):
			var key := found.get_string(1) + found.get_string(2) + found.get_string(3)
			read[key] = true
			if not (known.has(key) or DECLARED.has(key) or key in NOT_STATES):
				unknown.append("%s in %s" % [key, path])
	equal(unknown, PackedStringArray(), "keys no golden example has")
	# An entry nobody needs would let a wrong read of its name pass later.
	var unused := (DECLARED.keys() + NOT_STATES).filter(func(key: String) -> bool: return not read.has(key))
	equal(unused, [], "listed, and read by no script")


func _gather(value: Variant, into: Dictionary) -> void:
	if value is Dictionary:
		for key in value:
			into[key] = true
			_gather(value[key], into)
	elif value is Array:
		for one in value:
			_gather(one, into)


## The interface's own scripts: not the tests, the development tools or the look.
func _scripts(under: String) -> PackedStringArray:
	var out := PackedStringArray()
	for file in DirAccess.get_files_at(under):
		if file.ends_with(".gd"):
			out.append(under.path_join(file))
	for directory in DirAccess.get_directories_at(under):
		# `data/core` is the reading layer, generated from the core's own types: a
		# field there is one by construction, whether an example has it or not.
		if not directory in ["tests", "dev", "design"] and under.path_join(directory) != "res://ui/data/core":
			out.append_array(_scripts(under.path_join(directory)))
	return out


func test_every_screen_is_made_over_every_golden_phase() -> void:
	for phase: String in PHASES:
		var stage := await open(Vector2i(1440, 900), "golden:" + phase)
		for screen in ["home", "start", "rider", "devices", "settings", "workouts", "plans", "plan",
				"plan_grid"]:
			stage.shell.go(screen)
			await stage.frames(2)
		if not stage.core.object("launch").get("unfinished", []).is_empty():
			stage.shell.go("recover")
			await stage.frames(2)
		var ride: Variant = stage.core.content("ride")
		if ride is Dictionary or str(ride) != "idle":
			stage.shell.go("ride")
			await stage.frames(4)
		stage.shell.go("home")
		await stage.frames(2)
		if stage.shell.screen_name == "home":
			stage.shell.toggle_coach(true)
			await stage.frames(3)
			stage.shell.toggle_coach(false)
			var open: Variant = stage.core.object("review").get("open")
			if open:
				stage.shell.screen.open_ride(str(open.id))
				await stage.frames(3)
				stage.shell.close_popover()
			stage.shell.go("calendar")
			await stage.frames(3)
			for week: Dictionary in stage.core.object("calendar").get("weeks", []):
				for day: Dictionary in week.days:
					for card: Dictionary in day.cards:
						if card.get("session") != null and card.status != "done":
							PlannedPopup.open(stage.shell, card)
							await stage.frames(2)
							stage.shell.close_popover()
		check(stage.shell.screen != null, phase)


## A phase has no plan and no workout open: these examples stand beside the phases.
func test_what_stands_open_is_made_over_its_golden_example() -> void:
	var stage := await open(Vector2i(1440, 900), "golden:before the ride")
	var golden: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	for area: String in ["open_plan", "plan_grid", "workout_editor"]:
		stage.fixture.set_area(area, golden[area + ", open"].state[area])
	for screen: String in ["plan", "plan_grid"]:
		stage.shell.go(screen)
		await stage.frames(4)
		equal(stage.shell.screen_name, screen, "shown")
	stage.shell.go("workouts")
	await stage.frames(2)
	stage.shell.show_editor()
	await stage.frames(4)
	check(stage.shell.editor_dialog != null, "the workout editor is up")
	stage.shell.close_editor()
	stage.shell.go("settings")
	await stage.frames(4)
	stage.shell.screen.open_gearing()
	await stage.frames(4)
	check(stage.shell.popover != null, "the gearing editor is up")
