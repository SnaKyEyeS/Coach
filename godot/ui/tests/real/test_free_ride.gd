extends RealCase
## The page before a free ride over a real core: a route of the rider's own
## over the streets, with no network there, and a world.


func test_his_own_route_and_a_world() -> void:
	var stage := await open_real("free-page")
	await stage.core.act("set_figure", {"from": "2026-01-01", "value": {"ftp_w": 220}})
	await stage.core.act("choose", {"ride": "free"})
	stage.shell.go("start")
	await until(func() -> bool: return says("Flat road") and stage.find_text("Choose a route") != null,
		"the flat road", 20.0)
	# A square of some hundred metres in open water off the coast of Africa.
	var points := ""
	for at: Array in [[0.0, 0.0], [0.004, 0.0], [0.004, 0.004], [0.0, 0.004], [0.0, 0.0]]:
		points += "<trkpt lat=\"%f\" lon=\"%f\"><ele>5</ele></trkpt>" % [at[0], at[1]]
	var path := data.path_join("square.gpx")
	FileAccess.open(path, FileAccess.WRITE).store_string("<?xml version=\"1.0\"?><gpx version=\"1.1\" creator=\"t\">"
		+ "<wpt lat=\"0.004\" lon=\"0\"><name>Corner</name></wpt><trk><name>Square</name><trkseg>"
		+ points + "</trkseg></trk></gpx>")
	var result: Dictionary = await stage.core.act("import_file", {"path": path})
	var course: String = result.get("answer", {}).get("imported", {}).get("course", {}).get("course", "")
	check(not course.is_empty(), "imported: " + str(result))
	await stage.core.act("choose_route", {"world_id": null, "route_id": course})
	var held := func() -> Variant: return stage.core.object("route_map").get("map")
	if not await until(func() -> bool: return held.call() != null, "the map of the streets", 20.0):
		return
	equal(str(held.call().route_id), course, "of this route")
	equal(held.call().landmarks.size(), 1, "with its place")
	check(stage.shell.screen.find_child("Map", true, false) is StreetMap, "shown")
	check(stage.shell.screen.find_child("Profile", true, false) != null, "with its profile")
	print("      figures: ", stage.core.object("chosen_route").route.preview.figures.map(
		func(f: Dictionary) -> String: return "%s %s" % [f.text, f.name]))
	var width := int(held.call().width_px)
	(stage.shell.screen.find_child("Open map", true, false) as Button).pressed.emit()
	await until(func() -> bool: return held.call() != null and int(held.call().width_px) > width,
		"the map large", 20.0)
	# A view goes to the core and comes back as the one that was asked for, with
	# its numbers as they were after the way there and back.
	var large := stage.shell.popover.find_child("Map", true, false) as StreetMap
	var sheet := large.get("_sheet") as StreetMap.Sheet
	await until(func() -> bool: return sheet.visible, "the large picture", 20.0)
	large.call("_on_zoomed", 2.0, Vector2(0.3, 0.7))
	check(not sheet.is_still(), "moved at once")
	await until(func() -> bool: return sheet.is_still() and sheet.map.asked != null and not sheet.map.is_whole,
		"the view's own picture", 20.0)
	stage.shell.close_popover()
	await until(func() -> bool: return held.call() != null and int(held.call().width_px) == width,
		"the page's own again", 20.0)
	stage.shell.go("home")
	await until(func() -> bool: return held.call() == null, "closed with the page", 10.0)
	stage.shell.go("start")
	await stage.core.act("choose_route", {"world_id": "hairpins", "route_id": "main"})
	await until(func() -> bool: return says("The Hairpins") and says("climbs") or says("climb"), "the world", 30.0)
	await stage.frames(10)
	var map := stage.shell.screen.find_child("Map", true, false) as RouteMap
	check(map != null and map.backdrop != null, "with its own map under the line")
	check(stage.shell.screen.find_child("Picture", true, false) != null, "and its picture")
	if map != null and map.backdrop != null:
		check(RouteMap.picture_of(map.backdrop.dark_path) != null, "which can be read")
