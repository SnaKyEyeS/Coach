extends TestCase


const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const WorldLayout := preload("res://ui/screens/ride/b2/layout.gd")

func _riding(window := Vector2i(1440, 900), world := false) -> Stage:
	var stage := await open(window)
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(5)
	return stage


func _layout(stage: Stage) -> RideLayout:
	return (stage.shell.screen as RideScreen).layout


func test_a_ride_takes_the_screen_and_snapshots_reach_it() -> void:
	var stage := await _riding()
	equal(stage.shell.screen_name, "ride", "screen")
	var layout := _layout(stage)
	equal(layout.power.power, "172", "power")
	stage.fixture.show_snapshot(0, {"power_3s_w": 250})
	await stage.frames()
	equal(layout.power.power, "250", "the next snapshot")
	check(stage.shell.find_children("*", "Button", true, false).filter(
		func(n: Button) -> bool: return n.is_visible_in_tree()).is_empty(), "no control while riding")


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
	stage.press("Done")
	await stage.frames(5)
	equal(stage.shell.screen_name, "home", "home")
	equal(stage.fixture.sent[-1].keys()[0], "leave_ride", "left")


func test_zone_bar_switches_on_click() -> void:
	var stage := await _riding()
	var bar: ZoneBar = _layout(stage).zone_bar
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


func test_the_zone_bar_starts_from_the_setting() -> void:
	for world in [false, true]:
		var stage := await open()
		stage.fixture._data.ride_setup.zone_bar_by_time = true
		stage.fixture.start_ride(world)
		stage.fixture.hold()
		await stage.frames(5)
		var screen := stage.shell.screen as RideScreen
		check(screen.layout.by_time, "time in each zone, world %s" % world)
		# Pressed once: the other, for this ride.
		stage.key(KEY_Z)
		await stage.frames(3)
		check(not screen.layout.by_time, "switched, world %s" % world)
		stage.fixture.show_snapshot(1)
		stage.fixture.set_area("ride_setup", stage.fixture.object_of("ride_setup").duplicate(true))
		await stage.frames(3)
		check(not screen.layout.by_time, "stays switched, world %s" % world)


func test_needle_glides_between_snapshots_and_stops() -> void:
	var stage := await _riding()
	var bar: ZoneBar = _layout(stage).zone_bar
	var from := bar.drawn_needle()
	stage.fixture.show_snapshot(0, {"needle": 0.8})
	check(bar.is_gliding(), "gliding")
	check(bar.drawn_needle() >= from and bar.drawn_needle() < 0.8, "from the old place")
	await get_tree().create_timer(0.5).timeout
	check(not bar.is_gliding() and is_equal_approx(bar.drawn_needle(), 0.8), "arrives and stops")


func _view(stage: Stage) -> WorldLayout:
	return (stage.shell.screen as RideScreen).layout


func test_pieces_stay_inside_the_window_at_every_size() -> void:
	for world in [false, true]:
		for window in [Vector2i(1280, 720), Vector2i(1440, 900), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
			for zoom in [80, 100, 175]:
				var stage := await _riding(window, world)
				stage.fixture.set_setting("interface.zoom", zoom)
				await stage.frames(5)
				var layout: Control = (stage.shell.screen as RideScreen).layout
				var inside := true
				for piece: Control in layout.get(&"pieces"):
					var rect: Rect2 = piece.get_rect()
					inside = inside and rect.position.x >= -1 and rect.position.y >= -1 \
						and rect.end.x <= layout.size.x + 1 and rect.end.y <= layout.size.y + 1
				check(inside, "%s %d%% world=%s" % [window, zoom, world])


func test_over_a_world_the_pieces_say_what_the_core_says() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	var view := _view(stage)
	var live: Dictionary = stage.fixture.object_of("live_ride").ride
	var workout: Dictionary = stage.fixture.object_of("ride_setup").ride.workout
	equal(view.power.power, "172", "power")
	equal(view.power.target, "171", "target")
	equal(view.power.adherence, "on target", "how it goes")
	equal(view.zone_bar.zones.size(), 7, "the zones")
	stage.fixture.show_snapshot(0, {"adherence": {"under_w": 24.0}, "adherence_text": "24 W under"})
	await stage.frames()
	check(view.power.adherence == "24 W under" and not view.power.on_target, "off the target")
	stage.fixture.show_snapshot(0)
	await stage.frames()
	equal(view.rail.current.name, workout.steps[1].name, "the step")
	equal(view.rail.current.countdown, str(live.step_left.text), "its time left")
	equal(view.rail.rows[0].name, workout.steps[2].name, "the next")
	equal(view.graph.blocks.size(), workout.steps.size(), "a block a step")
	equal(view.graph.right_figure, str(live.remaining.text), "what is left")
	check(view.graph.heights.is_empty(), "no line before the core says one")
	stage.fixture.set_area("ride_curve", {"ride": {"heights": [0.5, null, 1.3], "until": 0.5, "zone_times": []}})
	await stage.frames()
	check(view.graph.heights.size() == 3 and is_nan(view.graph.heights[1]), "the line, with its gap")
	stage.fixture.show_snapshot(0, {"step_left": {"s": 7.0, "text": "0:07"}})
	await stage.frames()
	check(view.rail.closing and view.graph.next == 2, "the last ten seconds open the next step")


func test_a_new_set_up_changes_the_pieces_without_a_new_page() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	var view := _view(stage)
	var kept := stage.shell.world
	var set_up: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	set_up.ride.workout.steps[2].name = "Easier now"
	stage.fixture.set_area("ride_setup", set_up)
	await stage.frames(3)
	check(is_instance_valid(view) and view.is_inside_tree() and stage.shell.world == kept, "the same page")
	equal(view.rail.rows[0].name, "Easier now", "the new step")


func test_the_controls_send_what_the_core_offers() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	var view := _view(stage)
	view.controls.wake()
	await stage.frames(3)
	check(view.controls.pause.visible and view.controls.back.visible and view.controls.skip.visible, "shown")
	equal(view.controls.skip.text, "Skip to Easy · 95 W", "in the core's words")
	var long: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	for offer: Dictionary in long.ride.offers:
		if offer.action == "skip":
			offer.label = "Skip to Sweet spot 2 of 3 · 183–193 W"
	stage.fixture.set_area("ride_setup", long)
	await stage.frames(3)
	var skip: Button = view.controls.skip
	var needed := Draw.width(skip.text, skip.get_theme_font_size("font_size"), "medium")
	check(needed <= skip.size.x - 16.0, "long words fit the button: %s in %s" % [needed, skip.size.x])
	stage.fixture.sent.clear()
	for button: Button in [view.controls.back, view.controls.minute, view.controls.skip, view.controls.harder]:
		button.pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.map(func(c: Dictionary) -> Variant: return c.act.action),
		["back", {"extend_step": 60}, "skip_step", {"harder": 1}], "the offers' commands")
	var set_up: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	set_up.ride.offers = set_up.ride.offers.filter(func(o: Dictionary) -> bool: return o.action != "back")
	for offer: Dictionary in set_up.ride.offers:
		if offer.action == "skip":
			offer.refused_text = "Pedal first."
	stage.fixture.set_area("ride_setup", set_up)
	await stage.frames(3)
	check(not view.controls.back.visible, "what is not offered is not there")
	check(view.controls.skip.disabled and view.controls.skip.tooltip_text == "Pedal first.", "a refused one says why")
	stage.fixture.sent.clear()
	stage.key(KEY_B)
	stage.key(KEY_N)
	await stage.frames()
	equal(stage.fixture.sent, [], "a key does what its button would")
	view.controls.end.pressed.emit()
	await stage.frames()
	check(stage.texts().contains("End the ride?"), "End asks")


func test_over_a_world_a_click_on_the_zones_shows_the_time_in_each() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	var view := _view(stage)
	stage.click(view.power.get_global_rect().position + view.power.size * Vector2(0.5, 0.85))
	await stage.frames()
	check(view.by_time and view.zone_bar.by_time, "time in zone")
	equal(view.zone_bar.times.size(), 4, "only zones visited")
	stage.key(KEY_Z)
	await stage.frames()
	check(not view.by_time, "and back")


func test_the_world_is_behind_the_screen_and_let_go_with_the_ride() -> void:
	var stage := await open()
	stage.fixture.start_ride(true)
	stage.fixture.hold()
	await stage.frames(6)
	check(stage.shell.world != null and stage.shell.world.world_id == "larch_climb", "the world")
	check(_view(stage).world is WorldSlot, "behind the pieces")
	var kept := stage.shell.world
	stage.fixture.set_area("ride_setup", stage.fixture.object_of("ride_setup").duplicate(true))
	await stage.frames(4)
	check(stage.shell.world == kept, "a new set-up keeps the world")
	stage.fixture.send({"act": {"action": "save"}})
	await stage.frames(8)
	check(stage.shell.world == null, "released when the ride ends")


func test_over_a_world_faded_numbers_keep_their_panels() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	stage.fixture.set_status("lost")
	await stage.frames(5)
	var view := _view(stage)
	check(view.power.faded and view.rail.faded and view.vitals.faded, "the numbers fade")
	check(view.power.modulate.a == 1.0, "their panels do not")


func test_the_panels_over_a_world_without_a_colour_are_neutral() -> void:
	var slot := WorldSlot.new()
	slot.show_world("no_such_world", "Nowhere")
	equal(slot.panel_colour(), Color(Tokens.DARK.surface_float), "neutral")
	slot.free()


## What is written on the panels is light in both themes, so the panels are dark.
func test_over_a_world_the_panels_are_dark_in_the_light_theme() -> void:
	var was := Tokens.dark
	Tokens.dark = false
	for id: String in ["no_such_world", "holloway"]:
		var slot := WorldSlot.new()
		slot.show_world(id, id)
		var panel := slot.panel_colour()
		check(panel.get_luminance() < 0.25 and Tokens.ride("ink").get_luminance() > 0.75,
			"%s: light ink on a dark panel, got %s" % [id, panel])
		check(slot.is_tinted() == (id == "holloway"), id + ": the world's own colour, if it has one")
		slot.free()
	Tokens.dark = was


func test_a_plain_ride_is_started_from_the_box() -> void:
	var stage := await _riding()
	stage.fixture.show_snapshot(0, {"progress": "ready"})
	await stage.frames(5)
	equal(stage.shell.find_children("StartLine", "PanelContainer", true, false).size(), 0, "no line")
	equal(stage.shell.find_children("*", "PanelContainer", true, false).filter(
		func(panel: Node) -> bool: return (panel as PanelContainer).theme_type_variation == "Modal").size(), 1,
		"the box")
	var said: Dictionary = stage.core.object("live_ride").ride.standstill
	check(stage.texts().contains(str(said.title)) and stage.texts().contains(str(said.explanation)), "in the core's words")


## The interface asks what the core says to ask, and once.
func test_the_question_before_the_end_is_the_core_s() -> void:
	var stage := await _riding()
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.end_question = {"title": "End the race here?", "explanation": "You are not at the finish."}
	stage.fixture.set_area("ride_setup", setup)
	stage.key(KEY_SPACE)
	await stage.frames(3)
	stage.press("End ride")
	await stage.frames(3)
	check(stage.texts().contains("End the race here?") and stage.texts().contains("You are not at the finish."),
		"asked in its words")
	stage.fixture.sent.clear()
	stage.press("Save ride")
	equal(stage.fixture.sent.map(func(c: Dictionary) -> Variant: return c.get("act", {}).get("action")), ["save"],
		"one press saves: not asked again")


## The question is open while the ride goes on: what the core asks by now is
## what is shown, also when its offers have not changed.
func test_an_open_question_follows_the_core_s() -> void:
	# Over a world, where a new setup does not make the screen anew.
	var stage := await _riding(Vector2i(1440, 900), true)
	stage.key(KEY_SPACE)
	await stage.frames(3)
	stage.press("End ride")
	await stage.frames(3)
	check(stage.texts().contains("Keep riding"), "the question is open: " + stage.texts())
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.end_question = {"title": "End the race here?", "explanation": "You are not at the finish."}
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(5)
	check(stage.texts().contains("End the race here?") and stage.texts().contains("You are not at the finish."),
		"the new words: " + stage.texts())
