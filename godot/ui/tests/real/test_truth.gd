extends RealCase
## What is said when the real core goes, and what it has to tell.


func test_the_core_killed_and_frozen_during_a_ride() -> void:
	var stage := await open_real("killed")
	await take_the_devices()
	if not await ride_freely():
		return
	await get_tree().create_timer(5.0).timeout
	var pid := host_pid()
	OS.execute("kill", ["-STOP", str(pid)])
	var silent := await until(func() -> bool: return says("Coach is not responding. What you see is old."),
		"a silent core that lives: said, and no word of the ride having stopped", 40.0)
	OS.execute("kill", ["-CONT", str(pid)])
	if silent:
		await until(func() -> bool: return stage.core.status() == "ready" and not says("is not responding"),
			"back", 40.0)
	OS.kill(pid)
	await until(func() -> bool: return says("The core has stopped. Recording has stopped"), "a dead core: ease off", 10.0)
	await until(func() -> bool: return stage.core.status() == "ready" and host_pid() != pid, "started again", 40.0)
	await until(func() -> bool: return stage.shell.screen_name == "recover", "straight to the unfinished ride", 20.0)
	await until(func() -> bool: return says("The core stopped during your ride"), "and what happened stays said", 10.0)
	check(stage.shell.screen_name == "recover", "nothing is carried on by itself")
	await until(func() -> bool:
		var button := stage.find_text("Carry on where it stopped") as BaseButton
		return button != null and not button.disabled, "Carry on can be pressed", 30.0)
	stage.press("Carry on where it stopped")
	await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "carried on", 40.0)
	await stage.frames(10)
	print("carried on: ", live().get("progress"), " ", live().get("standstill"))
	# He is pedalling (the simulator does): it goes on with no press.
	await until(func() -> bool: return live().get("progress") == "riding", "it goes on as he pedals", 40.0)


func test_a_ride_that_cannot_be_read_is_told_and_dismissed() -> void:
	var name_of := OS.get_environment("COACH_TEST_ROOT").path_join("broken/rides/2026-12-20T10-00-00Z")
	DirAccess.make_dir_recursive_absolute(name_of)
	var file := FileAccess.open(name_of.path_join("journal.jsonl"), FileAccess.WRITE)
	file.store_string("not a journal")
	file.close()
	var stage := await open_real("broken")
	if not await until(func() -> bool: return not stage.core.object("notices").get("notices", []).is_empty(),
			"the core tells of it", 20.0):
		print(stage.core.object("launch"))
		return
	var text := str(stage.core.object("notices").notices[0].text)
	print("notice: " + text)
	await until(func() -> bool: return says(text), "it is shown", 5.0)
	var before: int = stage.core.object("notices").notices.size()
	check(_stage.press_cross("Dismiss"), "its cross")
	await until(func() -> bool: return stage.core.object("notices").notices.size() < before, "dismissed in the core", 10.0)


func test_closing_in_a_ride_ends_and_saves_it() -> void:
	var stage := await open_real("closing")
	await take_the_devices()
	if not await ride_freely():
		return
	await get_tree().create_timer(5.0).timeout
	var closed := [false]
	stage.shell.close_wanted.connect(func() -> void: closed[0] = true)
	stage.shell.request_close()
	await stage.frames(5)
	check(says("Keep riding in the background"), "asked")
	press("save")
	await until(func() -> bool: return closed[0], "saved, then closed", 30.0)


func test_a_core_of_another_build_is_said() -> void:
	var stage := await open_real("builds")
	await take_the_devices()
	if not await ride_freely():
		return
	var pid := host_pid()
	# As if this interface were newer than the core that runs the ride.
	client.build = "a-newer-build"
	await until(func() -> bool: return says("An older Coach is running your ride."), "said over the ride", 5.0)
	check(host_pid() == pid and stage.shell.screen_name == "ride", "and the ride goes on being drawn")
	await get_tree().create_timer(4.0).timeout
	stage.key(KEY_SPACE)
	await until(func() -> bool: return says("End ride"), "paused", 10.0)
	press("End ride")
	await stage.frames(5)
	press("Save ride")
	await until(func() -> bool: return says("Ride saved"), "saved", 30.0)
	await until(func() -> bool: return stage.find_text("Done") != null, "the summary", 20.0)
	press("Done")
	# It is asked to give way; the host that comes is still of its own build.
	await until(func() -> bool: return says("Close Coach and open it again."), "this window is the old one", 40.0)
