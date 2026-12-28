extends RealCase
## A plan over the real core: brought in, followed from its dialog, told of on
## the calendar page, opened, and stopped.


## A plan of three weeks whose goal is a year off.
func _plan_file() -> String:
	var goal := Time.get_date_string_from_unix_time(int(Time.get_unix_time_from_system()) + 365 * 86400)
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
	await until(func() -> bool: return says("Real day"), "its goal is on the home page")
	press("goal " + id)
	await until(func() -> bool: return stage.shell.screen_name == "plan" and _followed(),
		"the goal opens the plan")
	press("plan menu")
	await stage.frames(3)
	press("Stop following")
	await stage.frames(3)
	press("yes")
	await until(func() -> bool: return says("Follow this plan…"), "stopped, and to be followed again")
