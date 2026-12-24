class_name RealCase
extends TestCase
## Tests against a real host with simulated devices: see `real-tests.sh`. Each
## test has a data directory and a host of its own.

const Client := preload("res://core/core_client.gd")

var client: Client
var data := ""


## The interface over a host that is started for an empty directory `name`,
## once it is ready.
func open_real(name_of: String) -> Stage:
	close()
	data = OS.get_environment("COACH_TEST_ROOT").path_join(name_of)
	client = Client.new()
	client.data_directory = data
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", client)
	add_child(_stage)
	await until(func() -> bool: return _stage.core.status() == "ready", "the core is ready")
	await _stage.frames(5)
	return _stage


## Waits until something is so, and checks that it came.
func until(is_so: Callable, what: String, seconds := 30.0) -> bool:
	var end := Time.get_ticks_msec() + int(seconds * 1000)
	while not is_so.call() and Time.get_ticks_msec() < end:
		await get_tree().process_frame
	var came: bool = is_so.call()
	check(came, what + ("" if came else "; the screen says:\n" + _stage.texts()))
	return came


func says(words: String) -> bool:
	return _stage.texts().contains(words)


func host_pid() -> int:
	var lock: Variant = JSON.parse_string(FileAccess.get_file_as_string(data.path_join("host.lock")))
	return int(lock.pid)


func button_of(focus_key: String) -> BaseButton:
	for node in _stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and node.is_visible_in_tree():
			return node
	return null


## Presses a button by its focus key, else by its text.
func press(what: String) -> bool:
	var button := button_of(what)
	if not button or button.disabled:
		return _stage.press(what)
	button.pressed.emit()
	return true


func live() -> Dictionary:
	var ride: Variant = _stage.core.object("live_ride").get("ride")
	return ride if ride is Dictionary else {}


## The simulated devices, found and taken into use on the Devices screen.
func take_the_devices() -> void:
	_stage.shell.go("devices")
	var core := _stage.core
	await until(func() -> bool: return core.object("devices").get("nearby", []).size() >= 3, "three found", 40.0)
	for found: Dictionary in core.object("devices").get("nearby", []).duplicate():
		await core.act("remember_device", {"address": found.address})
	await until(func() -> bool:
		var remembered: Array = core.object("devices").get("remembered", [])
		return remembered.filter(func(d: Dictionary) -> bool: return d.connection == "connected").size() >= 3,
		"connected", 40.0)


## A free ride under way, from the screen before the ride.
func ride_freely() -> bool:
	# A ride needs an FTP, a free one too.
	await _stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await _stage.core.act("choose", {"ride": "free"})
	_stage.shell.go("start")
	if not await until(func() -> bool:
			var button := _stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, "Start can be pressed", 40.0):
		return false
	_stage.press("Start")
	if not await until(func() -> bool: return _stage.shell.screen_name == "ride" and not live().is_empty(), "riding"):
		return false
	if live().get("progress") == "ready":
		_stage.press("Start now")
	return await until(func() -> bool: return live().get("progress") == "riding", "the clock runs")
