extends TestCase
## The pieces of the ride over a world (B2), fed with fixed values.

const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")
const Layout := preload("res://ui/screens/ride/b2/layout.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")
const Steps := preload("res://ui/screens/ride/parts/steps.gd")
# The sample ride of the approved mock-ups, the fixed values the pieces are fed with.
const FTP := 190.0
const BOUNDS := [0.0, 105.0, 143.0, 171.0, 200.0, 228.0, 285.0, 342.0]
## name, seconds, watts at its start and end
const SAMPLE := [["Warm-up", 600, 95, 147], ["Sweet spot 1 of 3", 600, 171, 171], ["Easy", 300, 95, 95],
	["Sweet spot 2 of 3", 600, 171, 171], ["Easy", 300, 95, 95], ["Sweet spot 3 of 3", 600, 171, 171],
	["Cool-down", 600, 95, 95]]


func _pieces(state: String, window := Vector2i(1920, 1080)) -> Dictionary:
	close()
	var holder := Control.new()
	holder.name = "Holder"
	var view := SubViewport.new()
	view.size = window
	add_child(view)
	view.add_child(holder)
	var scene := _build(state, Color("13241b"))
	for piece: Control in scene.values():
		holder.add_child(piece)
	_arrange(scene, Vector2(window))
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
	var controls: Controls = scene.controls
	check(not controls.back.visible and not controls.skip.visible, "no control while the mouse rests")
	await _done(scene)


func test_the_last_ten_seconds_open_the_next_step() -> void:
	var scene := await _pieces("last10")
	var rail: Rail = scene.rail
	equal(rail.design_height(), 8.0 + 132.0 + 164.0 + 2 * 40.0 + 30.0 + 8.0, "height")
	var controls: Controls = scene.controls
	controls.wake()
	check(not controls.back.visible and not controls.skip.visible, "no control over the countdown")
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
	controls.skip_wanted.connect(func() -> void: heard.append("skip"))
	check(not controls.pause.visible, "at rest")
	var motion := InputEventMouseMotion.new()
	motion.position = Vector2(900, 500)
	scene.view.push_input(motion)
	await get_tree().process_frame
	check(controls.pause.visible and controls.end.visible and controls.easier.visible, "shown")
	check(controls.back.visible and controls.minute.visible and controls.skip.visible, "the step's too")
	equal(controls.skip.text, "Skip to Easy · 95 W", "where skipping leads")
	controls.pause.pressed.emit()
	controls.skip.pressed.emit()
	equal(heard, ["pause", "skip"], "what is wanted")
	equal(controls.pause.get_global_rect().position, Vector2(1636, 24), "pause at the top right")
	check(not controls.pause.get_global_rect().intersects(rail.get_global_rect()), "clear of the rail")
	check(controls.easier.get_global_rect().end.y < scene.power.position.y, "intensity above the power")
	controls.rest()
	check(not controls.pause.visible and not controls.back.visible, "gone")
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
	var bar: ZoneBar = scene.bar
	check(bar.zones.size() >= 5, "zones on the bar")
	var narrow := ZoneBar.Zone.new(3, 0.50, 0.55, "")
	for entry: ZoneBar.Zone in bar.zones + [narrow]:
		var from := ZoneBar.CARD_BAR.position.x + ZoneBar.CARD_BAR.size.x * entry.start
		var wide := maxf(ZoneBar.CARD_BAR.size.x * (entry.end - entry.start) - 2.0, 1.0)
		var raised := bar.raised_boxes(entry)
		var said := "Z%d" % entry.zone
		if wide >= ZoneBar.RAISED_NAME:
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
		equal(scene.bar.zones.is_empty(), state == "nozones", state)
		await _done(scene)


## Where the pieces stand on a screen of a size: as on the ride screen.
static func _arrange(scene: Dictionary, screen: Vector2) -> void:
	Layout.place(scene, screen, minf(screen.x / 1920.0, screen.y / 1080.0))


static func _zone_of(watts: float) -> int:
	var zone := 1
	while zone < 7 and watts > BOUNDS[zone]:
		zone += 1
	return zone


static func _clock(seconds: float) -> String:
	var t := int(round(seconds))
	return "%d:%02d" % [t / 60, t % 60]


static func _steps(short: bool) -> Array:
	var given: Array = SAMPLE
	if short:
		given = [["Warm-up", 900, 95, 143]]
		for i in range(1, 9):
			given.append(["On %d of 8" % i, 30, 228, 228])
			given.append(["Off %d of 8" % i, 30, 95, 95])
		given.append_array([["Endurance", 1200, 133, 133], ["Cool-down", 720, 95, 95]])
	var steps := []
	var at := 0
	for step: Array in given:
		steps.append({"name": step[0], "s": step[1], "from": step[2], "to": step[3], "at": at})
		at += step[1]
	return steps


## The power ridden, invented as in the mock-up: the target with a rider's
## unsteadiness.
static func _power_at(steps: Array, t: float) -> float:
	var i := 0
	while i < steps.size() - 1 and t >= steps[i].at + steps[i].s:
		i += 1
	var step: Dictionary = steps[i]
	var target: float = step.from + (step.to - step.from) * (t - step.at) / step.s
	var before: float = steps[i - 1].to if i > 0 else 60.0
	var since: float = t - step.at
	var lag := 6.0 if step.s <= 30 else 12.0
	if since < lag:
		target = before + (target - before) * since / lag
	return maxf(0.0, target + 0.7 * (13 * sin(t / 7.3) + 8 * sin(t / 2.9 + 1) + 6 * sin(t / 23)))


## The pieces, filled for one of the states: riding, controls, last10, short
## (short intervals in a window) or nozones (a rider without an FTP).
static func _build(state: String, panel: Color) -> Dictionary:
	var short := state == "short"
	var last := state == "last10"
	var steps := _steps(short)
	var total: float = steps[-1].at + steps[-1].s
	var now := 1193.0 if last else 1098.0 if short else 972.0
	var i := 0
	while now >= steps[i].at + steps[i].s:
		i += 1
	var step: Dictionary = steps[i]
	var power := 226.0 if short else 170.0 if last else 168.0
	var left: float = step.at + step.s - now

	var rail := Rail.new()
	var current := Steps.Current.new()
	current.name = step.name
	current.detail = "%d W · %d %% FTP" % [step.from, roundi(step.from / FTP * 100)]
	current.countdown = _clock(left)
	current.progress = (now - step.at) / step.s
	current.done_text = "%s of %s" % [_clock(now - step.at), _clock(step.s)]
	current.zone = _zone_of(step.from)
	rail.current = current
	var rows: Array[Steps.Row] = []
	if short:
		rows.assign([Steps.Row.new("Off 4 of 8", "30 s", "95 W", 1), Steps.Row.new("4 × 30 / 30 s", "", "228 / 95 W", 5),
			Steps.Row.new("Endurance", "20 min", "133 W", 2)])
		rail.more = "then Cool-down · 12 min"
	else:
		for next: Dictionary in steps.slice(i + 1, i + 4):
			rows.append(Steps.Row.new(next.name, "%d min" % (next.s / 60), "%d W" % next.from, _zone_of(next.from)))
		var more := steps.size() - i - 4
		rail.more = "then %d more" % more if more > 0 else ""
	rail.rows = rows
	rail.closing = last
	rail.closing_left = 0.7

	var card := PowerCard.new()
	card.source = "Pedals"
	card.power = str(int(power))
	card.target = str(step.from)
	card.adherence = "on target"
	card.on_target = true
	var bar := ZoneBar.new(true)
	var zones: Array[ZoneBar.Zone] = []
	for z in 7:
		zones.append(ZoneBar.Zone.new(z + 1, BOUNDS[z] / BOUNDS[-1], BOUNDS[z + 1] / BOUNDS[-1],
			str(int(BOUNDS[z + 1])) if z < 6 else ""))
	bar.zones = zones
	bar.zone = _zone_of(power)
	bar.needle = power / BOUNDS[-1]
	bar.mark = step.from / BOUNDS[-1]

	var vitals := VitalsCard.new()
	vitals.heart = "161" if last else "163" if short else "154"
	vitals.heart_zone = 4 if last or short else 3
	vitals.cadence = "98" if short else "91"
	vitals.stats = [["32.6", "km/h"], ["8.4", "km"], ["112", "m ↑"], ["+2.4", "%"]]

	var graph := Graph.new()
	var peak := 0.0
	for one: Dictionary in steps:
		peak = maxf(peak, maxf(one.from, one.to))
	peak = maxf(peak, FTP) * 1.12
	var blocks: Array[Graph.Block] = []
	for one: Dictionary in steps:
		blocks.append(Graph.Block.new(one.at / total, (one.at + one.s) / total, one.from / peak, one.to / peak,
			_zone_of((one.from + one.to) / 2.0)))
	graph.blocks = blocks
	var heights := PackedFloat32Array()
	heights.resize(600)
	for n in 600:
		var t := total * n / 599.0
		if t > now:
			heights[n] = NAN
			continue
		var mean := 0.0
		for s in 6:
			mean += _power_at(steps, maxf(t - s, 0.0))
		heights[n] = mean / 6.0 / peak
	graph.heights = heights
	graph.now = now / total
	if short:
		graph.from = (now - 300.0) / total
		graph.to = (now + 600.0) / total
	if last:
		graph.next = i + 1
		graph.next_text = "%d W" % steps[i + 1].from
	graph.left_figure = _clock(now)
	graph.left_word = "elapsed"
	graph.right_figure = _clock(total - now)
	graph.right_word = "left"

	var controls := Controls.new()
	controls.has_step = true
	controls.skip_text = "Skip to %s · %s" % [rows[0].name, rows[0].aim]
	controls.closing = last
	if state == "nozones":
		rail.current = null
		card.target = ""
		card.adherence = ""
		bar.zones = []
		bar.mark = -1.0
		bar.no_zones = "FTP not set: no zones or load. Set it on the Rider page."
		graph.blocks = []
		graph.right_figure = ""
		graph.right_word = ""

	var scene := {"graph": graph, "rail": rail, "power": card, "bar": bar, "vitals": vitals, "controls": controls}
	for piece: Control in scene.values():
		piece.set("panel_colour", panel)
	return scene
