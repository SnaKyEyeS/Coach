extends TestCase
## The pieces of the ride over a world (B2), fed with fixed values.

const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")
const Gallery := preload("res://ui/dev/b2_gallery.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")


func _pieces(state: String, window := Vector2i(1920, 1080)) -> Dictionary:
	close()
	var holder := Control.new()
	holder.name = "Holder"
	var view := SubViewport.new()
	view.size = window
	add_child(view)
	view.add_child(holder)
	var scene := Gallery.build(state, Color("13241b"))
	for piece: Control in scene.values():
		holder.add_child(piece)
	Gallery.arrange(scene, Vector2(window))
	for i in 3:
		await get_tree().process_frame
	scene.view = view
	return scene


func _done(scene: Dictionary) -> void:
	scene.view.queue_free()
	await get_tree().process_frame


func test_the_rail_shows_the_step_and_three_rows() -> void:
	var scene := await _pieces("riding")
	var rail: Rail = scene.rail
	equal(rail.shown_rows().size(), 3, "three rows")
	equal(rail.more, "then 2 more", "the rest")
	equal(rail.design_height(), 8.0 + 192.0 + 3 * 40.0 + 30.0 + 8.0, "height")
	equal(rail.size, Vector2(324, rail.design_height()), "its size")
	check(not rail.back.visible and not rail.skip.visible, "no control while the mouse rests")
	await _done(scene)


func test_the_last_ten_seconds_open_the_next_step() -> void:
	var scene := await _pieces("last10")
	var rail: Rail = scene.rail
	equal(rail.design_height(), 8.0 + 132.0 + 164.0 + 2 * 40.0 + 30.0 + 8.0, "height")
	rail.controls = true
	rail.changed()
	check(not rail.back.visible, "no control over the countdown")
	var graph: Graph = scene.graph
	var marked: Array = graph.parts().filter(func(p: Dictionary) -> bool: return p.next)
	equal(marked.size(), 1, "the next block is marked")
	equal(marked[0].block, graph.next, "that one")
	check(graph.next_width() >= 60.0, "wide enough to write in: %s" % graph.next_width())
	await _done(scene)


func test_the_controls_come_with_the_mouse_and_go_when_it_rests() -> void:
	var scene := await _pieces("riding")
	var controls: Controls = scene.controls
	var rail: Rail = scene.rail
	var heard := []
	controls.shown_changed.connect(func(shown: bool) -> void:
		rail.controls = shown
		rail.changed())
	controls.pause_wanted.connect(func() -> void: heard.append("pause"))
	rail.skip_wanted.connect(func() -> void: heard.append("skip"))
	check(not controls.pause.visible, "at rest")
	var motion := InputEventMouseMotion.new()
	motion.position = Vector2(900, 500)
	scene.view.push_input(motion)
	await get_tree().process_frame
	check(controls.pause.visible and controls.end.visible and controls.easier.visible, "shown")
	check(rail.back.visible and rail.minute.visible and rail.skip.visible, "the rail's too")
	equal(rail.skip.text, "Skip to Easy · 95 W", "where skipping leads")
	controls.pause.pressed.emit()
	rail.skip.pressed.emit()
	equal(heard, ["pause", "skip"], "what is wanted")
	equal(controls.pause.get_global_rect().position, Vector2(1636, 24), "pause at the top right")
	check(not controls.pause.get_global_rect().intersects(rail.get_global_rect()), "clear of the rail")
	check(controls.easier.get_global_rect().end.y < scene.power.position.y, "intensity above the power")
	controls.rest()
	check(not controls.pause.visible and not rail.back.visible, "gone")
	await _done(scene)


func test_the_graph_has_done_blocks_behind_the_rider_and_a_line_with_gaps() -> void:
	var scene := await _pieces("riding")
	var graph: Graph = scene.graph
	check(graph.is_whole(), "the whole")
	equal(graph.plot(), Rect2(484, 58, 1020, 120), "the plot")
	for part: Dictionary in graph.parts():
		check(part.done == (part.b <= graph.now + 1e-9), "done is what lies behind: %s" % part)
	var split: Array = graph.parts().filter(func(p: Dictionary) -> bool: return p.block == 1)
	equal(split.size(), 2, "the block ridden in is in two")
	equal(graph.runs().size(), 1, "one line")
	check(is_equal_approx(graph.dot().x, graph.x_of(graph.now)), "with its dot at the rider")
	var heights: PackedFloat32Array = graph.heights
	for i in range(40, 60):
		heights[i] = NAN
	graph.heights = heights
	equal(graph.runs().size(), 2, "a gap in the heights is a gap in the line")
	heights[0] = 9.0
	graph.heights = heights
	equal(graph.runs()[0][0].y, graph.y_of(1.0), "kept inside the box")
	equal(graph.over_marks().size(), 1, "with a mark where it goes over")
	await _done(scene)


func test_a_window_keeps_to_the_plot_and_shows_the_whole_under_it() -> void:
	var scene := await _pieces("short")
	var graph: Graph = scene.graph
	check(not graph.is_whole(), "a window")
	var area: Rect2 = graph.plot()
	equal(area.size.y, Graph.SCALE_WINDOWED, "lower, for the hairline")
	for part: Dictionary in graph.parts():
		check(graph.x_of(part.a) >= area.position.x - 0.01 and graph.x_of(part.b) <= area.end.x + 0.01,
			"inside: %s" % part)
	for run: PackedVector2Array in graph.runs():
		check(run[0].x >= area.position.x - 0.01, "the line too")
	await _done(scene)


func test_the_zone_ridden_in_is_raised_as_one_piece_as_wide_as_its_zone() -> void:
	var scene := await _pieces("riding")
	var power: PowerCard = scene.power
	check(power.zones.size() >= 5, "zones on the bar")
	var narrow := PowerCard.Zone.new(3, 0.50, 0.55, "")
	for entry: PowerCard.Zone in power.zones + [narrow]:
		var from := PowerCard.BAR.position.x + PowerCard.BAR.size.x * entry.start
		var wide := maxf(PowerCard.BAR.size.x * (entry.end - entry.start) - 2.0, 1.0)
		var raised := power.raised_boxes(entry)
		var said := "Z%d" % entry.zone
		if wide >= PowerCard.RAISED_NAME:
			equal(raised.size(), 1, "one piece: " + said)
			check(absf(raised[0].position.x - from) < 0.001, "its left edge is the zone's: " + said)
			check(absf(raised[0].size.x - wide) < 0.001, "and its right edge: " + said)
			continue
		equal(raised.size(), 2, "a zone too narrow for its name has a tab over it: " + said)
		check(absf(raised[0].get_center().x - raised[1].get_center().x) < 0.001, "about the same middle: " + said)
		check(absf(raised[0].end.y - raised[1].position.y) < 0.001, "the one standing on the other: " + said)
		check(absf(raised[1].position.x - from) < 0.001, "the zone where it is on the bar: " + said)
		check(raised[0].size.x > raised[1].size.x, "the tab the wider: " + said)
	await _done(scene)


func test_it_scales_to_a_smaller_window_and_draws_without_zones() -> void:
	var scene := await _pieces("riding", Vector2i(1440, 900))
	equal(scene.rail.size.x, 324 * 0.75, "scaled")
	check(scene.power.position.x + scene.power.size.x <= scene.graph.plot().position.x * 0.75, "power left of the plot")
	check(scene.graph.plot().end.x * 0.75 <= scene.vitals.position.x, "heart rate right of it")
	await _done(scene)
	for state in ["nozones", "controls", "last10", "short"]:
		scene = await _pieces(state, Vector2i(1280, 720))
		equal(scene.power.zones.is_empty(), state == "nozones", state)
		await _done(scene)
