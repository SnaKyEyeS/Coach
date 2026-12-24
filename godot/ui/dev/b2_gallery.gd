extends Node
## Draws the pieces of the ride over a world (B2) with fixed values, the sample
## ride of the approved mock-ups, over their stills, and saves each picture,
## alone and beside the mock-up's render. Needs a display: run it in an invisible
## compositor (`.plans/offscreen-rendering.md`).
##   --out=DIR     where (needed)
##   --mockups=DIR the mock-up folder, for `stills/` and `renders/` (needed)

const Layout := preload("res://ui/screens/ride/b2/layout.gd")
const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")

const SIZE := Vector2i(1920, 1080)
const WORLDS := {
	"flemish": "1b2733", "hairpins": "0e2228", "holloway": "13241b", "larch": "15261f",
	"balcony": "2a2236", "pasture": "1d2a35", "poster": "2a2236", "forest": "0e2228",
}
const FTP := 190.0
const BOUNDS := [0.0, 105.0, 143.0, 171.0, 200.0, 228.0, 285.0, 342.0]
## name, seconds, watts at its start and end
const SAMPLE := [["Warm-up", 600, 95, 147], ["Sweet spot 1 of 3", 600, 171, 171], ["Easy", 300, 95, 95],
	["Sweet spot 2 of 3", 600, 171, 171], ["Easy", 300, 95, 95], ["Sweet spot 3 of 3", 600, 171, 171],
	["Cool-down", 600, 95, 95]]

var _out := ""
var _mockups := ""


func _ready() -> void:
	var options := {}
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--") and argument.contains("="):
			options[argument.get_slice("=", 0).substr(2)] = argument.get_slice("=", 1)
	_out = options.get("out", "")
	_mockups = options.get("mockups", "")
	if _out.is_empty() or _mockups.is_empty():
		push_error("--out=DIR and --mockups=DIR are needed")
		get_tree().quit(1)
		return
	DirAccess.make_dir_recursive_absolute(_out)
	var shots := []
	for world: String in WORLDS:
		shots.append(["riding", world, "b2-riding-" + world])
	for world: String in ["flemish", "hairpins", "holloway"]:
		shots.append(["controls", world, "b2-controls-" + world])
		shots.append(["last10", world, "b2-last10-" + world])
	shots.append(["short", "holloway", "b2-riding-holloway-short-window"])
	shots.append(["nozones", "holloway", ""])
	for shot: Array in shots:
		await _shoot(shot[0], shot[1], shot[2])
	print("b2 gallery: %d pictures in %s" % [shots.size(), _out])
	get_tree().quit()


## The picture of the world from the mock-up's folder; flat if there is none.
func _image(path: String) -> Image:
	return Image.load_from_file(path) if FileAccess.file_exists(path) else null


func _shoot(state: String, world: String, render: String) -> void:
	var view := SubViewport.new()
	view.size = SIZE
	view.msaa_2d = Viewport.MSAA_4X
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(view)
	var still := _image("%s/stills/%s.jpg" % [_mockups, world])
	if still:
		var behind := TextureRect.new()
		behind.texture = ImageTexture.create_from_image(still)
		behind.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		behind.size = SIZE
		view.add_child(behind)
	var scene := build(state, Color(WORLDS[world]))
	for piece: Control in scene.values():
		view.add_child(piece)
	arrange(scene, Vector2(SIZE))
	if state == "controls":
		scene.controls.wake()
		scene.rail.controls = true
		scene.rail.changed()
	for i in 4:
		await get_tree().process_frame
	RenderingServer.force_draw(false)
	var image := view.get_texture().get_image()
	var name_of := "%s-%s" % [state, world]
	image.save_png("%s/%s.png" % [_out, name_of])
	var mock := _image("%s/renders/%s.png" % [_mockups, render]) if render else null
	if mock:
		_beside(mock, image).save_png("%s/side-%s.png" % [_out, name_of])
	view.queue_free()
	await get_tree().process_frame


## The mock-up on the left, what is drawn here on the right.
static func _beside(mock: Image, drawn: Image) -> Image:
	var both := Image.create(1920 + 8, 540, false, Image.FORMAT_RGBA8)
	both.fill(Color.MAGENTA)
	var halves := [mock, drawn]
	for i in 2:
		var half: Image = halves[i].duplicate()
		half.convert(Image.FORMAT_RGBA8)
		half.resize(960, 540, Image.INTERPOLATE_LANCZOS)
		both.blit_rect(half, Rect2i(0, 0, 960, 540), Vector2i(968 * i, 0))
	return both


## Where the pieces stand on a screen of a size: as on the ride screen.
static func arrange(scene: Dictionary, screen: Vector2) -> void:
	Layout.place(scene, screen, minf(screen.x / 1920.0, screen.y / 1080.0))


static func zone_of(watts: float) -> int:
	var zone := 1
	while zone < 7 and watts > BOUNDS[zone]:
		zone += 1
	return zone


static func clock(seconds: float) -> String:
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
static func build(state: String, panel: Color) -> Dictionary:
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
	var current := Rail.Current.new()
	current.name = step.name
	current.detail = "%d W · %d %% FTP" % [step.from, roundi(step.from / FTP * 100)]
	current.countdown = clock(left)
	current.progress = (now - step.at) / step.s
	current.done_text = "%s of %s" % [clock(now - step.at), clock(step.s)]
	current.zone = zone_of(step.from)
	rail.current = current
	var rows: Array[Rail.Row] = []
	if short:
		rows.assign([Rail.Row.new("Off 4 of 8", "30 s", "95 W", 1), Rail.Row.new("4 × 30 / 30 s", "", "228 / 95 W", 5),
			Rail.Row.new("Endurance", "20 min", "133 W", 2)])
		rail.more = "then Cool-down · 12 min"
	else:
		for next: Dictionary in steps.slice(i + 1, i + 4):
			rows.append(Rail.Row.new(next.name, "%d min" % (next.s / 60), "%d W" % next.from, zone_of(next.from)))
		var more := steps.size() - i - 4
		rail.more = "then %d more" % more if more > 0 else ""
	rail.rows = rows
	rail.closing = last
	rail.closing_left = 0.7
	rail.skip_text = "Skip to %s · %s" % [rows[0].name, rows[0].aim]

	var card := PowerCard.new()
	card.source = "Pedals"
	card.power = str(int(power))
	card.target = str(step.from)
	card.adherence = "on target"
	card.on_target = true
	var zones: Array[PowerCard.Zone] = []
	for z in 7:
		zones.append(PowerCard.Zone.new(z + 1, BOUNDS[z] / BOUNDS[-1], BOUNDS[z + 1] / BOUNDS[-1],
			str(int(BOUNDS[z + 1])) if z < 6 else ""))
	card.zones = zones
	card.zone = zone_of(power)
	card.needle = power / BOUNDS[-1]
	card.mark = step.from / BOUNDS[-1]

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
			zone_of((one.from + one.to) / 2.0)))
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
	graph.left_figure = clock(now)
	graph.left_word = "elapsed"
	graph.right_figure = clock(total - now)
	graph.right_word = "left"

	var controls := Controls.new()
	if state == "nozones":
		rail.current = null
		card.target = ""
		card.adherence = ""
		card.zones = []
		card.mark = -1.0
		card.no_zones = "Your FTP is not set: this ride has no power zones and no load. Set it on the Rider page to have them from the next ride on."
		graph.blocks = []
		graph.right_figure = ""
		graph.right_word = ""

	var scene := {"graph": graph, "rail": rail, "power": card, "vitals": vitals, "controls": controls}
	for piece: Control in scene.values():
		piece.set("panel_colour", panel)
	return scene
