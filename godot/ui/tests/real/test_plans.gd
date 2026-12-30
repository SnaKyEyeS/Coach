extends RealCase
## A plan over the real core: brought in, followed from its dialog, told of on
## the calendar page, opened, and stopped.


## A plan of three weeks with a goal so many days off; the dialog of following
## opens on ending there.
func _plan_file(days_off := 365) -> String:
	var today := Time.get_unix_time_from_datetime_string(Time.get_date_string_from_system())
	var goal := Time.get_date_string_from_unix_time(int(today) + days_off * 86400)
	var path := OS.get_environment("COACH_TEST_ROOT").path_join("real-plan.json")
	FileAccess.open(path, FileAccess.WRITE).store_string(JSON.stringify({"format": "coach-plan", "version": 2,
		"name": "Real", "weeks": 3, "goal": {"name": "Real day", "date": goal},
		"sessions": [{"week": 1, "day": "sunday", "title": "First", "duration_s": 3600},
			{"week": 3, "day": "sunday", "title": "Last", "duration_s": 3600}]}))
	return path


## A plan followed on a Monday has begun; on any other day it begins with the
## next one.
func _followed() -> bool:
	return says("Following · week") or says("Begins ")


func test_a_plan_is_followed_and_stopped_from_the_pages() -> void:
	var stage := await open_real("plans")
	var core := stage.core
	await core.act("import_file", {"path": _plan_file()})
	stage.shell.go("plans")
	await until(func() -> bool: return says("Not followed"), "the plan is listed")
	var id := str(core.object("plan").plans[0].id)
	press("more " + id)
	await stage.frames(3)
	press("Follow…")
	await until(func() -> bool: return says("Starts on Monday") and says("go on the calendar"),
		"the dialog says what following would be")
	press("follow go")
	await until(_followed, "followed")

	stage.shell.go("home")
	# The goal's own button: the words are on the plans page too, which may still be
	# there while the home page is made.
	await until(func() -> bool: return button_of("goal " + id) != null, "its goal is on the home page")
	await stage.frames(8)
	check(says("Real day"), "by its name")
	press("goal " + id)
	await until(func() -> bool: return stage.shell.screen_name == "plan" and _followed(),
		"the goal opens the plan")
	press("plan menu")
	await stage.frames(3)
	press("Stop following")
	await stage.frames(3)
	press("yes")
	await until(func() -> bool: return says("Follow this plan…"), "stopped, and to be followed again")


func test_today_s_session_dragged_away_leaves_a_rest_day_at_once() -> void:
	var stage := await open_real("today_moved")
	var core := stage.core
	# Ending on a goal 20 days off, it begins with the next Monday, or today on one.
	await core.act("import_file", {"path": _plan_file(20)})
	stage.shell.go("plans")
	await until(func() -> bool: return says("Not followed"), "the plan is listed")
	press("more " + str(core.object("plan").plans[0].id))
	await stage.frames(3)
	press("Follow…")
	await until(func() -> bool: return says("Starts on Monday"), "the dialog")
	press("follow go")
	await until(func() -> bool: return core.object("calendar").get("next") != null, "followed")
	var today := Time.get_date_string_from_system()
	await core.act("move_session", {"id": core.object("calendar").next.id, "to": today})
	stage.shell.go("home")
	var strip := func() -> Control:
		return stage.shell.screen.find_child("TodayStrip", true, false)
	await until(func() -> bool: return core.object("home").get("layout") == "today" and says("First"),
		"the session is today's")
	check(strip.call() == null, "as a card, not as the rest day's line")

	# To another day of the strip; on a Sunday it has none left, so the command
	# that a drop sends is sent with next week's Monday.
	var later: Array = core.object("home").week.days.filter(
		func(day: Dictionary) -> bool: return day.calendar_day.date > today)
	if later.is_empty():
		var monday := Time.get_unix_time_from_datetime_string(today) + 86400
		stage.shell.carry_out({"move_session": {"id": core.object("calendar").next.id,
			"to": Time.get_date_string_from_unix_time(int(monday))}})
	else:
		# The page was made anew: it is laid out a few frames later.
		await stage.frames(8)
		var from: Control = stage.shell.screen.find_child("Day " + today, true, false)
		var row := stage.shell.screen.find_child("WeekHead", true, false).get_parent().get_child(1)
		var to := middle_of(row.get_child(row.get_child_count() - 1))
		await carry(stage, from, to)
		await let_go(stage, to)
	await until(func() -> bool: return strip.call() != null and says("Nothing planned today"),
		"the card is the rest day's line")
