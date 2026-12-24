extends World
## High Pasture: open alpine grass in flower above the last trees, cold tarns
## that hold the peaks, a hut or two, scree under hanging ice, and painted
## clouds that drift in among the summits.

const Kit := preload("../../kits/paintedsky/kit.gd")
const Cloudscape := preload("../../kits/paintedsky/cloudscape.gd")
const Massif := preload("../../kits/mountains/massif.gd")
const Land := preload("land.gd")
const Ground := preload("terrain.gd")
var SHADERS := World.root().path_join("kits/paintedsky/shaders") + "/"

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
	"flower_blue": ["#4f68b4", 0.0],
	"wall_wood": ["#6b4a33", 0.3], "wall_stone": ["#8d877b", 0.3], "roof": ["#8e8c86", 0.3], "frame": ["#e6dfca", 0.05],
	"window": ["#f0bf52", 0.05], "door": ["#3a2a20", 0.15],
}

const FAR := 1.32  ## scales their distances, to keep their feet off the road
## Massifs round the basin: [bearing°, distance, height, radius, seed, ridges, glacier].
const PEAKS := [
	[14.0, 3400.0, 1150.0, 1500.0, 3, 8, true],
	[-22.0, 3900.0, 800.0, 1300.0, 11, 7, false],
	[46.0, 3600.0, 760.0, 1200.0, 5, 9, false],
	[82.0, 3500.0, 900.0, 1350.0, 8, 7, true],
	[124.0, 3900.0, 640.0, 1250.0, 13, 8, false],
	[165.0, 3600.0, 860.0, 1400.0, 2, 9, false],
	[210.0, 4000.0, 720.0, 1300.0, 17, 7, false],
	[252.0, 3500.0, 940.0, 1350.0, 23, 8, true],
	[292.0, 3800.0, 690.0, 1200.0, 29, 9, false],
	[318.0, 4400.0, 1000.0, 1500.0, 31, 7, false],
]

var _land: Land
var _materials := {}
var _water: ShaderMaterial
var _sky: ShaderMaterial
var _clouds: Array = []  # [node, home]


func make_land(route: Route) -> Landscape:
	_land = Land.new(route)
	return _land


func make_terrain(land: Landscape) -> Terrain:
	return Ground.new(land, self)


func camera_rig() -> Dictionary:
	return {"height": 2.2, "distance": 5.9, "turn": 0.22}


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
	return _materials[key]


func _sky_colours() -> Dictionary:
	return {"sky_top": Color("#3f5f82"), "sky_middle": Color("#5f83a2"), "sky_low": Color("#98b4c2"),
		"sky_horizon": Color("#cdd6cf")}


func sky_material() -> Material:
	_sky = _material("sky", _sky_colours())
	return _sky


func ground_material(_l: Landscape) -> Material:
	return _material(World.root().path_join("worlds/high_pasture/meadow.gdshader"), {"grass_dark": Color("#56682c"), "grass": Color("#83913f"),
		"grass_light": Color("#c4b954"), "straw": Color("#b5a654"), "stone": Color("#87857e"),
		"stone_light": Color("#bdb8a8"), "pink": Color("#b5546b"), "to_sun": _to_sun()})


func road_material(surface: int) -> Material:
	return _material("road", {"surface": surface, "base": Color("#857356"), "worn": Color("#998668"),
		"dark": Color("#5a4a39"), "pale": Color("#c6b48e"), "grass": Color("#68732f"), "grass_light": Color("#b0a648")})


func water_material() -> Material:
	if not _water:
		var params := _sky_colours()
		params.merge({"deep": Color("#1f5563"), "rock": Color("#5b6675"), "snow": Color("#d5dee0"), "glint": Color("#eef2e6")})
		_water = _material(World.root().path_join("worlds/high_pasture/lake.gdshader"), params)
	return _water


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#1d1a10"), "strength": 0.55})
	var colours := {"frame": "#e8e2d0", "black": "#1f1e1c", "shorts": "#23252a", "jersey": "#ad3f2c",
		"stripe": "#f0e6cc", "skin": "#d39a76", "helmet": "#eee6d0", "shoe": "#e8e4d8", "rim": "#b9b6a8"}
	return _material("solid", {"albedo": Color(colours[name]), "strokes": 0.06, "to_sun": _to_sun(),
		"stroke_scale": Vector3(0.12, 0.05, 0.12)})


# --- plants -----------------------------------------------------------------

func mesh(kind: String, variant: int) -> Mesh:
	var kit := MeshKit.new()
	match kind:
		"tuft": Kit.tuft(kit, "grass", 13, 0.3, 0.075, 0.3, 0.7, variant)
		"tuft_long": Kit.tuft(kit, "grass", 12, 0.55, 0.095, 0.28, 0.5, variant)
		"tuft_far": Kit.tuft(kit, "grass", 6, 0.4, 0.2, 0.7, 0.6, variant)
		"white": Kit.flowers(kit, "flower_white", 9, 0.34, 0.075, 6, 0.4, variant)
		"yellow": Kit.flowers(kit, "flower_yellow", 12, 0.3, 0.07, 5, 0.45, variant)
		"blue": Kit.flowers(kit, "flower_blue", 10, 0.27, 0.07, 5, 0.35, variant)
		"pink": Kit.flowers(kit, "flower_pink", 15, 0.4, 0.075, 5, 0.5, variant)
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
	return [_verge.bind(-1.0), _verge.bind(1.0), _meadow, _rocks, _firs]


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
		for i in roundi(11 * p.detail):
			# Most near the edge, thinning outwards.
			var d := 1.75 + pow(rng.randf(), 1.7) * 9.0
			var q := centre + right * d + fwd * rng.randf()
			if not _green(q.x, q.z):
				continue
			var tall := d > 2.6 and _noisy(s + d * 7.0, 2.3) > 0.25
			_put(p, "tuft_long" if tall else "tuft", _ground_at(q.x, q.z), rng.randf_range(0.7, 1.2),
				clampf(0.48 + drift * 0.22 + _noisy(s * 3.0 + d * 11.0, 2.1) * 0.4 + rng.randf_range(-0.12, 0.12), 0, 1), 24, 0.0, 42.0)
		# Flowers in drifts of one kind.
		for i in 5:
			var d := rng.randf_range(1.85, 10.0)
			var q := centre + right * d + fwd * rng.randf()
			if _noisy(s + d * 9.0, 1.7) < -0.15 or not _green(q.x, q.z):
				continue
			var pick := _noisy(s + side * 40.0 + d * 3.0, 0.5)
			var kind := "white" if pick > 0.3 else "yellow" if pick > -0.05 else "blue" if pick > -0.4 else "pink"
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
		for i in roundi(3200 * p.detail):
			var t := rng.randf()
			var across := axis.orthogonal().normalized() * rng.randf_range(-1.0, 1.0) * lerpf(120.0, 14.0, t)
			var q := foot + axis * t + across
			if route_clear(p, q):
				var big := pow(rng.randf(), 4.0) * 2.2 + 0.25
				_put(p, "stone", _ground_at(q.x, q.y), big, rng.randf(), 96, 0.0, 150.0 + big * 160.0)


func route_clear(p: Planting, q: Vector2) -> bool:
	return p.clear_of_road(Vector3(q.x, 0, q.y), 3.0)


## The last firs: in small stands, mostly low down and by the water.
func _firs(p: Planting) -> void:
	var rng := p.rng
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


# --- landmarks ----------------------------------------------------------------

func _hut(rng: RandomNumberGenerator) -> MeshKit:
	var kit := MeshKit.new()
	var w := rng.randf_range(8.0, 11.0)
	var d := 6.5
	kit.box("wall_stone", Vector3(0, 0.4, 0), Vector3(w, 2.0, d), Color.WHITE)
	kit.box("wall_wood", Vector3(0, 2.3, 0), Vector3(w, 1.9, d), Color.WHITE)
	var ex := w * 0.5 + 0.7
	var ez := d * 0.5 + 0.9
	for side: float in [-1.0, 1.0]:
		kit.quad("roof", Vector3(-ex, 5.3, 0), Vector3(ex, 5.3, 0), Vector3(ex, 3.0, side * ez), Vector3(-ex, 3.0, side * ez), Color.WHITE)
	for x: float in [-w * 0.5, w * 0.5]:
		kit.tri("wall_wood", Vector3(x, 3.2, d * 0.5), Vector3(x, 5.2, 0), Vector3(x, 3.2, -d * 0.5), Color.WHITE)
	for x: float in [-w * 0.3, w * 0.3]:
		kit.box("frame", Vector3(x, 2.3, d * 0.5 + 0.03), Vector3(1.1, 0.95, 0.06), Color.WHITE)
		kit.box("window", Vector3(x, 2.3, d * 0.5 + 0.07), Vector3(0.85, 0.7, 0.04), Color.WHITE)
	kit.box("door", Vector3(0, 1.1, d * 0.5 + 0.04), Vector3(1.0, 2.2, 0.08), Color.WHITE)
	kit.box("wall_stone", Vector3(w * 0.3, 5.0, 0), Vector3(0.7, 1.5, 0.7), Color.WHITE)
	return kit


func extras(root: Node3D, p: Planting) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 41
	_paint_clouds(root)
	# A hut on the far shore of each of the larger tarns.
	for i in 3:
		var lake: Array = _land.lakes[i]
		var centre := Vector3(lake[0], 0, lake[1])
		var near := p.route.nearest(lake[0], lake[1], 700.0)
		var away: Vector3 = (centre - p.route.point(near[1])) * Vector3(1, 0, 1)
		var out := away.normalized()
		var at := centre + out * (float(lake[2]) * 0.55) + out.cross(Vector3.UP) * float(lake[3]) * 1.12
		var mi := MeshInstance3D.new()
		mi.mesh = _hut(rng).build(part)
		mi.position = _ground_at(at.x, at.z)
		mi.rotation.y = atan2(-out.x, -out.z) + 0.3
		mi.scale = Vector3.ONE * 1.6
		root.add_child(mi)
	_mountains(root)
	_drifting(root)


func _mountains(root: Node3D) -> void:
	var looks := {"rock": ["#948877", "#565a6e", 0], "snow": ["#948877", "#565a6e", 0], "ice": ["#dbeae8", "#8db8c6", 2],
		"moraine": ["#8d877a", "#64646c", 4], "scree": ["#aaa494", "#77767a", 3]}
	var crag := FastNoiseLite.new()
	crag.seed = 19
	crag.frequency = 1.0 / 340.0
	crag.fractal_type = FastNoiseLite.FRACTAL_RIDGED
	crag.fractal_octaves = 4
	var skyline := PackedFloat32Array()
	skyline.resize(128)
	var eye := Vector3(_land.lakes[1][0], _land.lakes[1][4], _land.lakes[1][1])
	for peak: Array in PEAKS:
		var bearing := deg_to_rad(peak[0])
		var spec := {"pos": Vector3(sin(bearing), 0, -cos(bearing)) * float(peak[1]) * FAR + Vector3(0, -20, 0),
			"height": float(peak[2]) * 1.15, "radius": peak[3], "seed": peak[4], "ridges": peak[5], "snow": 0.4, "fall": 1.05}
		if peak[6]:
			spec.glacier = fposmod(bearing + PI + 0.15, TAU)
			spec.glacier_form = "tongue"
		var mats := {}
		var snow_line: float = -20.0 + float(peak[2]) * 0.7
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
		# Its outline as the tarns see it.
		for k in mi.mesh.get_surface_count():
			var v: PackedVector3Array = mi.mesh.surface_get_arrays(k)[Mesh.ARRAY_VERTEX]
			for i in range(0, v.size() - 2, 3):
				_skyline_edge(skyline, mi.position + v[i] - eye, mi.position + v[i + 1] - eye)
				_skyline_edge(skyline, mi.position + v[i + 1] - eye, mi.position + v[i + 2] - eye)
	water_material().set_shader_parameter("skyline", skyline)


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
		for i in (2 if peak[6] else 1):
			var bearing := deg_to_rad(peak[0] + rng.randf_range(-12.0, 12.0))
			# In front of the summit, on the flank.
			var home := Vector3(sin(bearing), 0, -cos(bearing)) * (float(peak[1]) * FAR - float(peak[3]) * rng.randf_range(0.55, 0.9))
			home.y = float(peak[2]) * rng.randf_range(0.55, 0.95)
			var mi := MeshInstance3D.new()
			mi.mesh = quad
			mi.position = home
			mi.scale = Vector3(rng.randf_range(380, 640), rng.randf_range(100, 190), 1)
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
		"belly": Color("#748698")}, [_sky, water_material()])


## The clouds among the summits pass to and fro, hiding and showing them.
func update(_s: float, _canopy: float) -> void:
	var t := Time.get_ticks_msec() * 0.001
	for c: Array in _clouds:
		var home: Vector3 = c[1]
		var across := Vector3(home.z, 0, -home.x).normalized()
		(c[0] as Node3D).position = home + across * sin(t * 0.011 + c[2]) * 420.0
