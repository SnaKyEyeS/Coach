extends Node
## The interface over the real core: a host with simulated devices on a data
## directory of its own. It goes through the screens by the buttons a rider would
## press, rides, saves, and takes a picture of each step. Run by `real-core.sh`.

const Client := preload("res://core/core_client.gd")

var _out := ""
var _stage: Stage
var _bad := 0


func _ready() -> void:
	var client := Client.new()
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--data="):
			client.data_directory = argument.trim_prefix("--data=")
		elif argument.begins_with("--runtime="):
			client.runtime_directory = argument.trim_prefix("--runtime=")
		elif argument.begins_with("--out="):
			_out = argument.trim_prefix("--out=")
	DirAccess.make_dir_recursive_absolute(_out)
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", client)
	add_child(_stage)
	await _run()
	print("real-core: %s" % ("DONE" if _bad == 0 else "%d step(s) failed" % _bad))
	get_tree().quit(0 if _bad == 0 else 1)


func _run() -> void:
	if not await _until("the core is ready", func() -> bool: return _stage.core.status() == "ready"):
		return
	await _shot("home")
	_stage.shell.go("rider")
	await _shot("rider")
	_stage.shell.go("home")
	await _stage.frames(5)
	if not _press("Ride"):
		return
	await _until("the start screen", func() -> bool: return _stage.shell.screen_name == "start")
	if not await _until("Start can be pressed", func() -> bool:
			var button := _stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, 30.0):
		await _shot("start-blocked")
		return
	await _shot("start")
	_press("Start")
	if not await _until("the ride screen", func() -> bool: return _stage.shell.screen_name == "ride", 30.0):
		return
	_press("Start now")
	await _wait(12.0)
	await _shot("ride")
	_stage.key(KEY_SPACE)
	await _wait(1.5)
	await _shot("ride-paused")
	if not _press("End ride"):
		return
	await _stage.frames(5)
	if not _press("Save ride"):
		return
	await _until("the ride is saved", func() -> bool: return _stage.find_text("Ride saved") != null, 30.0)
	await _shot("ride-saved")
	_press("Back to the calendar")
	await _until("the calendar again", func() -> bool: return _stage.shell.screen_name == "home")
	await _shot("home-after")


func _press(text: String) -> bool:
	var pressed := _stage.press(text)
	if not pressed:
		_bad += 1
		print("real-core: no button “%s”. The screen says:\n%s" % [text, _stage.texts()])
	return pressed


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func _until(what: String, done: Callable, limit := 15.0) -> bool:
	var end := Time.get_ticks_msec() + int(limit * 1000)
	while not done.call():
		if Time.get_ticks_msec() > end:
			_bad += 1
			print("real-core: waited in vain: %s. The screen says:\n%s" % [what, _stage.texts()])
			return false
		await get_tree().process_frame
	await _stage.frames(5)
	return true


func _shot(name_: String) -> void:
	await _stage.frames(5)
	await RenderingServer.frame_post_draw
	_stage.get_texture().get_image().save_png(_out.path_join(name_ + ".png"))
