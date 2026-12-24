extends RealCase
## Virtual gears against the real host and its simulated trainer: the core tells
## the gear, and the ride's keys shift it.


func _gears() -> Dictionary:
	var gears: Variant = live().get("gears")
	return gears if gears is Dictionary else {}


func test_the_keys_shift_in_a_free_ride() -> void:
	var stage := await open_real("gears")
	await take_the_devices()
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	if not await ride_freely():
		return
	var said := []
	stage.core.failed.connect(func(message: String) -> void: said.append(message))
	if not await until(func() -> bool: return live().get("progress") == "riding" and not _gears().is_empty(),
			"a free ride has a gear", 30.0):
		return
	print("gears: ", _gears())
	equal(_gears().mode, CoreTypes.ShiftingWord.SYNCHRO, "synchro, as set by default")
	var was := int(_gears().index)
	stage.key(KEY_UP)
	await until(func() -> bool: return int(_gears().index) == was + 1, "up: a harder one", 5.0)
	stage.key(KEY_DOWN)
	await until(func() -> bool: return int(_gears().index) == was, "down: back again", 5.0)
	stage.key(KEY_G)
	await until(func() -> bool: return _gears().mode == CoreTypes.ShiftingWord.AUTOMATIC, "G: automatic", 5.0)
	stage.key(KEY_G)
	await until(func() -> bool: return _gears().mode == CoreTypes.ShiftingWord.MANUAL, "G: manual", 5.0)
	var front := int(_gears().front)
	stage.key(KEY_LEFT if _gears().can_shift_front_down else KEY_RIGHT)
	await until(func() -> bool: return int(_gears().front) != front, "the other chainring", 5.0)
	equal(said, [], "nothing refused")


## The settings are the core's schema, so its gear settings are there by itself.
func test_the_gear_settings_stand_in_the_settings() -> void:
	var stage := await open_real("gear settings")
	stage.shell.go("settings")
	for key: String in ["ride.virtual_gears", "ride.shifting_mode", "ride.preferred_cadence", "ride.shifting_eagerness"]:
		await until(func() -> bool: return stage.shell.screen.find_children("*", "Control", true, false).any(
			func(n: Node) -> bool: return str(n.get_meta("setting", "")) == key), key, 15.0)
