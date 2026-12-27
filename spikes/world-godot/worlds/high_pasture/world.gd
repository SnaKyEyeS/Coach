extends World
## High Pasture: open alpine grass in flower above the last trees, cold tarns
## that hold the peaks, a hut or two, scree under hanging ice, and painted
## clouds that drift in among the summits.

const Kit := preload("../../kits/paintedsky/kit.gd")
const Cloudscape := preload("../../kits/paintedsky/cloudscape.gd")
const Massif := preload("../../kits/mountains/massif.gd")
const Land := preload("land.gd")
const Ground := preload("terrain.gd")
const Built := preload("structures.gd")
const Hour := preload("../../kits/paintedsky/hour.gd")
const Batch := preload("../../kits/paintedsky/batch.gd")
var SHADERS := World.root().path_join("kits/paintedsky/shaders") + "/"

const PANEL_COLOUR := "#1d2a35"  ## the app's panels over this world (world.json)
const PICTURE_AT := 330.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Lac de Roselend, Beaufortain", "lat": 45.682, "lon": 6.623}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["The wall", 2400], ["The col", 3400], ["Tarn", 4900], ["Pines", 7000], ["Torrent", 7950], ["Hamlet", 9350]]
const SUN_AZIMUTH := 248.0
const SUN_ELEVATION := 37.0

const RAMPS := {
	"grass": ["#2b3a1c", "#566a30", "#93993f", "#d8c562"],
	"fir": ["#1a2b22", "#2c432c", "#496036", "#86903f"],
	"leaf": ["#23351f", "#3f5a2a", "#667a34", "#a4a648"],
}
const SWAY := {"grass": 0.16, "fir": 0.03, "leaf": 0.05}
const SOLIDS := {
	"bark": ["#4a3a2b", 0.3], "boulder": ["#aea690", 0.18],
	"flower_white": ["#f6f2e2", 0.0], "flower_yellow": ["#eec83f", 0.0], "flower_pink": ["#e8809f", 0.0],
	"flower_blue": ["#4f68b4", 0.0], "flower_orange": ["#e8781f", 0.0],
	"wall_wood": ["#6b4a33", 0.3], "wall_stone": ["#8d877b", 0.3], "roof": ["#8e8c86", 0.3], "frame": ["#e6dfca", 0.05],
	"window": ["#f0bf52", 0.05], "door": ["#3a2a20", 0.15], "shutter": ["#4f7a55", 0.2], "log": ["#8a6a48", 0.3],
	"plaster": ["#f0ead8", 0.08], "roof_red": ["#9c4a35", 0.3], "water_still": ["#6fa3b4", 0.1], "wire": ["#6d6a60", 0.0],
	"flag_red": ["#cf4a3a", 0.0], "flag_yellow": ["#efc73e", 0.0], "flag_white": ["#f3efe2", 0.0],
	"flag_blue": ["#4a70b8", 0.0], "flag_green": ["#4e9460", 0.0], "marmot": ["#96704a", 0.3],
	"cow_white": ["#e9e2d0", 0.1], "cow_brown": ["#8c5432", 0.2], "cow_black": ["#2b2622", 0.1], "cow_udder": ["#d9a392", 0.05],
}

## Massifs round the basin: [bearing°, distance, height, radius, seed, ridges, glacier, foot].
## The second towers over the climb.
const PEAKS := [
	[14.0, 4450.0, 1700.0, 1700.0, 3, 8, true, -20.0],
	[-8.0, 3150.0, 1150.0, 900.0, 41, 8, true, 90.0],
	[46.0, 4500.0, 1150.0, 1400.0, 5, 9, false, -20.0],
	[82.0, 4350.0, 1350.0, 1550.0, 8, 7, true, -20.0],
	[124.0, 4850.0, 960.0, 1450.0, 13, 8, false, -20.0],
	[165.0, 4500.0, 1300.0, 1600.0, 2, 9, false, -20.0],
	[210.0, 5000.0, 1080.0, 1500.0, 17, 7, false, -20.0],
	[252.0, 4350.0, 1400.0, 1550.0, 23, 8, true, -20.0],
	[292.0, 4750.0, 1050.0, 1400.0, 29, 9, false, -20.0],
	[322.0, 5200.0, 1500.0, 1700.0, 31, 7, false, -20.0],
]

var _land: Land
var _materials := {}
var _painted: Array = []  # every material, for the hour
var _lakes: Array = []
var _sky: ShaderMaterial
var _clouds: Array = []  # [node, home]
var _props: Batch


## The tarns are flat squares that their shader cuts to the shore.
func map_ponds(land: Landscape) -> Array[PackedVector2Array]:
	var ponds: Array[PackedVector2Array] = []
	for lake: Array in land.lakes:
		var centre := Vector2(lake[0], lake[1])
		var outline := PackedVector2Array()
		for k in 96:
			var ray := Vector2.from_angle(TAU * k / 96.0)
			var far := 2.0 * maxf(lake[2], lake[3])
			var near := 0.0
			for i in 12:
				var mid := (near + far) * 0.5
				var at := centre + ray * mid
				if land.shore(at.x, at.y, lake) < 1.0:
					near = mid
				else:
					far = mid
			outline.append(centre + ray * near)
		ponds.append(outline)
	return ponds


func make_land(route: Route) -> Landscape:
	_land = Land.new(route)
	return _land


func make_terrain(land: Landscape) -> Terrain:
	return Ground.new(land, self)


func camera_rig() -> Dictionary:
	return {"height": 2.2, "distance": 5.9, "turn": 0.22}


func clock_keys() -> Array:
	return Hour.keys(SUN_AZIMUTH, SUN_ELEVATION, Color("#9db2c2"))


func apply_clock(state: Dictionary) -> void:
	Hour.apply(_painted, state)


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#fff0cc")},
		"fog": {"colour": Color("#9db2c2"), "begin": 250.0, "end": 6000.0, "curve": 0.8, "max": 0.55, "scatter": 0.0},
		"glow": 0.0,
	}


func _to_sun() -> Vector3:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


# --- materials -------------------------------------------------------------

func _material(shader: String, params: Dictionary) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(shader if shader.begins_with("res://") else SHADERS + shader + ".gdshader")
	for k in params:
		m.set_shader_parameter(k, params[k])
	_painted.append(m)
	return m


func part(name: String) -> Material:
	if _materials.has(name):
		return _materials[name]
	var m: ShaderMaterial
	if RAMPS.has(name):
		var params := {"sway": SWAY[name]}
		for i in 4:
			params["c%d" % i] = Color(RAMPS[name][i])
		m = _material("foliage", params)
	else:
		var d: Array = SOLIDS.get(name, ["#ff00ff", 0.0])
		m = _material("solid", {"albedo": Color(d[0]), "strokes": d[1], "to_sun": _to_sun()})
		if name == "boulder":
			m.set_shader_parameter("shade", Color(0.76, 0.74, 0.72))
		if name.begins_with("flower"):
			m.set_shader_parameter("shade", Color(0.92, 0.92, 0.95))
	_materials[name] = m
	return m


## The material of a surface of a planted mesh: the same, but it fades.
func planted(name: String) -> Material:
	if RAMPS.has(name):
		return part(name)
	var key := "planted_" + name
	if not _materials.has(key):
		var m: ShaderMaterial = part(name).duplicate()
		m.shader = load(SHADERS + "solid_planted.gdshader")
		_materials[key] = m
		_painted.append(m)
	return _materials[key]


func _sky_colours() -> Dictionary:
	return {"sky_top": Color("#3f5f82"), "sky_middle": Color("#5f83a2"), "sky_low": Color("#98b4c2"),
		"sky_horizon": Color("#cdd6cf")}


## One sky, asked for by core and by extras (which paints the clouds into it),
## in either order.
func sky_material() -> Material:
	if not _sky:
		_sky = _material("sky", _sky_colours())
	return _sky


func ground_material(_l: Landscape) -> Material:
	var m := _material(World.root().path_join("worlds/high_pasture/meadow.gdshader"), {"grass_dark": Color("#56682c"), "grass": Color("#83913f"),
		"grass_light": Color("#c4b954"), "straw": Color("#b5a654"), "stone": Color("#87857e"),
		"stone_light": Color("#bdb8a8"), "pink": Color("#b5546b"), "to_sun": _to_sun()})
	# Drawn after what stands on it, so that hidden ground is not shaded.
	m.render_priority = 1
	return m


func road_material(surface: int) -> Material:
	return _material("road", {"surface": surface, "base": Color("#857356"), "worn": Color("#998668"),
		"dark": Color("#5a4a39"), "pale": Color("#c6b48e"), "grass": Color("#68732f"), "grass_light": Color("#b0a648")})


func lake_material(i: int) -> Material:
	while _lakes.size() <= i:
		var lake: Array = _land.lakes[_lakes.size()]
		var params := _sky_colours()
		params.merge({"deep": Color("#14486a"), "shallow": Color("#43a9a0"), "rock": Color("#56627a"), "snow": Color("#e4ebea"),
			"glint": Color("#eef2e6"), "basin": Vector4(lake[0], lake[1], lake[2], lake[3]), "turn": lake[5]})
		_lakes.append(_material(World.root().path_join("worlds/high_pasture/lake.gdshader"), params))
	return _lakes[i]


func water_material() -> Material:
	return lake_material(0)


func torrent_material() -> Material:
	return _material(World.root().path_join("worlds/high_pasture/torrent.gdshader"),
			{"deep": Color("#3b6d76"), "milk": Color("#8fbcbc"), "foam": Color("#eef4ee")})


## The lead car of a race's start: a four-by-four.
func lead_car_style() -> Dictionary:
	return {"kind": "offroad", "paint": Color("#c9a23a"), "roof": Color("#efe8d6")}


## A race's gantries: the pale timber of the sheds up there.
func gantry_style() -> Dictionary:
	return {"form": "timber", "linear": true,
		"post": Color("#9c7a4c"), "beam": Color("#9c7a4c"), "board": Color("#33302a"),
		"dark": Color("#2b2a24"), "light": Color("#f0e6cc"), "letters": Color("#f0e6cc"), "red": Color("#e0362a")}

func gantry_material() -> Material:
	return _material("solid", {"albedo": Color.WHITE, "strokes": 0.1, "to_sun": _to_sun()})


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#1d1a10"), "strength": 0.55})
	var colours := {"frame": "#e8e2d0", "black": "#1f1e1c", "shorts": "#23252a", "jersey": RiderLooks.OWN_IN.high_pasture,
		"stripe": "#f0e6cc", "skin": "#d39a76", "helmet": "#eee6d0", "shoe": "#e8e4d8", "rim": "#b9b6a8"}
	return _material("solid", {"albedo": Color(colours[name]), "strokes": 0.06, "to_sun": _to_sun(),
		"stroke_scale": Vector3(0.12, 0.05, 0.12)})


# --- plants -----------------------------------------------------------------

func mesh(kind: String, variant: int) -> Mesh:
	var kit := MeshKit.new()
	match kind:
		"tuft": Kit.tuft(kit, "grass", 34, 0.28, 0.05, 0.47, 0.7, variant)
		"tuft_long": Kit.tuft(kit, "grass", 30, 0.5, 0.062, 0.44, 0.5, variant)
		"tuft_mid": Kit.tuft(kit, "grass", 15, 0.34, 0.13, 0.52, 0.65, variant)
		"tuft_far": Kit.tuft(kit, "grass", 6, 0.4, 0.2, 0.7, 0.6, variant)
		"white": Kit.flowers(kit, "flower_white", 14, 0.34, 0.075, 6, 0.52, variant)
		"yellow": Kit.flowers(kit, "flower_yellow", 19, 0.3, 0.07, 5, 0.57, variant)
		"blue": Kit.flowers(kit, "flower_blue", 16, 0.27, 0.07, 5, 0.46, variant)
		"pink": Kit.flowers(kit, "flower_pink", 24, 0.4, 0.075, 5, 0.64, variant)
		"orange": Kit.flowers(kit, "flower_orange", 14, 0.3, 0.065, 6, 0.52, variant)
		"pine0": kit = Kit.dwarf_pine(0, variant)
		"pine1": kit = Kit.dwarf_pine(1, variant)
		"fence": kit = Built.fence()
		"rose":
			Kit.tuft(kit, "leaf", 26, 0.42, 0.11, 0.45, 1.1, variant)
			Kit.flowers(kit, "flower_pink", 30, 0.6, 0.085, 5, 0.55, variant)
		"fir0": kit = Kit.fir(0, variant)
		"fir1": kit = Kit.fir(1, variant)
		"boulder": kit = Kit.boulder(variant, 1.0, 2)
		"boulder_far": kit = Kit.boulder(variant, 1.0, 1)
		"stone": kit = Kit.boulder(variant, 0.55, 0)
	return kit.build(planted)


func plant_jobs() -> Array[Callable]:
	return [_verge.bind(-1.0), _verge.bind(1.0), _meadow, _rocks, _firs, _pines, _fences]


func plant(p: Planting) -> void:
	for job in plant_jobs():
		job.call(p)


func _put(p: Planting, kind: String, at: Vector3, size: float, tone: float, cell: int, begin: float, end: float) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU), cell, begin, end, Color(tone, p.rng.randf(), 0, 0))


## Whether a plant may stand here: dry, and not on bare scree.
func _green(x: float, z: float) -> bool:
	for lake: Array in _land.lakes:
		if _land.shore(x, z, lake) < 1.09:
			return false
	return _land.scree(x, z).x < 0.35


func _ground_at(x: float, z: float) -> Vector3:
	return Vector3(x, _land.height(x, z), z)


func _noisy(s: float, k: float) -> float:
	return sin(s * 0.071 * k) * 0.5 + sin(s * 0.023 * k + k) * 0.5


## Grass and flowers along the road, thickest at its edge.
func _verge(p: Planting, side: float) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		var centre := p.route.point(s)
		var right := p.route.right(s) * side
		var fwd := p.route.forward(s)
		var drift := _noisy(s, 1.0 + side * 0.3)
		for i in roundi(5.5 * p.detail):
			# Most near the edge, thinning outwards.
			var d := 2.0 + pow(rng.randf(), 1.7) * 9.0
			var q := centre + right * d + fwd * rng.randf()
			if not _green(q.x, q.z) or _land.torrent(q.x, q.z) < 3.5:
				continue
			var tall := d > 2.6 and _noisy(s + d * 7.0, 2.3) > 0.25
			var at := _ground_at(q.x, q.z)
			var size := rng.randf_range(0.7, 1.2)
			var tone := clampf(0.48 + drift * 0.22 + _noisy(s * 3.0 + d * 11.0, 2.1) * 0.4 + rng.randf_range(-0.12, 0.12), 0, 1)
			_put(p, "tuft_long" if tall else "tuft", at, size, tone, 24, 0.0, 26.0)
			if rng.randf() < 0.45:
				_put(p, "tuft_mid", at, size * (1.35 if tall else 1.05), tone, 48, 26.0, 46.0)
		# Flowers in drifts of one kind.
		for i in 3:
			var d := rng.randf_range(1.85, 10.0)
			var q := centre + right * d + fwd * rng.randf()
			if _noisy(s + d * 9.0, 1.7) < -0.15 or not _green(q.x, q.z) or _land.torrent(q.x, q.z) < 4.0:
				continue
			var pick := _noisy(s + side * 40.0 + d * 3.0, 0.5)
			var kind := "white" if pick > 0.45 else "orange" if pick > 0.2 else "yellow" if pick > -0.05 else "blue" if pick > -0.4 else "pink"
			_put(p, kind, _ground_at(q.x, q.z), rng.randf_range(0.75, 1.15), 0.5, 32, 0.0, 65.0)
		s += 1.0


## Tussocks further out, and clumps of alpine rose.
func _meadow(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		var centre := p.route.point(s)
		var right := p.route.right(s)
		for i in roundi(7 * p.detail):
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var q := centre + right * side * rng.randf_range(8.0, 75.0) + p.route.forward(s) * rng.randf_range(0.0, 4.0)
			if _green(q.x, q.z) and p.clear_of_road(q, 7.0):
				_put(p, "tuft_far", _ground_at(q.x, q.z), rng.randf_range(0.7, 1.3), clampf(0.45 + _noisy(q.x + q.z, 0.6) * 0.3, 0, 1), 48, 34.0, 120.0)
		if rng.randf() < 0.55:
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var q := centre + right * side * (rng.randf_range(2.8, 7.0) if rng.randf() < 0.45 else rng.randf_range(7.0, 30.0))
			for i in rng.randi_range(1, 5):
				var r := q + Vector3(rng.randf_range(-2.5, 2.5), 0, rng.randf_range(-2.5, 2.5))
				if _green(r.x, r.z) and p.clear_of_road(r, 2.4):
					_put(p, "rose", _ground_at(r.x, r.z), rng.randf_range(0.7, 1.3), rng.randf_range(0.3, 0.7), 48, 0.0, 130.0)
		s += 4.0


## Boulders dropped on the meadow, and the broken stone of the fans.
func _rocks(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		if rng.randf() < 0.8:
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var near := rng.randf() < 0.45
			var q := p.route.point(s) + p.route.right(s) * side * (rng.randf_range(4.0, 14.0) if near else rng.randf_range(14.0, 90.0))
			if p.clear_of_road(q, 3.5):
				for i in rng.randi_range(1, 3):
					var r := q + Vector3(rng.randf_range(-3, 3), 0, rng.randf_range(-3, 3))
					var size := rng.randf_range(0.35, 1.0) if near else rng.randf_range(0.6, 2.4)
					var at := _ground_at(r.x, r.z)
					_put(p, "boulder", at, size, rng.randf(), 48, 0.0, 90.0)
					_put(p, "boulder_far", at, size, rng.randf(), 96, 90.0, 600.0)
		s += 9.0
	for f: Array in _land.fans:
		var foot := Vector2(f[0], f[1])
		var axis := Vector2(f[2], f[3]) - foot
		for i in roundi(2000 * p.detail):
			var t := rng.randf()
			var across := axis.orthogonal().normalized() * rng.randf_range(-1.0, 1.0) * lerpf(120.0, 14.0, t)
			var q := foot + axis * t + across
			if route_clear(p, q):
				var big := pow(rng.randf(), 4.0) * 2.2 + 0.25
				_put(p, "stone", _ground_at(q.x, q.y), big, rng.randf(), 128, 0.0, 230.0 if big < 0.7 else 480.0)


func route_clear(p: Planting, q: Vector2) -> bool:
	return p.clear_of_road(Vector3(q.x, 0, q.y), 3.0)


## The last firs: in small stands, mostly low down and by the water.
func _firs(p: Planting) -> void:
	var rng := p.rng
	# Stands of old pines close by the road, to ride up to.
	for spot: Array in [["tarn", 0.25, -13.0], ["tarn", 0.52, 16.0], ["tarn", 0.8, -15.0], ["climb", 0.15, 14.0],
			["climb", 0.75, -17.0], ["pines", 0.15, -16.0], ["pines", 0.55, 14.0], ["torrent", 0.75, -14.0], ["cattle", 0.95, -18.0],
			["scree", 0.85, 15.0]]:
		var s := _through(p, spot[0], spot[1])
		var c := p.route.point(s) + p.route.right(s) * float(spot[2])
		for i in rng.randi_range(6, 9):
			var q := c + Vector3(rng.randf_range(-6, 6), 0, rng.randf_range(-6, 6))
			if not _green(q.x, q.z) or not p.clear_of_road(q, 8.0) or _land.torrent(q.x, q.z) < 6.0:
				continue
			var x := p.xform(_ground_at(q.x, q.z), Vector3.ONE * rng.randf_range(0.8, 1.6), rng.randf() * TAU)
			var tone := Color(rng.randf_range(0.3, 0.7), rng.randf(), 0, 0)
			p.put("fir0", x, 32, 0.0, 80.0, tone)
			p.put("fir1", x, 96, 80.0, 1600.0, tone)
	for k in 260:
		var s := rng.randf() * p.route.length
		var side := -1.0 if rng.randf() < 0.5 else 1.0
		var c := p.route.point(s) + p.route.right(s) * side * rng.randf_range(16.0, 420.0)
		# Higher ground carries fewer.
		if c.y > 22.0 and rng.randf() < 0.7:
			continue
		for i in rng.randi_range(2, 9):
			var q := c + Vector3(rng.randf_range(-13, 13), 0, rng.randf_range(-13, 13))
			if not _green(q.x, q.z) or not p.clear_of_road(q, 9.0):
				continue
			var at := _ground_at(q.x, q.z)
			var size := rng.randf_range(0.55, 1.35)
			var tone := rng.randf_range(0.3, 0.7)
			var yaw := rng.randf() * TAU
			p.put("fir0", p.xform(at, Vector3.ONE * size, yaw), 32, 0.0, 80.0, Color(tone, rng.randf(), 0, 0))
			p.put("fir1", p.xform(at, Vector3.ONE * size, yaw), 96, 80.0, 1600.0, Color(tone, rng.randf(), 0, 0))


## The road distance `t` of the way through a stretch.
func _through(p: Planting, stretch: String, t: float) -> float:
	var span: Array = p.route.data.story[stretch]
	var long := fposmod(float(span[1]) - float(span[0]), p.route.length)
	return fposmod(float(span[0]) + long * t, p.route.length)


## Dwarf pine and alpine rose crowding the way down, and knots of it elsewhere.
func _pines(p: Planting) -> void:
	var rng := p.rng
	var span: Array = p.route.data.story.pines
	var s := float(span[0])
	while s < float(span[1]):
		for i in roundi(4 * p.detail):
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var d := 2.9 + pow(rng.randf(), 1.6) * 34.0
			var q := p.route.point(s + rng.randf() * 5.0) + p.route.right(s) * side * d
			if not _green(q.x, q.z) or not p.clear_of_road(q, 2.6) or _noisy(q.x * 2.0 + q.z, 0.9) < -0.3:
				continue
			var at := _ground_at(q.x, q.z)
			if rng.randf() < 0.7:
				var x := p.xform(at, Vector3.ONE * rng.randf_range(0.6, 1.5), rng.randf() * TAU)
				var tone := Color(rng.randf_range(0.3, 0.7), rng.randf(), 0, 0)
				p.put("pine0", x, 32, 0.0, 60.0, tone)
				p.put("pine1", x, 96, 60.0, 500.0, tone)
			else:
				_put(p, "rose", at, rng.randf_range(0.8, 1.5), rng.randf_range(0.3, 0.7), 48, 0.0, 130.0)
		s += 5.0


## Two wires on posts beside the cattle meadows.
func _fences(p: Planting) -> void:
	for stretch in ["cattle", "climb"]:
		var side := -1.0 if stretch == "cattle" else 1.0
		var span: Array = p.route.data.story[stretch]
		var s := float(span[0])
		while s < float(span[1]):
			var a := p.route.point(s) + p.route.right(s) * side * 3.6
			var b := p.route.point(s + 4.0) + p.route.right(s + 4.0) * side * 3.6
			if _land.torrent(a.x, a.z) > 8.0:
				var at := _ground_at(a.x, a.z)
				var to := _ground_at(b.x, b.z) - at
				p.put("fence", Transform3D(Basis.looking_at(-to.normalized(), Vector3.UP) * Basis.from_scale(Vector3(1, 1, to.length() / 4.0)), at),
						64, 0.0, 220.0, Color(0.5, 0.5, 0, 0))
			s += 4.0


# --- landmarks ----------------------------------------------------------------

## Puts a built thing beside the road: `off` metres right (left if negative) at
## `s`, its front turned to the road unless `yaw` says otherwise, `lift` over
## the road's height if given rather than on the ground.
func _place(p: Planting, kit: MeshKit, s: float, off: float, yaw := INF, size := 1.0, lift := INF) -> void:
	var centre := p.route.point(s)
	var q := centre + p.route.right(s) * off
	var at := _ground_at(q.x, q.z)
	if lift != INF:
		at.y = centre.y + lift
	var to := centre - at
	_build(kit, at, atan2(to.x, to.z) if yaw == INF else yaw, size)


## Adds a built thing to the props, which are drawn together.
func _build(kit: MeshKit, at: Vector3, yaw: float, size := 1.0, range_end := 0.0) -> void:
	_props.add(kit, Transform3D(Basis(Vector3.UP, yaw) * Basis.from_scale(Vector3.ONE * size), at), range_end)


## The yaw that lays a mesh's z axis along the road at `s`.
func _along(p: Planting, s: float) -> float:
	var f := p.route.forward(s)
	return atan2(f.x, f.z)


## The bridge over the torrent near `near` m, as long as the bed cut under the
## road. The route's "at" is some metres off the water's line, so the crossing is
## looked for.
func _bridge(p: Planting, near: float) -> void:
	var mid := near
	var least := INF
	for k in range(-60, 61):
		var q := p.route.point(near + k * 0.5)
		var d: float = _land.torrent(q.x, q.z)
		if d < least:
			least = d
			mid = near + k * 0.5
	var cut := func(s: float) -> bool:
		var q := p.route.point(s)
		return q.y - _land.height(q.x, q.z) > 0.35
	var from := mid
	var to := mid
	while mid - from < 30.0 and cut.call(from):
		from -= 0.5
	while to - mid < 30.0 and cut.call(to):
		to += 0.5
	var origin := p.route.point(mid) - Vector3(0, 0.02, 0)
	_build(Built.bridge(p.route, from, to, p.route.point(mid)), origin, 0.0)


func extras(root: Node3D, p: Planting) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 41
	_paint_clouds(root)
	_props = Batch.new(part, _material("prop", {"to_sun": _to_sun()}), 320.0)
	_hamlet(p, rng)
	_shores(p, rng)
	_cols(p, rng)
	for t: Dictionary in p.route.data.torrents:
		_bridge(p, t.at)
	_torrent_stones(root, p, rng)
	_herds(p, rng)
	_marmots(p, rng)
	_props.flush(root)
	var cliff := _cliff(root, p)
	var meshes := _mountains(root)
	meshes.append(cliff)
	_skylines(meshes)
	_drifting(root)
	_birds(root, p)


## Washed boulders along both banks of each torrent.
func _torrent_stones(root: Node3D, p: Planting, rng: RandomNumberGenerator) -> void:
	var rocks := [Kit.boulder(0, 1.0, 1).build(part), Kit.boulder(2, 1.0, 1).build(part)]
	for t: Dictionary in _land.torrents:
		var line: Array = t.line
		var spots: Array = [[], []]
		for i in line.size() - 1:
			var a := Vector2(line[i][0], line[i][1])
			var b := Vector2(line[i + 1][0], line[i + 1][1])
			var side := (b - a).normalized().orthogonal()
			for k in 9:
				var q := a.lerp(b, rng.randf()) + side * (-1.0 if rng.randf() < 0.5 else 1.0) * rng.randf_range(2.4, 9.0)
				if p.clear_of_road(Vector3(q.x, 0, q.y), 3.4):
					var size := Vector3.ONE * (0.25 + pow(rng.randf(), 2.5) * 1.6)
					spots[rng.randi() % 2].append(Transform3D(Basis(Vector3.UP, rng.randf() * TAU) * Basis.from_scale(size), _ground_at(q.x, q.y)))
		# One draw for each shape of stone, not one for each stone.
		for k in 2:
			var mm := MultiMesh.new()
			mm.transform_format = MultiMesh.TRANSFORM_3D
			mm.mesh = rocks[k]
			mm.instance_count = spots[k].size()
			for i in mm.instance_count:
				mm.set_instance_transform(i, spots[k][i])
			var mi := MultiMeshInstance3D.new()
			mi.multimesh = mm
			mi.visibility_range_end = 700.0
			root.add_child(mi)


## A cluster of huts round a chapel and a trough, close by the road.
func _hamlet(p: Planting, rng: RandomNumberGenerator) -> void:
	for spot: Array in [[0.18, -13.0], [0.3, 14.0], [0.52, -19.0], [0.62, 12.0], [0.74, -12.0]]:
		_place(p, Built.hut(rng), _through(p, "hamlet", spot[0]), spot[1])
	_place(p, Built.chapel(), _through(p, "hamlet", 0.42), 11.0, INF, 1.15)
	var s := _through(p, "hamlet", 0.38)
	_place(p, Built.trough(), s, -4.2, _along(p, s) + PI * 0.5)


func _shores(p: Planting, rng: RandomNumberGenerator) -> void:
	# A hut across each tarn, mirrored in it.
	for lake: Array in _land.lakes:
		var centre := Vector3(lake[0], 0, lake[1])
		var near := p.route.nearest(lake[0], lake[1], 700.0)
		var away: Vector3 = (centre - p.route.point(near[1])) * Vector3(1, 0, 1)
		var out := away.normalized()
		var at := centre + out * (float(lake[2]) * 1.1) + out.cross(Vector3.UP) * float(lake[3]) * 0.5
		_build(Built.hut(rng), _ground_at(at.x, at.z), atan2(-out.x, -out.z) + 0.3, 1.6)


## The two saddles: bunting over the road, cairns, a cross.
func _cols(p: Planting, rng: RandomNumberGenerator) -> void:
	var tops := [_summit(p, "col"), _summit(p, "climb")]
	for i in tops.size():
		var s: float = tops[i]
		_place(p, Built.bunting(rng, 11.0), s, 0.0, _along(p, s), 1.0, -0.1)
		_place(p, Built.cross(), s + 14.0, -7.0 if i == 0 else 7.0, _along(p, s), 1.2)
		for k in 7:
			var side := -1.0 if k % 2 == 0 else 1.0
			_place(p, Built.cairn(rng, rng.randf_range(1.0, 2.2)), s - 60.0 + k * 21.0, side * rng.randf_range(3.4, 8.0), rng.randf() * TAU)


func _summit(p: Planting, stretch: String) -> float:
	var best := _through(p, stretch, 0.0)
	for i in 41:
		var s := _through(p, stretch, i / 40.0)
		if p.route.point(s).y > p.route.point(best).y:
			best = s
	return best


func _herds(p: Planting, rng: RandomNumberGenerator) -> void:
	var poses := {}
	for herd: Array in [["cattle", 0.15, 14.0, 5], ["cattle", 0.55, -16.0, 7], ["cattle", 0.85, 9.0, 3], ["lake", 0.75, 12.0, 4],
			["climb", 0.3, -13.0, 3], ["torrent", 0.3, 15.0, 4],
			["cattle", 0.32, 7.0, 4], ["cattle", 0.7, -7.0, 4], ["hamlet", 0.9, 10.0, 3], ["tarn", 0.6, 8.0, 4]]:
		var s := _through(p, herd[0], herd[1])
		for i in int(herd[3]):
			var key := Vector2i(rng.randi() % 2, 0 if rng.randf() < 0.5 else 1 if rng.randf() < 0.7 else 2)
			if not poses.has(key):
				poses[key] = Kit.cow(key.x, key.y)
			var at := s + rng.randf_range(-14.0, 14.0)
			var off: float = herd[2] + signf(herd[2]) * rng.randf_range(-3.0, 14.0)
			var q := p.route.point(at) + p.route.right(at) * off
			if not _green(q.x, q.z) or _land.torrent(q.x, q.z) < 4.0:
				continue
			var yaw := rng.randf() * TAU
			_build(poses[key], _ground_at(q.x, q.z), yaw, rng.randf_range(1.15, 1.35), 600.0)


## Great boulders by the road with marmots whistling on top.
func _marmots(p: Planting, rng: RandomNumberGenerator) -> void:
	var rock := Kit.boulder(1, 1.0, 2)
	var beast := Built.marmot()
	for spot: Array in [["climb", 0.62, -7.5], ["climb", 0.68, 8.0], ["pines", 0.25, 7.0], ["pines", 0.9, -8.0],
			["scree", 0.55, -7.0], ["wall", 0.12, 8.0], ["wall", 0.8, 9.0]]:
		var s := _through(p, spot[0], spot[1])
		var q := p.route.point(s) + p.route.right(s) * float(spot[2])
		var size := rng.randf_range(2.2, 3.4)
		var at := _ground_at(q.x, q.z)
		_build(rock, at, rng.randf() * TAU, size)
		var perch := at + Vector3(0, size * 0.86, 0)
		var to := p.route.point(s - 20.0) - perch
		_build(beast, perch, atan2(-to.z, to.x), 1.3)


## The wall the climb runs under: rock falling in columns, meltwater, and the
## glacier's lip over the top. Returns its mesh, for the lakes' mirrors.
func _cliff(root: Node3D, p: Planting) -> MeshInstance3D:
	var span: Array = p.route.data.story.wall
	var long := float(span[1]) - float(span[0])
	var noise := FastNoiseLite.new()
	noise.seed = 27
	noise.frequency = 1.0 / 70.0
	noise.fractal_octaves = 3
	var step := 6.0
	var columns := int(long / step) + 1
	# Rows: up the face (share of its height), the ice lip, then the back slope.
	var profile := [[0.0, 0.0], [0.08, 2.0], [0.2, 8.0], [0.3, 9.0], [0.34, 16.0], [0.5, 19.0], [0.62, 27.0], [0.66, 34.0],
		[0.82, 37.0], [1.0, 44.0], [1.02, 36.0], [1.16, 38.0], [1.24, 62.0], [0.7, 130.0], [0.0, 230.0]]
	var rows := profile.size()
	var grid: Array = []
	for i in columns:
		var s := float(span[0]) + i * step
		var t := i * step / long
		var rise := smoothstep(0.0, 0.16, t) * (1.0 - smoothstep(0.84, 1.0, t))
		var height := rise * (78.0 + noise.get_noise_1d(s * 0.4) * 50.0)
		var back := 46.0 + noise.get_noise_1d(s * 0.25 + 900.0) * 34.0
		var left := -p.route.right(s)
		var foot := p.route.point(s) + left * back
		foot.y = _land.height(foot.x, foot.z) - 2.0
		var column: Array[Vector3] = []
		for r in rows:
			var up: float = profile[r][0]
			var rib := noise.get_noise_2d(s * 1.7, up * 60.0) * 15.0 + noise.get_noise_2d(s * 6.0, up * 200.0) * 4.0
			var q := foot + left * (float(profile[r][1]) * (0.4 + rise * 0.6) + rib * rise * smoothstep(0.0, 0.1, up))
			q.y = foot.y + height * up + rib * 0.25 * rise
			if r >= 10 and r <= 11:
				q.y += maxf(noise.get_noise_1d(s * 2.3 + 40.0), -0.15) * 26.0 * rise
			if r == rows - 1:
				q.y = _land.height(q.x, q.z) - 4.0
			column.append(q)
		grid.append(column)
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv := PackedVector2Array()
	var col := PackedColorArray()
	for i in columns - 1:
		for r in rows - 1:
			var ice := 1.0 if r >= 9 and r <= 11 else 0.0
			var quad := [[i, r], [i + 1, r], [i + 1, r + 1], [i, r], [i + 1, r + 1], [i, r + 1]]
			for half in 2:
				var a: Vector3 = grid[quad[half * 3][0]][quad[half * 3][1]]
				var b: Vector3 = grid[quad[half * 3 + 1][0]][quad[half * 3 + 1][1]]
				var c: Vector3 = grid[quad[half * 3 + 2][0]][quad[half * 3 + 2][1]]
				var n := (c - a).cross(b - a).normalized()
				for k in 3:
					var at: Array = quad[half * 3 + k]
					v.append(grid[at[0]][at[1]])
					nor.append(n)
					uv.append(Vector2(at[0] * step, profile[at[1]][0]))
					col.append(Color(ice, 0, 0))
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_NORMAL] = nor
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_COLOR] = col
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var falls := PackedFloat32Array()
	for share: float in [0.24, 0.37, 0.405, 0.58, 0.72, -10.0]:
		falls.append(share * long)
	var mat := _material(World.root().path_join("worlds/high_pasture/cliff.gdshader"), {"rock_lit": Color("#8b7b66"), "rock_shade": Color("#57504d"),
		"ledge": Color("#6d7a34"), "ice": Color("#e2f1ee"), "ice_shade": Color("#6fa9c0"), "foam": Color("#f2f6ef"),
		"to_sun": _to_sun(), "falls": falls})
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	root.add_child(mi)
	return mi


## Choughs wheeling over the cols, the wall and the hamlet.
func _birds(root: Node3D, p: Planting) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 8
	var kit := MeshKit.new()
	for w: float in [-1.0, 1.0]:
		var nose := kit.vertex("bird", Vector3(0, 0, -0.14), Vector3.UP, Color(1, 1, 1, 0))
		kit.vertex("bird", Vector3(w * 0.75, 0, 0.06), Vector3.UP, Color(1, 1, 1, 1))
		kit.vertex("bird", Vector3(0, 0, 0.16), Vector3.UP, Color(1, 1, 1, 0))
		kit.index("bird", nose, nose + 1, nose + 2)
	var mat := _material("flyer", {"albedo": Color("#23282f")})
	var mesh := kit.build(func(_n: String) -> Material: return mat)
	for flock: Array in [["col", 0.3, -20.0, 18.0, 9], ["wall", 0.4, -30.0, 30.0, 7], ["wall", 0.75, 15.0, 22.0, 5],
			["scree", 0.4, 20.0, 16.0, 6], ["climb", 0.95, 10.0, 17.0, 8], ["hamlet", 0.45, 6.0, 20.0, 6], ["lake", 0.6, -25.0, 14.0, 5]]:
		var s := _through(p, flock[0], flock[1])
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.use_custom_data = true
		mm.mesh = mesh
		mm.instance_count = flock[4]
		for i in mm.instance_count:
			mm.set_instance_transform(i, Transform3D.IDENTITY)
			mm.set_instance_custom_data(i, Color(rng.randf(), rng.randf(), rng.randf(), 0))
		var mi := MultiMeshInstance3D.new()
		mi.multimesh = mm
		mi.position = p.route.point(s) + p.route.right(s) * float(flock[2]) + Vector3(0, flock[3], 0)
		mi.custom_aabb = AABB(Vector3(-45, -12, -45), Vector3(90, 24, 90))
		root.add_child(mi)


func _mountains(root: Node3D) -> Array:
	var looks := {"rock": ["#948877", "#565a6e", 0], "snow": ["#948877", "#565a6e", 0], "ice": ["#d6e2e2", "#8aa8ba", 2],
		"moraine": ["#8d877a", "#64646c", 4], "scree": ["#aaa494", "#77767a", 3]}
	var crag := FastNoiseLite.new()
	crag.seed = 19
	crag.frequency = 1.0 / 340.0
	crag.fractal_type = FastNoiseLite.FRACTAL_RIDGED
	crag.fractal_octaves = 4
	var out: Array = []
	for peak: Array in PEAKS:
		var bearing := deg_to_rad(peak[0])
		var spec := {"pos": Vector3(sin(bearing), 0, -cos(bearing)) * float(peak[1]) + Vector3(0, peak[7], 0),
			"height": peak[2], "radius": peak[3], "seed": peak[4], "ridges": peak[5], "snow": 0.4, "fall": 1.05}
		if peak[6]:
			spec.glacier = fposmod(bearing + PI + 0.15, TAU)
			spec.glacier_form = "tongue"
		var mats := {}
		var snow_line: float = float(peak[7]) + float(peak[2]) * 0.66
		var material := func(name: String) -> Material:
			if not mats.has(name):
				var look: Array = looks[name]
				mats[name] = _material(World.root().path_join("worlds/high_pasture/massif.gdshader"), {"lit_colour": Color(look[0]),
					"shade_colour": Color(look[1]), "haze_colour": Color("#8ea6bc"), "to_sun": _to_sun(), "kind": look[2],
					"snow_lit": Color("#f3efe0"), "snow_shade": Color("#9fb4ca"), "snow_line": snow_line})
			return mats[name]
		Massif.build(root, spec, material)
		var mi: MeshInstance3D = root.get_child(root.get_child_count() - 1)
		mi.mesh = _crag_mesh(mi.mesh, mi.position, crag)
		out.append(mi)
	return out


## Each tarn's own horizon, as tangents of elevation by azimuth, for its mirror.
func _skylines(meshes: Array) -> void:
	for n in _land.lakes.size():
		var lake: Array = _land.lakes[n]
		var eye := Vector3(lake[0], lake[4], lake[1])
		var skyline := PackedFloat32Array()
		skyline.resize(128)
		for mi: MeshInstance3D in meshes:
			for k in mi.mesh.get_surface_count():
				var v: PackedVector3Array = mi.mesh.surface_get_arrays(k)[Mesh.ARRAY_VERTEX]
				for i in range(0, v.size() - 2, 3):
					_skyline_edge(skyline, mi.position + v[i] - eye, mi.position + v[i + 1] - eye)
					_skyline_edge(skyline, mi.position + v[i + 1] - eye, mi.position + v[i + 2] - eye)
		lake_material(n).set_shader_parameter("skyline", skyline)


## The massif's planes cut finer and broken into crags: each corner is moved by
## noise of its own place, so shared edges stay closed.
func _crag_mesh(source: Mesh, at: Vector3, crag: FastNoiseLite) -> ArrayMesh:
	var out := ArrayMesh.new()
	for k in source.get_surface_count():
		var a := source.surface_get_arrays(k)
		var v: PackedVector3Array = a[Mesh.ARRAY_VERTEX]
		var uv: PackedVector2Array = a[Mesh.ARRAY_TEX_UV]
		var idx: PackedInt32Array = a[Mesh.ARRAY_INDEX]
		var tris: Array = []  # [p0, p1, p2, uv0, uv1, uv2]
		for i in range(0, idx.size(), 3):
			tris.append([v[idx[i]], v[idx[i + 1]], v[idx[i + 2]], uv[idx[i]], uv[idx[i + 1]], uv[idx[i + 2]]])
		for level in 3:
			var finer: Array = []
			for t: Array in tris:
				var m01: Vector3 = (t[0] + t[1]) * 0.5
				var m12: Vector3 = (t[1] + t[2]) * 0.5
				var m20: Vector3 = (t[2] + t[0]) * 0.5
				var u01: Vector2 = (t[3] + t[4]) * 0.5
				var u12: Vector2 = (t[4] + t[5]) * 0.5
				var u20: Vector2 = (t[5] + t[3]) * 0.5
				finer.append([t[0], m01, m20, t[3], u01, u20])
				finer.append([m01, t[1], m12, u01, t[4], u12])
				finer.append([m20, m12, t[2], u20, u12, t[5]])
				finer.append([m01, m12, m20, u01, u12, u20])
			tris = finer
		var nv := PackedVector3Array()
		var nn := PackedVector3Array()
		var nu := PackedVector2Array()
		var ni := PackedInt32Array()
		for t: Array in tris:
			var p: Array[Vector3] = []
			for c in 3:
				var q: Vector3 = t[c]
				var w := at + q
				var rise := crag.get_noise_3d(w.x, w.y * 1.5, w.z)
				var out_dir := Vector3(q.x, 0, q.z).normalized()
				var amount := 85.0 * smoothstep(0.0, 160.0, w.y)
				p.append(q + out_dir * rise * amount + Vector3(0, rise * amount * 0.55, 0))
			var normal := (p[2] - p[0]).cross(p[1] - p[0]).normalized()
			if normal.y < 0.0:
				normal = -normal
			for c in 3:
				ni.append(nv.size())
				nv.append(p[c])
				nn.append(normal)
				nu.append(t[3 + c])
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = nv
		arrays[Mesh.ARRAY_NORMAL] = nn
		arrays[Mesh.ARRAY_TEX_UV] = nu
		arrays[Mesh.ARRAY_INDEX] = ni
		out.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
		out.surface_set_material(k, source.surface_get_material(k))
	return out


func _skyline_edge(skyline: PackedFloat32Array, a: Vector3, b: Vector3) -> void:
	for k in 9:
		var q := a.lerp(b, k / 8.0)
		var i := int(fposmod(atan2(q.x, -q.z) / TAU, 1.0) * 128.0) % 128
		skyline[i] = maxf(skyline[i], q.y / maxf(Vector2(q.x, q.z).length(), 1.0))


func _drifting(root: Node3D) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 6
	var mat := _material(World.root().path_join("worlds/high_pasture/drift.gdshader"), {"lit": Color("#f4efdc"), "shaded": Color("#b4bcc4")})
	var quad := QuadMesh.new()
	quad.size = Vector2(2, 2)
	quad.material = mat
	quad.custom_aabb = AABB(Vector3(-2, -2, -2), Vector3(4, 4, 4))
	for peak: Array in PEAKS:
		for i in (3 if peak[0] == -8.0 else 2 if peak[6] else 1):
			var bearing := deg_to_rad(peak[0] + rng.randf_range(-12.0, 12.0))
			# In front of the summit, on the flank.
			var home := Vector3(sin(bearing), 0, -cos(bearing)) * (float(peak[1]) - float(peak[3]) * rng.randf_range(0.55, 0.9))
			home.y = float(peak[7]) + float(peak[2]) * rng.randf_range(0.55, 0.9)
			var mi := MeshInstance3D.new()
			mi.mesh = quad
			mi.position = home
			mi.scale = Vector3(float(peak[3]) * rng.randf_range(0.35, 0.6), float(peak[2]) * rng.randf_range(0.11, 0.18), 1)
			mi.set_instance_shader_parameter("seed", rng.randf())
			root.add_child(mi)
			_clouds.append([mi, home, rng.randf() * TAU])


func _paint_clouds(root: Node3D) -> void:
	var near := Cloudscape.strew([
		[-33.0, 19.0, 15.0, 9.0], [2.0, 27.0, 13.0, 7.0], [38.0, 20.0, 17.0, 11.0], [-75.0, 14.0, 13.0, 8.0],
	], 14, Vector2(13.0, 33.0), Vector2(8.0, 17.0), Vector2(0.45, 0.65), 15)
	var far := Cloudscape.strew([], 16, Vector2(5.0, 10.0), Vector2(3.0, 8.0), Vector2(0.3, 0.45), 21)
	near.sort_custom(func(a: Array, b: Array) -> bool: return a[1] > b[1])
	far.sort_custom(func(a: Array, b: Array) -> bool: return a[1] < b[1])
	Cloudscape.bake(root, near, far, {"lit": Color("#f4edd6"), "half_lit": Color("#e0dccd"), "shaded": Color("#b4b9ba"),
		"belly": Color("#748698")}, [sky_material()] + _lake_materials())


func _lake_materials() -> Array:
	return range(_land.lakes.size()).map(func(i: int) -> Material: return lake_material(i))


## The clouds among the summits pass to and fro, hiding and showing them.
func update(_s: float, _canopy: float) -> void:
	var t := Time.get_ticks_msec() * 0.001
	for c: Array in _clouds:
		var home: Vector3 = c[1]
		var across := Vector3(home.z, 0, -home.x).normalized()
		(c[0] as Node3D).position = home + across * sin(t * 0.011 + c[2]) * 420.0
