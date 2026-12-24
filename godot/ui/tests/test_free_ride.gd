extends TestCase
## The page before a free ride: the chosen world and route on the left, the
## devices and options on the right.


func _page(world_id: Variant, route_id: String, window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.fixture._choose("free")
	stage.shell.go("start")
	await stage.frames(4)
	stage.fixture._choose_route(world_id, route_id)
	await stage.frames(20)
	return stage


func _find(stage: Stage, name_of: String) -> Control:
	var found := stage.shell.screen.find_children(name_of, "", true, false)
	return null if found.is_empty() else found[0]


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has(name_of)) \
		.map(func(command: Dictionary) -> Variant: return command[name_of])


func _fits(stage: Stage) -> bool:
	var scroll := stage.shell.screen.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	return (scroll.get_child(0) as Control).size.y <= scroll.size.y


func test_a_world_and_its_route_are_shown() -> void:
	var stage := await _page("hairpins", "main")
	var route: Dictionary = stage.fixture.object_of("chosen_route").route
	var texts := stage.texts()
	for wanted: String in [route.title, route.about_text, "distance a lap", route.preview.figures[0].text]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("Mode"), "no mode row on a free ride")
	var map := _find(stage, "Map") as RouteMap
	check(map != null and map.backdrop != null, "the map, with the world's under it")
	check(_find(stage, "Profile") is RouteProfile, "the profile")
	check(_find(stage, "Picture") != null, "the picture")
	# The road is inside the pane, and the picture reaches beyond it.
	var pane := Rect2(Vector2.ZERO, map.size)
	check(Array(map.placed()).all(func(at: Vector2) -> bool: return pane.has_point(at)), "the road is fitted")
	for at: Vector2 in map.placed():
		check(map.backdrop_rect().has_point(at), "on its map")


func test_the_page_fits_without_scrolling() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(1280, 720)]:
		for road: Array in [["hairpins", "main"], [null, "gpx-paterberg"], [null, "flat"]]:
			var stage := await _page(road[0], road[1], window)
			check(_fits(stage), "%s at %s" % [road[1], window])
			var start := stage.find_text("Start") as Control
			check(Rect2(Vector2.ZERO, Vector2(window)).encloses(start.get_global_rect()), "Start is in sight")


func test_a_workout_s_page_fits_too() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(1280, 720)]:
		var stage := await open(window)
		stage.shell.go("start")
		await stage.frames(4)
		stage.fixture._choose_route("hairpins", "main")
		await stage.frames(20)
		check(_fits(stage), "at %s" % window)


func test_a_flat_road_leads_to_the_pickers() -> void:
	var stage := await _page(null, "flat")
	check(_find(stage, "Map") == null and _find(stage, "Profile") == null, "no map, no profile")
	check(_find(stage, "Drawing") is RouteMap, "the drawing of no world for a picture")
	check(stage.press("Choose a route"), "a way to a route")
	await stage.frames(8)
	check(stage.shell.popover != null and stage.texts().contains("Use this route"), "its picker")


func test_a_ready_device_has_one_line() -> void:
	var stage := await _page(null, "flat")
	var devices: Array = stage.fixture.object_of("preparation").devices
	check(not stage.texts().contains(devices[0].text), "a ready one says nothing more")
	check(stage.texts().contains(devices[2].text), "one that is not keeps its sentence")
	(_find(stage, "Change") as Button).pressed.emit()
	await stage.frames(4)
	equal(stage.shell.screen_name, "devices", "Change leads to the devices")


func test_the_map_of_the_streets_is_asked_for_once_and_closed() -> void:
	var stage := await _page(null, "gpx-paterberg")
	await get_tree().create_timer(0.3).timeout
	await stage.frames(4)
	var map := _find(stage, "Map") as StreetMap
	check(map != null, "a route of his own lies over the streets")
	var asked := _sent(stage, "open_route_map")
	equal(asked.size(), 1, "asked once")
	equal(asked[0], {"route_id": "gpx-paterberg", "width_px": roundi(map.size.x), "height_px": roundi(map.size.y)},
		"in the size of its pane")
	check(_find(stage, "Picture") == null, "no picture without a world")
	# A page made anew does not ask again; another's map is asked over.
	stage.fixture._choose_power_source("trainer")
	await get_tree().create_timer(0.3).timeout
	equal(_sent(stage, "open_route_map").size(), 1, "not again")
	var other: Dictionary = stage.fixture.object_of("route_map").map.duplicate(true)
	other.route_id = "gpx-kwaremont"
	stage.fixture.set_area("route_map", {"map": other})
	await get_tree().create_timer(0.3).timeout
	equal(_sent(stage, "open_route_map").size(), 2, "asked again when another has the map")
	stage.shell.go("home")
	await stage.frames(6)
	equal(_sent(stage, "close_route_map").size(), 1, "closed with the page")


func test_another_road_closes_the_streets() -> void:
	var stage := await _page(null, "gpx-paterberg")
	await get_tree().create_timer(0.3).timeout
	stage.fixture._choose_route("hairpins", "main")
	await stage.frames(10)
	equal(_sent(stage, "close_route_map").size(), 1, "closed")


func test_the_map_is_as_wide_as_its_road_asks() -> void:
	var widths := {}
	for world: String in ["flemish_sky", "white_rim"]:
		var stage := await _page(world, "main")
		var map := _find(stage, "Map") as RouteMap
		var picture := _find(stage, "Picture")
		widths[world] = map.size.x
		check(map.size.x <= picture.size.x + 1.0, world + ": the picture is not the lesser")
		check(map.size.x >= map.size.y * MapPanes.NARROWEST - 1.0, world + ": room for names")
		# No more plain paper beside the world's map than the least width leaves.
		var paper := map.size.x - map.backdrop_rect().size.x
		check(paper <= maxf(map.size.y * MapPanes.NARROWEST - map.backdrop_rect().size.x, 0.0) + 1.0,
			"%s: %d px of paper" % [world, paper])
	check(widths.flemish_sky < widths.white_rim, "narrow for a narrow road")


func test_the_map_names_first_what_the_profile_names() -> void:
	var stage := await _page("white_rim", "main")
	var profile := _find(stage, "Profile") as RouteProfile
	var said: Array = []
	profile.named.connect(func(names: PackedStringArray) -> void: said.assign(Array(names)))
	profile.queue_redraw()
	await stage.frames(4)
	var map := _find(stage, "Map") as RouteMap
	check(not said.is_empty() and Array(map.get("_first")) == said, "the same names: %s" % [said])
