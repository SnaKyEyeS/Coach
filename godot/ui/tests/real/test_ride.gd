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
