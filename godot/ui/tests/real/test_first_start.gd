extends RealCase
## A first start over the real core: what is seen there only.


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
