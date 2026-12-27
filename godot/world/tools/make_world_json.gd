extends SceneTree
## Writes each world's `world.json`, the descriptor the application core reads
## (.plans/app-core-2026-12-24.md, "Worlds"): id, name, description, the route
## file, the lap's length and climb as the route itself gives them, the width of
## the road as it is drawn ("road_width_m"), the world's
## PANEL_COLOUR (the app's panels over it), its picture.webp, if it has one, its
## PLAN_PLACES as "landmarks": [{"name", "at_m"}] and its ANCHOR as "anchor":
## {"place", "lat", "lon"}, the real place the start of the route sits at, the
## top of the plan (-z) being north. A name or description already in the file
## is kept, and so is "map", which make_maps.gd writes: it stays the last entry,
## so that the two tools give the same file in either order. With --check
## nothing is written and
## the exit code is 1 if a file is missing or out of step.
##
## --check also fails for a world without a map; whether a map is older than its
## world it cannot say: run make_maps.gd after changing how a world looks.
##
## Usage: godot --headless --path harness -s tools/make_world_json.gd [-- --check]

const DESCRIPTIONS := {
	"balcony_road": "A shelf road cut into warm rock above a deep valley",
	"flemish_sky": "A Flemish dyke lane under painted cumulus",
	"hairpins": "A high pass at first light: eight hairpins to the col",
	"high_pasture": "Open alpine grass in flower, cold tarns and summits",
	"holloway": "A sunken Flemish lane in deep summer",
	"larch_climb": "A rough lane up through larch wood towards three snow peaks",
	"white_rim": "Down a red canyon wall, out along the white rim, and back up",
}


func _init() -> void:
	var check := OS.get_cmdline_user_args().has("--check")
	var stale := 0
	for id: String in World.ids():
		var world := World.load_world(id)
		if not world:
			stale += 1
			continue
		var path := world.dir().path_join("world.json")
		var old: Variant = JSON.parse_string(FileAccess.get_file_as_string(path)) if FileAccess.file_exists(path) else {}
		if not old is Dictionary:
			old = {}
		var route := Route.load_file(world.route_path())
		var card := {
			"id": id,
			"name": old.get("name", _title(world, id)),
			"description": old.get("description", DESCRIPTIONS.get(id, _title(world, id))),
			"route": world.route_path().get_file(),
			"length_m": roundi(route.length),
			"climb_m": roundi(_climb(route)),
			"road_width_m": _road_width(world, route),
		}
		if route.data.has("landmarks"):
			card["landmarks"] = route.data.landmarks.map(func(e: Dictionary) -> Dictionary:
				return {"name": e.name, "at_m": roundi(e.at_m)})
		var panel: Variant = _constant(world.get_script(), "PANEL_COLOUR", old.get("panel_colour"))
		if panel:
			card["panel_colour"] = panel
		if FileAccess.file_exists(world.dir().path_join("picture.webp")):
			card["picture"] = "picture.webp"
		var places: Array = _constant(world.get_script(), "PLAN_PLACES", [])
		if not places.is_empty():
			card["landmarks"] = places.map(func(p: Array) -> Dictionary: return {"name": p[0], "at_m": p[1]})
		var anchor: Variant = _constant(world.get_script(), "ANCHOR", null)
		if anchor:
			card["anchor"] = anchor
		if old.has("map") and FileAccess.file_exists(world.dir().path_join(old.map.dark)):
			card["map"] = old.map
		# make_maps.gd writes it, after this tool has made the file.
		if not card.has("map"):
			print("no map: %s (tools/make_maps.gd -- %s)" % [id, id])
			if check:
				stale += 1
		var text := JSON.stringify(card, "\t", false) + "\n"
		if FileAccess.get_file_as_string(path) == text:
			continue
		if check:
			print("out of step: ", id)
			stale += 1
		else:
			FileAccess.open(path, FileAccess.WRITE).store_string(text)
			print("wrote %s: %d m, %d m of climbing" % [id, card.length_m, card.climb_m])
	quit(1 if stale and check else 0)


## The width of the road where it is narrowest, in metres to a decimal: of the
## mesh that the world draws, as far as it lies above the verge (its rim is
## tucked under that). A race is ridden on so much road, and riders have to get
## by where it is narrowest, wherever that is.
func _road_width(world: World, route: Route) -> float:
	var land := world.make_land(route)
	var drawn := Node3D.new()
	world.make_terrain(land)._road(drawn)
	var least := INF
	for piece: MeshInstance3D in drawn.get_children():
		var arrays := piece.mesh.surface_get_arrays(0)
		var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
		var places: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]  # m across, m along
		var width := 0.0
		for i in range(1, points.size()):
			var s := places[i].y
			if places[i - 1].y != s:  # the next cross-section
				least = minf(least, width)
				width = 0.0
				continue
			var verge := land.profile(0.0, s, 1.0)
			var from := points[i - 1].y - verge
			var to := points[i].y - verge
			var above := 1.0 if minf(from, to) >= 0.0 else clampf(maxf(from, to) / absf(to - from), 0.0, 1.0)
			width += above * (places[i].x - places[i - 1].x)
		least = minf(least, width)
	drawn.free()
	return snappedf(least, 0.1)


## A constant of the world's script or of the kit it extends.
func _constant(script: Script, name: String, fallback: Variant) -> Variant:
	while script:
		var constants := script.get_script_constant_map()
		if constants.has(name):
			return constants[name]
		script = script.get_base_script()
	return fallback


## The words before the colon of the world script's opening comment.
func _title(world: World, id: String) -> String:
	var first := ""
	for line: String in (world.get_script() as GDScript).source_code.split("\n"):
		if line.begins_with("## ") and line.contains(":"):
			first = line
			break
	return first.trim_prefix("## ").get_slice(":", 0).strip_edges() if first.begins_with("## ") else id.capitalize()


## As the app counts it: every rise between two samples, the closing one of a
## loop included.
func _climb(route: Route) -> float:
	var sum := 0.0
	var n := route.pos.size()
	for i in (n if route.loop else n - 1):
		sum += maxf(route.pos[(i + 1) % n].y - route.pos[i].y, 0.0)
	return sum
