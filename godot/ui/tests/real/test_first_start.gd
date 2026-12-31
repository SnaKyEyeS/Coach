extends RealCase
## A first start over the real core: what is seen there only.

const Fakes := preload("res://ui/tests/test_first_start.gd")


## A plan is followed before an FTP is given: the home page says that the targets
## of today's session need one, as it does while no plan is followed.
func test_first_start_today_s_session_says_that_it_needs_an_ftp() -> void:
	var stage := await open_real("today-without-ftp")
	var plan := ProjectSettings.globalize_path("res://").path_join("../examples/plans/ronde-van-vlaanderen.json")
	var imported: Dictionary = await stage.core.act("import_file", {"path": plan})
	check(imported.get("ok", false), "imported: " + str(imported))
	var id: String = imported.answer.imported.plan.plan
	var today := Time.get_date_dict_from_system()
	var noon: int = Time.get_unix_time_from_datetime_dict({"year": today.year, "month": today.month,
		"day": today.day, "hour": 12, "minute": 0, "second": 0})
	var monday: int = int(noon) - ((Time.get_date_dict_from_unix_time(noon).weekday + 6) % 7) * 86400
	var starts := Time.get_date_string_from_unix_time(monday)
	var followed: Dictionary = await stage.core.act("follow_plan", {"id": id, "starts": starts, "from_week": 1})
	check(followed.get("ok", false), "followed: " + str(followed))
	stage.shell.go("home")
	await until(func() -> bool: return says("Week 1 of"), "the plan is on the home page")
	check(says("FTP not set") or says("need your FTP"), "said; the screen says:\n" + stage.texts())


## Every ride with a world starts behind the loading screen, which names it as the
## page before did: a free ride, a race, a workout and a test.
func test_first_start_every_ride_with_a_world_is_loaded_first() -> void:
	var worlds: Array = []
	WorldSlot.stand_in = func() -> Control:
		var world := Fakes.SlowWorld.new()
		worlds.append(world)
		return world
	var stage := await open_real("loading")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await stage.core.act("search_devices")
	await until(func() -> bool: return stage.core.object("devices").get("nearby", []).size() == 3, "found")
	for near: Dictionary in stage.core.object("devices").nearby.duplicate():
		await stage.core.act("remember_device", {"address": near.address})
	# A test's host has none of the workouts that come with the app: a plan brings some.
	var plan := ProjectSettings.globalize_path("res://").path_join("../examples/plans/ronde-van-vlaanderen.json")
	await stage.core.act("import_file", {"path": plan})
	stage.shell.go("workouts")
	if not await until(func() -> bool: return not stage.core.object("library").get("workouts", []).is_empty(),
			"the plan's workouts"):
		WorldSlot.stand_in = Callable()
		return
	var workout := str(stage.core.object("library").workouts[0].id)
	for ride: Variant in ["free", "race", {"workout": workout}, {"ftp_test": "ramp"}]:
		var kind := str(ride)
		await stage.core.act("choose", {"ride": ride})
		await stage.core.act("choose_place", {"place": {"world": "flemish_sky"}})
		stage.shell.go("start")
		if not await until(func() -> bool:
				var preparation := stage.core.object("preparation")
				return preparation.get("can_start", false) and preparation.get("loading_text") != "" \
					and stage.shell.screen.find_child("SetFtp", true, false) == null \
					and button_of("Start") != null, kind + ": ready to start"):
			continue
		var title := str(stage.core.object("preparation").ride.title)
		press("Start")
		await stage.frames(10)
		equal(stage.shell.screen_name, "getting_ready", kind + ": the loading screen")
		var named := stage.shell.screen.find_child("RideName", true, false) as Label
		check(named != null and named.text == title.to_upper(), kind + ": named " + title)
		check(says("Flemish Sky") and says("Loading the world") and says("pedal to set off"),
			kind + ": says so; the screen says:\n" + stage.texts())
		check(stage.shell.screen.find_child("Picture", true, false) != null, kind + ": its picture")
		worlds.back().progress.emit(0.4)
		await stage.frames(2)
		var bar := stage.shell.screen.find_child("Progress", true, false) as ProgressBar
		check(bar != null and is_equal_approx(bar.value, 0.4) and says("40 %"), kind + ": the bar fills")
		equal(str(stage.core.content("ride")), "idle", kind + ": nothing has started")
		stage.shell.screen.escape()
		await stage.frames(5)
		equal(stage.shell.screen_name, "start", kind + ": back")
		equal(str(stage.core.content("ride")), "idle", kind + ": and nothing started")
	WorldSlot.stand_in = Callable()


## "Back" and Escape in the moment between the asked start and the core's answer: the ride
## comes, in the world that was built.
func test_first_start_back_after_the_start_was_asked_builds_no_second_world() -> void:
	var worlds: Array = []
	WorldSlot.stand_in = func() -> Control:
		var world := Fakes.SlowWorld.new()
		worlds.append(world)
		return world
	var stage := await open_real("no-way-back")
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
	# As soon as the start is on its way, before the core can answer.
	var seen: Array = []
	var go_back := func() -> void:
		seen.append(str(stage.core.content("ride")))
		press("Back")
		stage.shell.screen.escape()
		seen.append(stage.shell.screen_name)
	stage.core.sent.connect(func() -> void: go_back.call_deferred(), CONNECT_ONE_SHOT)
	worlds.back().world_ready.emit({})
	await until(func() -> bool: return not seen.is_empty(), "the start is asked")
	equal(seen, ["idle", "getting_ready"], "not answered yet, and no way back")
	await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "the ride")
	equal(worlds.size(), 1, "one world, built once")
	await stage.core.act("act", {"action": "discard"})
	await until(func() -> bool: return stage.shell.screen_name != "ride" or stage.core.content("ride") is Dictionary,
		"discarded")
	WorldSlot.stand_in = Callable()
