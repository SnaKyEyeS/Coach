extends RealCase
## Riding over the real core: the ride's keys, what a notice does and what is
## said when the core goes.


func _start_workout(stage: Stage) -> bool:
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await take_the_devices()
	var step := func(seconds: int, fraction: float) -> Dictionary:
		return {"duration_s": seconds, "target": {"type": "steady", "value": fraction * 100.0, "unit": "percent_ftp"}}
	var result: Dictionary = await stage.core.act("choose", {"ride": {"given": {"name": "Two steps",
		"steps": [step.call(600, 0.5), step.call(600, 0.6)]}}})
	if not result.get("ok", false):
		check(false, "the workout is taken: " + str(result))
		return false
	stage.shell.go("start")
	if not await until(func() -> bool:
			var button := stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, "Start can be pressed", 40.0):
		return false
	stage.press("Start")
	if not await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "riding"):
		return false
	if live().get("progress") == "ready":
		stage.press("Start now")
	return await until(func() -> bool: return live().get("progress") == "riding", "the clock runs")


func _target() -> float:
	var watts: Variant = live().get("target_w")
	return -1.0 if watts == null else float(watts)


func _left() -> float:
	return float(live().get("step_left", {}).get("s", -1.0))


func test_the_keys_of_a_workout() -> void:
	var stage := await open_real("keys")
	if not await _start_workout(stage):
		return
	await get_tree().create_timer(4.0).timeout
	stage.key(KEY_N)
	await until(func() -> bool: return _target() == 132.0, "N: the next step", 10.0)
	await get_tree().create_timer(1.5).timeout
	stage.key(KEY_B)
	await until(func() -> bool: return _target() == 110.0, "B: back, for a step that has just begun", 10.0)
	var left := _left()
	stage.key(KEY_E)
	await until(func() -> bool: return _left() > left + 50.0, "E: one minute more", 10.0)
	var source := str(live().get("power_source_kind"))
	stage.key(KEY_P)
	await until(func() -> bool: return str(live().get("power_source_kind")) != source, "P: the other power meter", 10.0)


## Past the last step the ride ends: asked first. No leaves it going, yes completes it.
func test_a_skip_past_the_last_step_asks_first() -> void:
	var stage := await open_real("skip-to-the-end")
	if not await _start_workout(stage):
		return
	await get_tree().create_timer(3.0).timeout
	stage.key(KEY_N)
	await until(func() -> bool: return _target() == 132.0, "the last step", 10.0)
	await get_tree().create_timer(1.5).timeout
	stage.key(KEY_N)
	await stage.frames(5)
	check(says("End the ride?"), "asked: " + stage.texts())
	var left := _left()
	await get_tree().create_timer(3.0).timeout
	check(live().get("progress") == "riding" and _left() < left - 1.0 and _target() == 132.0,
		"the clock and the target go on while it is asked")
	press("Keep riding")
	await stage.frames(5)
	check(not says("End the ride?") and live().get("progress") == "riding", "no: it goes on")
	stage.key(KEY_N)
	await stage.frames(5)
	press("save")
	await until(func() -> bool: return says("Ride saved"), "yes: saved", 30.0)


## The pause, the way back and the end of a ride, each by the core's offer.
func test_pause_go_on_and_save_by_the_core_s_offers() -> void:
	var stage := await open_real("offers-save")
	await take_the_devices()
	if not await ride_freely():
		return
	await get_tree().create_timer(5.0).timeout
	stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused, with the way on", 10.0)
	check(says("Paused") and says("Space  " + (button_of("go_on") as Button).text.to_lower()), "in the core's words")
	press("go_on")
	await until(func() -> bool: return live().get("progress") == "riding", "the clock runs again", 10.0)
	await stage.frames(5)
	check(button_of("go_on") == null, "the pause is gone")
	stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused again", 10.0)
	press("End ride")
	await stage.frames(3)
	check(says("End the ride?") and button_of("discard") != null, "asked how it is to end")
	press("save")
	await until(func() -> bool: return says("Ride saved"), "saved", 30.0)


func test_discard_is_asked_about_in_the_core_s_words() -> void:
	var stage := await open_real("offers-discard")
	await take_the_devices()
	if not await ride_freely():
		return
	await get_tree().create_timer(3.0).timeout
	stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused", 10.0)
	press("End ride")
	await stage.frames(3)
	press("discard")
	await stage.frames(3)
	check(says("This cannot be undone"), "asked once more")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(says("End the ride?") and button_of("yes discard") == null, "Escape takes the question back")
	press("discard")
	await stage.frames(3)
	press("yes discard")
	await until(func() -> bool: return says("Ride discarded"), "discarded", 30.0)


## The library of a real core: what it holds is listed, and "Ride" leads on.
func test_a_workout_of_the_library_is_ridden_from_the_workouts() -> void:
	var stage := await open_real("workouts")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	stage.shell.go("workouts")
	await until(func() -> bool: return not stage.core.object("library").is_empty(), "the library is there")
	await stage.frames(5)
	var count: int = stage.core.object("library").workouts.size()
	print("      library of a new data directory: %d workouts" % count)
	if count == 0:
		check(says("No workouts yet."), "said")
		return
	var ride := stage.shell.screen.find_child("Ride", true, false) as Button
	ride.pressed.emit()
	await until(func() -> bool: return stage.shell.screen_name == "start", "before the ride", 20.0)
