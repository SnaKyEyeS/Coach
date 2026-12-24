extends TestCase


func _riding(window := Vector2i(1440, 900), world := false) -> Stage:
	var stage := await open(window)
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(5)
	return stage


func _layout(stage: Stage) -> Control:
	return stage.shell.screen.layout


func test_a_ride_takes_the_screen_and_snapshots_reach_it() -> void:
	var stage := await _riding()
	equal(stage.shell.screen_name, "ride", "screen")
	var layout := _layout(stage)
	equal(Format.whole(layout.power.live.power_3s_w), "172", "power")
	stage.fixture.show_snapshot(0, {"power_3s_w": 250})
	await stage.frames()
	equal(Format.whole(layout.power.live.power_3s_w), "250", "the next snapshot")
	check(stage.shell.find_children("*", "Button", true, false).is_empty(), "no control while riding")


func test_space_pauses_and_resumes_and_escape_closes_the_top_layer() -> void:
	var stage := await _riding()
	stage.key(KEY_SPACE)
	await stage.frames()
	check(stage.texts().contains("Paused"), "paused overlay")
	stage.press("End ride")
	await stage.frames()
	check(stage.texts().contains("End the ride?"), "asks how")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(stage.texts().contains("Paused"), "Escape goes back to the pause")
	stage.key(KEY_SPACE)
	await stage.frames()
	check(not stage.texts().contains("Paused"), "Space resumes")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(stage.texts().contains("Paused"), "Escape pauses")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(not stage.texts().contains("Paused"), "and closes the pause")


func test_end_of_ride_is_confirmed_and_leads_home() -> void:
	var stage := await _riding()
	stage.key(KEY_SPACE)
	await stage.frames()
	stage.press("End ride")
	await stage.frames()
	stage.press("Save ride")
	await stage.frames(5)
	check(stage.texts().contains("Ride saved"), "saved")
	stage.press("Back to the calendar")
	await stage.frames(5)
	equal(stage.shell.screen_name, "home", "home")
	equal(stage.fixture.sent[-1].keys()[0], "leave_ride", "left")


func test_zone_bar_switches_on_click() -> void:
	var stage := await _riding()
	var bar: ZoneBar = stage.shell.screen.zone_bar
	var scale := bar.segments()
	equal(scale.size(), 7, "seven zones on the power scale")
	check(scale[0].w > scale[2].w * 3.0, "widths follow the power scale")
	stage.click(bar.get_global_rect().get_center())
	await stage.frames()
	check(bar.by_time, "time in zone")
	var time := bar.segments()
	equal(time.size(), 4, "only zones visited")
	check(time[3].current and time[3].w >= 56.0, "the current zone keeps room for its name")
	stage.click(bar.get_global_rect().get_center())
	await stage.frames()
	check(not bar.by_time, "and back")


func test_needle_glides_between_snapshots_and_stops() -> void:
	var stage := await _riding()
	var bar: ZoneBar = stage.shell.screen.zone_bar
	var from := bar.needle()
	stage.fixture.show_snapshot(0, {"needle": 0.8})
	check(bar.is_gliding(), "gliding")
	check(bar.needle() >= from and bar.needle() < 0.8, "from the old place")
	await get_tree().create_timer(0.5).timeout
	check(not bar.is_gliding() and is_equal_approx(bar.needle(), 0.8), "arrives and stops")


func test_a_lost_core_is_said_and_the_ride_goes_on() -> void:
	var stage := await _riding()
	stage.fixture.set_status("lost")
	await stage.frames(5)
	check(stage.texts().contains("Your ride goes on"), "said in words")
	check(_layout(stage).power.modulate.a < 1.0, "old numbers are faded")
	stage.fixture.set_status("ready")
	await stage.frames(5)
	check(not stage.texts().contains("Your ride goes on"), "gone when back")
	equal(_layout(stage).power.modulate.a, 1.0, "and fresh again")


func test_pieces_stay_inside_the_window_at_every_size() -> void:
	for world in [false, true]:
		for window in [Vector2i(1280, 720), Vector2i(1440, 900), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
			for zoom in [80, 100, 175]:
				var stage := await _riding(window, world)
				stage.fixture.set_setting("interface.zoom", zoom)
				await stage.frames(5)
				var layout := _layout(stage)
				var inside := true
				for piece in layout.pieces:
					var rect: Rect2 = piece.get_rect()
					inside = inside and rect.position.x >= -1 and rect.position.y >= -1 \
						and rect.end.x <= layout.size.x + 1 and rect.end.y <= layout.size.y + 1
				check(inside, "%s %d%% world=%s" % [window, zoom, world])


func test_the_world_variant_has_the_slot() -> void:
	var stage := await _riding(Vector2i(1440, 810), true)
	check(_layout(stage).world is WorldSlot, "the placeholder world")
	check(_layout(stage).summary == null, "no top line over the world")


func test_the_world_is_behind_the_screen_and_let_go_with_the_ride() -> void:
	for layout_name in ["approved", "compact"]:
		ProjectSettings.set_setting("coach/world_layout", layout_name)
		var stage := await open()
		stage.fixture.start_ride(true)
		stage.fixture.hold()
		await stage.frames(6)
		check(stage.shell.world != null and stage.shell.world.world_id == "larch_climb", layout_name + ": the world")
		var layout: Control = stage.shell.screen.layout
		equal(layout.compact, layout_name == "compact", "the arrangement")
		for piece: Control in layout.pieces:
			check(Rect2(Vector2.ZERO, layout.size).grow(1).encloses(Rect2(piece.position, piece.size)),
				"%s: a piece inside %s" % [layout_name, Rect2(piece.position, piece.size)])
		var kept := stage.shell.world
		stage.fixture.set_area("ride_setup", stage.fixture.object_of("ride_setup").duplicate(true))
		await stage.frames(4)
		check(stage.shell.world == kept, "the screen made anew keeps the world")
		stage.fixture.send({"act": {"action": "save"}})
		await stage.frames(8)
		check(stage.shell.world == null, "released when the ride ends")
	ProjectSettings.set_setting("coach/world_layout", "approved")


func test_over_a_world_faded_numbers_keep_their_panels() -> void:
	var stage := await _riding(Vector2i(1440, 810), true)
	stage.fixture.set_status("lost")
	await stage.frames(5)
	var layout := _layout(stage)
	var panels := layout.find_children("*", "Panel", false, false)
	check(panels.size() >= 5, "a panel for the header, the tiles and the foot")
	check(layout.power.modulate.a < 1.0, "the number fades")
	check(panels.all(func(p: Control) -> bool: return p.modulate.a == 1.0), "its panel does not")


func test_the_panels_over_a_world_without_a_colour_are_neutral() -> void:
	var slot := WorldSlot.new()
	slot.show_world("no_such_world", "Nowhere")
	equal(slot.panel_colour(), Tokens.c("surface_float"), "neutral")
	slot.free()
