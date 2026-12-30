extends TestCase
## Which graphics card the interface is on: told to the core, and the app ended
## to be started on another where it says so. And the three qualities with the
## core's line under them.

const GraphicsCard := preload("res://ui/graphics_card.gd")

const INTEGRATED := RenderingDevice.DEVICE_TYPE_INTEGRATED_GPU


func _reports(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool:
		return command.has("report_graphics")).map(func(command: Dictionary) -> Dictionary:
			return command.report_graphics)


## A card told on `stage`; how often the app was to end is in `ends`.
func _card(stage: Stage, ends: Array, card: String, type: int, number: String) -> void:
	stage.add_child(GraphicsCard.new(stage.core, func() -> void: ends.append(true), card, type, number))
	await stage.frames(4)


func test_the_card_is_told_and_the_app_ends_where_the_core_says_so() -> void:
	var stage := await open()
	stage.fixture.starts_again = true
	var ends: Array = []
	await _card(stage, ends, "Some graphics", INTEGRATED, "0")
	equal(_reports(stage), [{"number": 0, "name": "Some graphics", "kind": "integrated",
		"is_at_start": true}], "what is told")
	equal(ends.size(), 1, "ends")
	# A core joined again is told, and moves nobody.
	stage.core.connection_changed.emit("ready")
	await stage.frames(4)
	equal(_reports(stage).size(), 2, "told again")
	equal(_reports(stage)[1].is_at_start, false, "not at its start")
	equal(ends.size(), 1, "not ended again")


func test_it_stays_where_the_core_does_not_say() -> void:
	var stage := await open()
	var ends: Array = []
	await _card(stage, ends, "A card", RenderingDevice.DEVICE_TYPE_DISCRETE_GPU, "")
	equal(_reports(stage), [{"number": null, "name": "A card", "kind": "dedicated",
		"is_at_start": true}], "no launcher, no number")
	equal(ends.size(), 0, "stays")


func test_without_a_window_nothing_is_told() -> void:
	var stage := await open()
	await _card(stage, [], "", RenderingDevice.DEVICE_TYPE_OTHER, "0")
	equal(_reports(stage), [], "no card")


func test_the_quality_has_three_levels_and_the_core_s_line() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(4)
	var levels := func() -> Array:
		return stage.shell.screen.find_children("*", "Button", true, false).filter(
			func(button: Button) -> bool:
				return str(button.get_meta("focus_key", "")).begins_with("worlds.quality=")).map(
			func(button: Button) -> String: return button.text)
	equal(levels.call(), ["Low", "Medium", "High"], "three levels")
	for line: String in ["No dedicated graphics card found. High may not run smoothly.",
			"Applies the next time you open Coach.", ""]:
		var settings := stage.fixture.object_of("settings").duplicate(true)
		for item: Dictionary in settings.items:
			if item.key == "worlds.quality":
				item.help = line
		stage.fixture.set_area("settings", settings)
		await stage.frames(5)
		if line:
			check(stage.texts().contains(line), "says: " + line)
		else:
			check(not stage.texts().contains("High may not"), "and nothing else")
			check(not stage.texts().contains("Applies the next time"), "gone again")
