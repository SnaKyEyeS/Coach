extends RealCase
## The moment after the start was asked, with a core that does not answer: a second look at
## the loading screen, which has no way back then.

const Fakes := preload("res://ui/tests/test_first_start.gd")


## The page is held at the asked start by a host that stands still, and then dies: the
## rider is not left on a screen without a way out.
func test_a_core_that_dies_on_the_asked_start_leaves_no_dead_end() -> void:
	var worlds: Array = []
	WorldSlot.stand_in = func() -> Control:
		var world := Fakes.SlowWorld.new()
		worlds.append(world)
		return world
	var stage := await open_real("dies-on-start")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await take_the_devices()
	await stage.core.act("choose", {"ride": "free"})
	await stage.core.act("choose_place", {"place": {"world": "flemish_sky"}})
	stage.shell.go("start")
	await until(func() -> bool:
		return stage.core.object("preparation").get("can_start", false) and button_of("Start") != null,
		"ready to start", 40.0)
	press("Start")
	await stage.frames(10)
	equal(stage.shell.screen_name, "getting_ready", "the loading screen")
	var pid := host_pid()
	OS.execute("kill", ["-STOP", str(pid)])
	worlds.back().world_ready.emit({})
	await stage.frames(20)
	equal(stage.shell.screen_name, "getting_ready", "asked, and no answer")
	var asked_at := Time.get_ticks_msec()
	await until(func() -> bool: return stage.shell.screen_name != "getting_ready", "a core that hangs: the page is left", 40.0)
	print("a core that hangs: %s after %d ms" % [stage.shell.screen_name, Time.get_ticks_msec() - asked_at])
	print("said: ", says("Coach is not responding"))
	OS.kill(pid)
	OS.execute("kill", ["-CONT", str(pid)])
	await until(func() -> bool: return stage.core.status() == "ready" and host_pid() != pid, "started again", 60.0)
	print("then: ", stage.shell.screen_name)
	WorldSlot.stand_in = Callable()


func test_a_core_that_is_killed_on_the_asked_start_leaves_no_dead_end() -> void:
	var worlds: Array = []
	WorldSlot.stand_in = func() -> Control:
		var world := Fakes.SlowWorld.new()
		worlds.append(world)
		return world
	var stage := await open_real("killed-on-start")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await take_the_devices()
	await stage.core.act("choose", {"ride": "free"})
	await stage.core.act("choose_place", {"place": {"world": "flemish_sky"}})
	stage.shell.go("start")
	await until(func() -> bool:
		return stage.core.object("preparation").get("can_start", false) and button_of("Start") != null,
		"ready to start", 40.0)
	press("Start")
	await stage.frames(10)
	var pid := host_pid()
	OS.execute("kill", ["-STOP", str(pid)])
	worlds.back().world_ready.emit({})
	await stage.frames(20)
	equal(stage.shell.screen_name, "getting_ready", "asked, and no answer")
	var asked_at := Time.get_ticks_msec()
	OS.kill(pid)
	await until(func() -> bool: return stage.shell.screen_name != "getting_ready", "a core that dies: the page is left", 40.0)
	print("a core that dies: %s after %d ms" % [stage.shell.screen_name, Time.get_ticks_msec() - asked_at])
	WorldSlot.stand_in = Callable()
