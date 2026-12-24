extends RealCase
## What the final core offers, over the real core.


func test_a_refused_key_is_said_and_the_trainer_can_be_released() -> void:
	var stage := await open_real("release")
	await take_the_devices()
	stage.shell.go("devices")
	await until(func() -> bool: return says("Release the trainer"), "offered on the device", 20.0)
	for found: Dictionary in stage.core.object("devices").get("remembered", []):
		if found.get("release") != null:
			press("release " + str(found.address))
			await stage.frames(5)
	await until(func() -> bool: return stage.shell.screen.get("_released").size() > 0, "answered", 20.0)
	var answer: String = str(stage.shell.screen.get("_released").values()[0]) if not stage.shell.screen.get("_released").is_empty() else ""
	print("released: " + answer)
	check(not answer.is_empty() and says(answer), "the answer's sentence is shown")

	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	var step := {"duration_s": 600, "target": {"type": "steady", "value": 50.0, "unit": "percent_ftp"}}
	await stage.core.act("choose", {"ride": {"given": {"name": "Two", "steps": [step, step]}}})
	stage.shell.go("start")
	await until(func() -> bool:
		var button := stage.find_text("Start") as BaseButton
		return button != null and not button.disabled, "Start can be pressed", 40.0)
	stage.press("Start")
	await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "riding")
	if live().get("progress") == "ready":
		stage.press("Start now")
	await until(func() -> bool: return live().get("progress") == "riding", "the clock runs")
	var said := []
	stage.core.failed.connect(func(message: String) -> void: said.append(message))
	stage.key(KEY_N)
	await until(func() -> bool: return not said.is_empty(), "N in the first second is refused", 5.0)
	if not said.is_empty():
		print("refused: ", said[0])
		check(stage.shell.notices.visible and says(said[0]), "and the sentence is on the ride screen")


func test_the_place_in_a_world_is_told_on_its_road() -> void:
	var stage := await open_real("world")
	await take_the_devices()
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await stage.core.act("choose", {"ride": "free"})
	stage.shell.go("start")
	if not await until(func() -> bool:
			var list := button_of("world") as OptionButton
			return list != null and list.item_count > 1, "the worlds", 30.0):
		return
	var worlds := button_of("world") as OptionButton
	for i in worlds.item_count:
		if worlds.get_item_text(i) == "The Larch Climb":
			worlds.select(i)
			worlds.item_selected.emit(i)
	await until(func() -> bool: return says("of climbing"), "its route in a line", 20.0)
	await stage.frames(10)
	await until(func() -> bool:
		var button := stage.find_text("Start") as BaseButton
		return button != null and not button.disabled, "Start can be pressed", 40.0)
	stage.press("Start")
	await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "riding", 90.0)
	if live().get("progress") == "ready":
		stage.press("Start now")
	await get_tree().create_timer(6.0).timeout
	var line := str(live().get("place_line"))
	print("place: " + line)
	check(line.contains("Larch"), "the core's line names the world")
	# A free ride says it on the road (B3): the lap in the rail,
	# not once more in a line. The pieces draw it, so no label holds it.
	var layout := stage.shell.screen.get(&"layout") as Control
	equal(str((layout.get(&"vitals") as Control).get(&"place")), "", "not said twice")
	var road := layout.get(&"road_graph") as Control
	check(road.visible, "the road's graph")
	var rail: Object = (layout.get(&"rail") as Object).get(&"road")
	equal(str(rail.get(&"lap")), str(int(live().road.lap) + 1), "the core's lap")
