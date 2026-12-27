extends RealCase
## The Race page over a real core: what is chosen and changed there, on a world,
## on a route of the rider's own and on the flat road, and that the core's
## answers come back to the page.


func _race() -> Dictionary:
	var race: Variant = _stage.core.object("race_setup").get("race")
	return race if race is Dictionary else {}


func _find(name_of: String) -> Control:
	var found := _stage.shell.find_children(name_of, "", true, false)
	return null if found.is_empty() else found[0]


func test_a_race_is_prepared() -> void:
	var stage := await open_real("race-page")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await stage.core.act("choose", {"ride": "race"})
	await stage.core.act("choose_route", {"world_id": "holloway", "route_id": "main"})
	stage.shell.go("start")
	if not await until(func() -> bool: return not _race().is_empty() and _race().duration != null \
			and says("Riders and attacks"), "the race, with its time", 60.0):
		return
	check(says("RACE") and says(str(_race().about_text)), "kind and line")
	check(not says("Intensity"), "no intensity")
	var neutral := button_of("roll_out") as OptionButton
	check(neutral != null and _race().roll_out.length_text == "500 m", "a neutral start of 500 m at first")
	neutral.item_selected.emit(3)
	await until(func() -> bool: return _race().roll_out.length_text == "1 km", "1 km of it")
	await stage.frames(8)
	equal((button_of("roll_out") as OptionButton).selected, 3, "shown as chosen")
	press("More: laps")
	await until(func() -> bool: return _race().laps.value == 3, "one more lap")
	press("Less: riders")
	await until(func() -> bool: return _race().bot_count.value == 10, "one rider less")
	press("riders")
	await until(func() -> bool: return stage.shell.popover != null and says("10 riders and you"), "the pop-up")
	await stage.frames(10)
	var attacks := str(_race().attack_count_text)
	var bot: Dictionary = _race().bots[0]
	var had: int = bot.attacks.size()
	press("attack " + str(bot.id))
	await until(func() -> bool: return _race().bots[0].attacks.size() == had + 1, "one more attack than " + attacks)
	check(_race().is_customized, "changed by hand")
	var attack: Dictionary = _race().bots[0].attacks[-1]
	await stage.frames(10)
	var profile := _find("Profile") as RouteProfile
	for shown: RouteProfile in stage.shell.popover.find_children("Profile", "RouteProfile", true, false):
		profile = shown
	var there: float = _race().length_m * 0.5
	profile.moved.emit(str(attack.id), there)
	await until(func() -> bool:
		return _race().bots[0].attacks.any(func(one: Dictionary) -> bool:
			return one.id == attack.id and one.at_m != attack.at_m), "that one moved")
	press("rename " + str(bot.id))
	await stage.frames(5)
	var edit := stage.gui_get_focus_owner() as LineEdit
	edit.text = "Zed"
	edit.text_submitted.emit("Zed")
	await until(func() -> bool: return str(_race().bots[0].name) == "Zed", "renamed")
	await stage.frames(8)
	check(says("Zed"), "shown")
	# His own weight, and the rider's again.
	var mass := "mass " + str(bot.id)
	press("More: " + mass)
	await until(func() -> bool: return not _race().bots[0].mass_as_you.is_chosen, "a weight of his own")
	await stage.frames(8)
	press("as you " + str(bot.id))
	await until(func() -> bool: return _race().bots[0].mass_as_you.is_chosen, "the rider's again")
	# An attack that is gone is refused, and said in the pop-up.
	for shown: RouteProfile in stage.shell.popover.find_children("Profile", "RouteProfile", true, false):
		shown.moved.emit("gone", there)
	await until(func() -> bool: return stage.shell.popover.find_child("Refusal", true, false) != null, "refused")
	print("      refused: ", (stage.shell.popover.find_child("Refusal", true, false) as Label).text)
	press("add")
	await until(func() -> bool: return _race().bot_count.value == 11, "one more rider")
	stage.shell.close_popover()
	await stage.frames(10)
	press("Harder")
	await until(func() -> bool: return says("Make the riders"), "asked first")
	press("yes")
	await until(func() -> bool: return not _race().is_customized, "made anew")
	await stage.core.act("set_race_laps", {"laps": 8})
	await until(func() -> bool: return _race().laps.value == 8 and _race().duration != null, "eight laps", 60.0)
	await stage.core.act("set_race_bots", {"count": 20})
	await until(func() -> bool: return _race().bot_count.value == 20, "twenty riders", 60.0)
	await stage.core.act("set_race_bots", {"count": 11})
	# A route of the rider's own, from one place to another.
	var points := ""
	for i in 60:
		points += "<trkpt lat=\"%f\" lon=\"%f\"><ele>%f</ele></trkpt>" % [0.002 * i, 0.001 * i + 0.01 * sin(i / 9.0),
			20.0 + 60.0 * maxf(sin(i / 5.0), 0.0)]
	var path := data.path_join("line.gpx")
	FileAccess.open(path, FileAccess.WRITE).store_string("<?xml version=\"1.0\"?><gpx version=\"1.1\" creator=\"t\">"
		+ "<trk><name>Line</name><trkseg>" + points + "</trkseg></trk></gpx>")
	var result: Dictionary = await stage.core.act("import_file", {"path": path})
	var course: String = result.get("answer", {}).get("imported", {}).get("course", {}).get("course", "")
	await stage.core.act("choose_route", {"world_id": null, "route_id": course})
	await until(func() -> bool: return says("Start to finish"), "once from start to finish", 30.0)
	await until(func() -> bool: return _race().duration != null, "its time", 60.0)
	await stage.core.act("choose_route", {"world_id": null, "route_id": "flat"})
	await until(func() -> bool: return says("Flat road") and _find("Profile") is RouteProfile \
		and _race().duration != null, "the flat road", 60.0)
	# A route whose file is gone before it is read: no laps and no profile, and why.
	var lost := data.path_join("lost.gpx")
	FileAccess.open(lost, FileAccess.WRITE).store_string("<?xml version=\"1.0\"?><gpx version=\"1.1\" creator=\"t\">"
		+ "<trk><name>Lost</name><trkseg>" + points.replace("lon=\"0.", "lon=\"1.") + "</trkseg></trk></gpx>")
	var before := DirAccess.get_files_at(data.path_join("courses"))
	result = await stage.core.act("import_file", {"path": lost})
	var other: String = result.get("answer", {}).get("imported", {}).get("course", {}).get("course", "")
	for file in DirAccess.get_files_at(data.path_join("courses")):
		if not file in before:
			DirAccess.remove_absolute(data.path_join("courses").path_join(file))
	await stage.core.act("choose_route", {"world_id": null, "route_id": other})
	if await until(func() -> bool: return _race().get("problem_text") != null and _race().length_m == null,
			"a road that cannot be read", 30.0):
		await stage.frames(10)
		check(_find("Profile") == null and says(str(_race().problem_text)), "told in the profile's place")
		print("      unreadable: ", _race().problem_text)
