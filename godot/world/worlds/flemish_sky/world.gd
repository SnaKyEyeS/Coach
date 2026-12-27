extends World
## Flemish Sky: a dyke lane between pollard willows and a canal, under a sky of
## painted cumulus, with a church tower that stays on the horizon for the whole
## ride. Flat country but for one cobbled rise to a windmill.

const ShaderNoise := preload("../../core/noise.gd")
const Kit := preload("../../kits/paintedsky/kit.gd")
const Cloudscape := preload("../../kits/paintedsky/cloudscape.gd")
const Hour := preload("../../kits/paintedsky/hour.gd")
const Batch := preload("../../kits/paintedsky/batch.gd")
const Section := preload("section.gd")
const Polder := preload("polder.gd")
const Structures := preload("structures.gd")
var SHADERS := World.root().path_join("kits/paintedsky/shaders") + "/"

const PANEL_COLOUR := "#1b2733"  ## the app's panels over this world (world.json)
const PICTURE_AT := 6100.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Damse Vaart, Damme", "lat": 51.272, "lon": 3.304}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["Willows", 230], ["Lock", 1620], ["Village", 6500], ["Wood", 7600], ["Mill", 11280]]
const SUN_AZIMUTH := 252.0
const SUN_ELEVATION := 36.0

const RAMPS := {
	"grass": ["#283116", "#55602a", "#98933a", "#dcc05c"],
	"willow": ["#36431f", "#62722f", "#94a04a", "#cfca80"],
	"poplar": ["#27361d", "#46592a", "#6f8036", "#b3b354"],
	"crown": ["#26371f", "#405429", "#647534", "#98a047"],
	"reed": ["#42451f", "#73732f", "#a99640", "#ddc372"],
}
const SWAY := {"grass": 0.14, "willow": 0.22, "poplar": 0.2, "crown": 0.1, "reed": 0.2}

## Name -> [colour, stroke strength, how much cloud shadows touch it].
const SOLIDS := {
	"bark": ["#4a3a2b", 0.3], "bark_dark": ["#2b2119", 0.15], "bark_light": ["#8a7150", 0.15], "twig": ["#43352a", 0.1],
	"crown_core": ["#405429", 0.3], "reedhead": ["#5e3b26", 0.2],
	"flower_white": ["#f4efdc", 0.0], "flower_red": ["#c2452f", 0.0], "flower_yellow": ["#ecc542", 0.0], "flower_orange": ["#e5801f", 0.0], "roof_line": ["#6e3126", 0.1], "plinth": ["#2e2a28", 0.15], "pave": ["#9c6a52", 0.3], "hedge": ["#3d5024", 0.5], "flag": ["#e8c22e", 0.05], "wall_ochre": ["#c9a066", 0.15], "wall_dark": ["#7d4638", 0.2],
	"wall_white": ["#e9e2cc", 0.1], "wall_brick": ["#a4604a", 0.22], "roof_red": ["#ab4b34", 0.25], "roof_dark": ["#5a4038", 0.25],
	"window": ["#35474f", 0.05], "frame": ["#ece7d5", 0.05], "door": ["#2f4640", 0.15], "shutter": ["#3f6450", 0.1],
	"timber": ["#7b6247", 0.3], "timber_dark": ["#453428", 0.25], "sail_wood": ["#8d7354", 0.2], "weathered": ["#8d8573", 0.35], "canvas": ["#ddd3b6", 0.15],
	"hull": ["#2c3438", 0.15], "hull_red": ["#a8402f", 0.1], "deck": ["#6f5a46", 0.2], "hatch": ["#8a8d7c", 0.2],
	"cow_white": ["#e8e2d0", 0.08], "cow_black": ["#2b2723", 0.08], "cow_brown": ["#9a4f2c", 0.12], "cow_udder": ["#d9a293", 0.05],
	"hay": ["#c9a952", 0.35], "hay_end": ["#dcc06a", 0.4],
}

## How far larger than life the mill is drawn at most: more, and the sails
## would be seen sweeping over the road beside it.
const MILL_LARGEST := 2.5

var section: Section

var _materials := {}
var _painted: Array = []  # every painted material, for the hour
var _water: ShaderMaterial
var _sky: ShaderMaterial
var _ditch: ShaderMaterial
var _church: Node3D
var _church_mats: Array[ShaderMaterial] = []
var _sails: Node3D
var _mill: Node3D
var _tower: Node3D
var _props: Batch
var _trees := {}  # variant -> Array[Transform3D]
var _barges: Array = []  # [node, home s, offset right]
var _route: Route


func land_rules() -> Dictionary:
	var rules := super()
	# The polder is built here (polder.gd); core's relief is not wanted.
	rules.merge({"own_relief": true, "relief": 0.0, "rise": 0.0, "valley_slope": 0.0, "bank": 0.0}, true)
	return rules


## The flat sheet to the horizon goes where the eye goes (polder.gd).
func map_floor() -> float:
	return -0.06


func make_terrain(land: Landscape) -> Terrain:
	_route = land.route
	section = Section.new(_route)
	var t: Terrain = Polder.new(land, self)
	t.section = section
	return t


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#fff0cc")},
		"fog": {"colour": Color("#aebfc2"), "begin": 90.0, "end": 4200.0, "curve": 0.7, "max": 0.62, "scatter": 0.0},
		"glow": 0.0,
	}


## A low eye over flat land, which puts the horizon at the foot of the tiles'
## clear band and gives the sky the upper half.
func camera_rig() -> Dictionary:
	return {"height": 1.8, "distance": 5.7, "turn": 0.22}


func clock_keys() -> Array:
	return Hour.keys(SUN_AZIMUTH, SUN_ELEVATION, Color("#aebfc2"))


func apply_clock(state: Dictionary) -> void:
	Hour.apply(_painted + _church_mats, state)


func _to_sun() -> Vector3:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


# --- materials -------------------------------------------------------------

func _material(shader: String, params: Dictionary) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	for k in params:
		m.set_shader_parameter(k, params[k])
	_painted.append(m)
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
		if (name.begins_with("wall_") and name != "wall_white") or name == "pave":
			# Brick-sized strokes, not long boards.
			m.set_shader_parameter("courses", 0.11)
			m.set_shader_parameter("strokes", 0.07)
			m.set_shader_parameter("stroke_scale", Vector3(0.3, 0.25, 0.3))
		elif name == "wall_white":
			# Limewash over brick: the courses barely show.
			m.set_shader_parameter("courses", 0.11)
			m.set_shader_parameter("strokes", 0.04)
			m.set_shader_parameter("stroke_scale", Vector3(0.6, 0.5, 0.6))
		elif name.begins_with("roof_"):
			m.set_shader_parameter("courses", 0.11)
		if name == "cow_brown":
			m.set_shader_parameter("patch_colour", Color("#ddd5c0"))
			m.set_shader_parameter("patches", 0.45)
		elif name == "cow_white":
			m.set_shader_parameter("patch_colour", Color("#2e2a26"))
			m.set_shader_parameter("patches", 0.5)
		if name.begins_with("flower"):
			m.set_shader_parameter("shade", Color(0.92, 0.92, 0.95))
	_materials[name] = m
	return m


func _sky_colours() -> Dictionary:
	return {"sky_top": Color("#4c6a86"), "sky_middle": Color("#7896ab"), "sky_low": Color("#b3c5c6"),
		"sky_horizon": Color("#dbdccb")}


## One sky, asked for by core and by extras (which paints the clouds into it),
## in either order.
func sky_material() -> Material:
	if not _sky:
		_sky = _material("sky", _sky_colours())
	return _sky


func _field_colours() -> Dictionary:
	return {"crop_0": Color("#63702f"), "crop_1": Color("#8a8a38"), "crop_2": Color("#ab9140"), "crop_3": Color("#c99f46"),
		"crop_4": Color("#6f7c37"), "crop_5": Color("#ddb95c"), "fleck": Color("#d9ca7c"), "field_edge": Color("#4b5a2a"),
		"ditch": Color("#8ea6a8")}


func far_material() -> Material:
	var m := _material("land", _field_colours())
	# The ground is drawn after what stands on it, the far plane after that,
	# so that hidden ground is not shaded.
	m.render_priority = 2
	return m


## The parcels of kits/paintedsky/shaders/fields.gdshaderinc: keep the two
## alike.
func map_parcel(_land: Landscape, x: float, z: float) -> int:
	var p := Vector2(0.995 * x - 0.1 * z, 0.1 * x + 0.995 * z)
	var quarter := (p / Vector2(360.0, 460.0)).floor()
	if ShaderNoise.hash21(quarter + Vector2.ONE * 5.0) > 0.58:
		p = Vector2(p.y, p.x) + Vector2(31.0, 57.0)
	var deep := p.y / 31.0 + (ShaderNoise.vnoise(Vector2(p.y / 75.0, 1.5)) - 0.5) * 1.3 \
		+ (ShaderNoise.vnoise(p / 90.0) - 0.5) * 0.06
	var row := floorf(deep)
	var along := p.x / lerpf(90.0, 210.0, ShaderNoise.hash21(Vector2(row, 7.0))) + ShaderNoise.hash21(Vector2(row, 2.0)) * 9.0
	# Parcels also end where a quarter does.
	return hash([quarter, int(row), floori(along)])


func ground_material(_land: Landscape) -> Material:
	if not _materials.has("bank"):
		var params := _field_colours()
		params.merge({"grass_dark": Color("#465222"), "grass": Color("#6f7a33"), "grass_light": Color("#bcab4e"),
			"mud": Color("#4d4230")})
		_materials.bank = _material("bank", params)
		_materials.bank.render_priority = 1
	return _materials.bank


func road_material(surface: int) -> Material:
	var c: Array = [
		["#99907c", "#aca28c", "#706857", "#cabf9f"],
		["#86704f", "#9a845f", "#5c4a36", "#cbb183"],
		["#857a68", "#9d8d72", "#46392c", "#c3b390"]][surface]
	return _material("road", {"surface": surface, "base": Color(c[0]), "worn": Color(c[1]), "dark": Color(c[2]),
		"pale": Color(c[3]), "grass": Color("#6a7230"), "grass_light": Color("#b5a44a")})


func water_material() -> Material:
	if not _water:
		var params := _sky_colours()
		params.merge({"deep": Color("#46606a"), "reflection": Color("#46532e"), "glint": Color("#f3ead2")})
		_water = _material("water", params)
	return _water


## Ditches: the same water, choked and dull with weed.
func ditch_material() -> Material:
	if not _ditch:
		var params := _sky_colours()
		params.merge({"deep": Color("#3f5230"), "reflection": Color("#333d1e"), "glint": Color("#cfd6b8"), "weed": 1.0})
		_ditch = _material("water", params)
	return _ditch


func horizon_material(colour: Color, dark: Color, layer: int, fill: float) -> ShaderMaterial:
	var mist := Color("#c3cec9")
	var haze: float = [0.12, 0.3, 0.42][layer]
	return _material("horizon", {"colour": colour.lerp(mist, haze), "colour_dark": dark.lerp(mist, haze),
		"mist": mist, "seed": layer * 3.7, "fill": fill})


## The lead car of a race's start: a long saloon.
func lead_car_style() -> Dictionary:
	return {"kind": "saloon", "paint": Color("#2d4a6e"), "roof": Color("#e8e2d0")}


## A race's gantries: white-painted steel, as the bridges of the polder.
func gantry_style() -> Dictionary:
	return {"form": "steel", "linear": true,
		"post": Color("#ebe5d3"), "beam": Color("#ebe5d3"), "board": Color("#2b2e36"),
		"dark": Color("#23252a"), "light": Color("#f0e6cc"), "letters": Color("#f0e6cc"), "red": Color("#e0362a")}

func gantry_material() -> Material:
	return _material("solid", {"albedo": Color.WHITE, "strokes": 0.1, "to_sun": _to_sun()})


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#1d1a10"), "strength": 0.55})
	var colours := {"frame": "#e8e2d0", "black": "#1f1e1c", "shorts": "#23252a", "jersey": RiderLooks.OWN_IN.flemish_sky,
		"stripe": "#f0e6cc", "skin": "#d39a76", "helmet": "#eee6d0", "shoe": "#e8e4d8", "rim": "#b9b6a8"}
	return _material("solid", {"albedo": Color(colours[name]), "strokes": 0.06, "to_sun": _to_sun(),
		"stroke_scale": Vector3(0.12, 0.05, 0.12)})


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"tuft":
			kit = MeshKit.new()
			Kit.tuft(kit, "grass", 42, 0.42, 0.058, 0.48, 0.65, variant)
		"tuft_long":
			kit = MeshKit.new()
			Kit.tuft(kit, "grass", 36, 0.74, 0.076, 0.46, 0.5, variant)
		"tuft_short":
			kit = MeshKit.new()
			Kit.tuft(kit, "grass", 36, 0.2, 0.034, 0.4, 0.8, variant)
		"tuft_mid":
			kit = MeshKit.new()
			Kit.tuft(kit, "grass", 22, 0.5, 0.16, 0.6, 0.6, variant)
		"tuft_far":
			kit = MeshKit.new()
			Kit.tuft(kit, "grass", 7, 0.55, 0.22, 0.7, 0.55, variant)
		"flower_white":
			kit = MeshKit.new()
			Kit.flowers(kit, "flower_white", 13, 0.82, 0.055, 7, 0.4, variant)
		"flower_red":
			kit = MeshKit.new()
			Kit.flowers(kit, "flower_red", 9, 0.62, 0.055, 5, 0.52, variant)
		"flower_orange":
			kit = MeshKit.new()
			Kit.flowers(kit, "flower_orange", 13, 0.55, 0.05, 6, 0.52, variant)
		"flower_yellow":
			kit = MeshKit.new()
			Kit.flowers(kit, "flower_yellow", 16, 0.45, 0.036, 6, 0.52, variant)
		"reeds": kit = Kit.reeds(34, 1.35, 0.05, variant)
		"reeds_far": kit = Kit.reeds(11, 1.35, 0.14, variant)
		"willow0", "willow1", "willow2": kit = Kit.willow(int(kind.right(1)), variant)
		"poplar0", "poplar1", "poplar2": kit = Kit.poplar(int(kind.right(1)), variant)
		"tree0": kit = Kit.crown(0, variant)
		"tree1": kit = Kit.crown(1, variant)
		"tree2": kit = Kit.crown(2, variant)
		"bush": kit = Kit.crown(0, variant, 1.3, 0.0)
		"cow": kit = Structures.cow(variant, 0)
		"cow_stand": kit = Structures.cow(variant, 1)
		"cow_lie": kit = Structures.cow(variant, 2)
		"sheep": kit = Structures.sheep(variant)
		"bale": kit = Structures.bale()
		"fence": kit = Structures.fence()
	return kit.build(planted)


# --- scatter ----------------------------------------------------------------

func plant_jobs() -> Array[Callable]:
	return [_verge.bind(-1.0), _verge.bind(1.0), _waterside, _willows, _poplars, _fields]


func plant(p: Planting) -> void:
	for job in plant_jobs():
		job.call(p)


func _put(p: Planting, kind: String, at: Vector3, size: float, tone: float, cell: int, begin: float, end: float, yaw := -10.0) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU if yaw < -9.0 else yaw), cell, begin, end,
		Color(tone, p.rng.randf(), 0, 0))


func _noisy(s: float, k: float) -> float:
	return sin(s * 0.071 * k) * 0.5 + sin(s * 0.023 * k + k) * 0.5


## Grass and flowers from the edge of the road down the dyke.
func _verge(p: Planting, side: float) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		if section.to_bridge(s) < 7.0:
			s += 1.0
			continue
		var kind := p.route.scenery(s)
		var wet := section.canal_side(s) == side
		var reach: float = section.canal(s).x - 0.5 if wet else minf(section.foot(s), 9.0)
		var village := kind == "village"
		var drift := _noisy(s, 1.0 + side * 0.3)
		if village:
			for i in 2:
				_put(p, "tuft_short", section.at(s + rng.randf(), side, rng.randf_range(1.75, 1.95)), rng.randf_range(0.5, 0.8), 0.55, 24, 0.0, 42.0)
			s += 1.0
			continue
		for i in roundi(1.3 * p.detail + rng.randf() - 0.5):
			_put(p, "tuft_short", section.at(s + rng.randf(), side, rng.randf_range(1.78, 2.1)), rng.randf_range(0.6, 1.1),
				rng.randf_range(0.35, 0.8), 24, 0.0, 30.0)
		for i in roundi(clampf(reach, 7.0, 16.0) * 0.32 * p.detail):
			var d := rng.randf_range(2.1, maxf(reach, 2.4))
			var at := section.at(s + rng.randf(), side, d)
			var tall := d > 2.7 and _noisy(s + d * 7.0, 2.3) > -0.05 and not village
			var size := rng.randf_range(0.7, 1.15) * (0.6 if village else 1.0)
			var tone := clampf(0.46 + drift * 0.2 + _noisy(s * 3.0 + d * 11.0, 2.1) * 0.45 + rng.randf_range(-0.12, 0.12), 0, 1)
			_put(p, "tuft_long" if tall else "tuft", at, size, tone, 24, 0.0, 25.0)
			if rng.randf() < 0.3:
				_put(p, "tuft_mid", at, size * (1.35 if tall else 1.0), tone, 48, 25.0, 55.0)
		if int(s) % 3 == 0:
			for i in 2:
				_put(p, "tuft_far", section.at(s + rng.randf() * 3.0, side, rng.randf_range(2.0, maxf(reach, 2.6))),
					rng.randf_range(0.8, 1.2), 0.5 + drift * 0.25, 48, 60.0, 170.0)
		for i in 2:
			if rng.randf() > (0.5 if drift > -0.2 else 0.17) * p.detail:
				continue
			var pick := _noisy(s + side * 37.0, 0.37)
			var flower := "flower_white" if pick > 0.35 else "flower_red" if pick > 0.0 else "flower_orange" if pick > -0.35 else "flower_yellow"
			_put(p, flower, section.at(s, side, rng.randf_range(1.85, maxf(minf(reach, 4.2), 2.2))), rng.randf_range(0.7, 1.15), 0.5, 32, 0.0, 65.0)
		# Coarse growth on the landward side of the ditch.
		if not wet and section.has_ditch(s):
			for i in roundi(p.detail):
				_put(p, "tuft_long", section.at(s + rng.randf(), side, section.foot(s) + rng.randf_range(3.4, 5.0)),
					rng.randf_range(0.7, 1.0), rng.randf_range(0.3, 0.7), 32, 0.0, 70.0)
		s += 1.0


## Reeds along the canal banks and the ditches.
func _waterside(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		var kind := p.route.scenery(s)
		if section.to_bridge(s) < 8.0:
			s += 1.6
			continue
		var c := section.canal(s)
		var water_side := section.canal_side(s)
		var wild := 1.0 if kind == "marsh" else 0.0
		for bank: float in [c.x + 0.15, c.x + c.y - 0.15]:
			var far := bank > c.x + 1.0
			var here := _noisy(s + (40.0 if far else 0.0), 1.7)
			if here + wild * 0.9 > (0.1 if far else 0.45) and kind != "village":
				var at := section.at(s + rng.randf(), water_side, bank + rng.randf_range(-0.2, 0.35) * (1.0 if not far else -1.0))
				at.y = 0.3
				var size := rng.randf_range(0.65, 1.05) * (1.0 if far or wild > 0.0 else 0.75)
				var yaw := rng.randf() * TAU
				_put(p, "reeds", at, size, rng.randf_range(0.3, 0.8), 32, 0.0, 70.0, yaw)
				_put(p, "reeds_far", at, size, 0.55, 48, 70.0, 380.0, yaw)
		# Beds of reed standing in the marsh.
		if wild > 0.0:
			for i in 3:
				var at := section.at(s + rng.randf() * 2.0, water_side, rng.randf_range(c.x + 1.0, c.x + c.y - 1.0))
				var clump := sin(at.x * 0.09) + sin(at.z * 0.073)
				if clump > 0.55:
					at.y = 0.35
					var yaw := rng.randf() * TAU
					_put(p, "reeds", at, rng.randf_range(0.7, 1.2), rng.randf_range(0.4, 0.9), 32, 0.0, 70.0, yaw)
					_put(p, "reeds_far", at, 1.0, 0.6, 64, 70.0, 420.0, yaw)
		if section.has_ditch(s) and _noisy(s, 2.9) > 0.35:
			var at := section.at(s + rng.randf(), -water_side, section.foot(s) + rng.randf_range(1.2, 1.7))
			_put(p, "reeds", at, rng.randf_range(0.4, 0.65), rng.randf_range(0.3, 0.7), 32, 0.0, 70.0)
		s += rng.randf_range(0.7, 2.7)
	for bridge: float in p.route.data.bridges:
		var centre := p.route.point(bridge)
		var right := p.route.right(bridge) * section.canal_side(bridge - 8.0)
		var fwd := p.route.forward(bridge)
		var x := -120.0
		while x < -5.0:
			for side: float in [-1.0, 1.0]:
				if rng.randf() < 0.6:
					var at := centre + right * x + fwd * side * rng.randf_range(4.6, 5.3)
					at.y = 0.4
					_put(p, "reeds", at, rng.randf_range(0.5, 0.9), rng.randf_range(0.3, 0.8), 32, 0.0, 90.0)
					_put(p, "reeds_far", at, 0.8, 0.5, 48, 90.0, 300.0)
			x += 1.4


func _willow(p: Planting, at: Vector3, size: float, tone: float) -> void:
	var yaw := p.rng.randf() * TAU
	var variant_tone := clampf(tone, 0.0, 1.0)
	_put(p, "willow0", at, size, variant_tone, 24, 0.0, 48.0, yaw)
	_put(p, "willow1", at, size, variant_tone, 48, 48.0, 190.0, yaw)
	_put(p, "willow2", at, size, variant_tone, 96, 190.0, 1100.0, yaw)


## The pollards: a row beside the road where the land is willow country, and
## lines of them along far ditches.
func _willows(p: Planting) -> void:
	var rng := p.rng
	# kind -> [spacing, share standing]
	var rows := {"canal": [9.5, 0.93], "polder": [13.0, 0.6], "lock": [14.0, 0.5], "farm": [11.0, 0.55], "marsh": [22.0, 0.4],
		"meadow": [8.0, 0.85], "wood": [7.0, 0.5]}
	var s := 22.0
	while s < p.route.length:
		var kind := p.route.scenery(s)
		var row: Array = rows.get(kind, [20.0, 0.0])
		if rng.randf() < row[1] and section.to_bridge(s) > 12.0:
			var d := rng.randf_range(4.7, 5.4)
			_willow(p, section.at(s, -section.canal_side(s), d), rng.randf_range(0.85, 1.12), rng.randf_range(0.25, 0.8))
		# The canal's other bank now and then.
		if (kind == "canal" or kind == "marsh") and _noisy(s, 0.9) > 0.1:
			var c := section.canal(s)
			_willow(p, section.at(s + rng.randf_range(-3, 3), section.canal_side(s), c.x + c.y + 1.8), rng.randf_range(0.75, 1.0), rng.randf_range(0.3, 0.7))
		s += row[0] * rng.randf_range(0.85, 1.15)
	# Ditch lines across the polder.
	var k := 0.0
	while k < p.route.length:
		var side := -1.0 if rng.randf() < 0.65 else 1.0
		var from := 38.0 if side != section.canal_side(k) else section.canal(k).x + section.canal(k).y + 14.0
		var origin := p.route.point(k) + p.route.right(k) * side * (from + rng.randf_range(0.0, 130.0))
		var dir := (p.route.right(k) * side + p.route.forward(k) * rng.randf_range(-0.15, 0.15)).normalized()
		for i in rng.randi_range(4, 11):
			var at := origin + dir * i * rng.randf_range(6.5, 7.5)
			at.y = 0.0
			if p.clear_of_road(at, 24.0) and not section.in_canal(at.x, at.z, 3.0):
				_willow(p, at, rng.randf_range(0.8, 1.05), rng.randf_range(0.2, 0.7))
		k += rng.randf_range(90.0, 210.0)


func _poplar(p: Planting, at: Vector3, size: float, tone: float) -> void:
	var yaw := p.rng.randf() * TAU
	_put(p, "poplar0", at, size, tone, 32, 0.0, 75.0, yaw)
	_put(p, "poplar1", at, size, tone, 48, 75.0, 260.0, yaw)
	_put(p, "poplar2", at, size, tone, 128, 260.0, 2200.0, yaw)


func _poplars(p: Planting) -> void:
	var rng := p.rng
	# The lone rows between road and canal, the avenue, rows on far banks.
	var s := 33.0
	while s < p.route.length:
		var kind := p.route.scenery(s)
		var step := 15.0
		if kind == "avenue":
			step = 8.5
			for side: float in [-1.0, 1.0]:
				_poplar(p, section.at(s, side, 4.6), rng.randf_range(0.95, 1.1), rng.randf_range(0.35, 0.7))
		elif kind == "canal" and fposmod(s - 228.0, 620.0) < 250.0:
			step = 13.0
			_poplar(p, section.at(s, section.canal_side(s), 4.5), rng.randf_range(0.8, 1.05), rng.randf_range(0.35, 0.75))
		elif kind == "lock" or (kind == "polder" and fposmod(s, 500.0) < 220.0):
			var c := section.canal(s)
			_poplar(p, section.at(s, section.canal_side(s), c.x + c.y + 2.2), rng.randf_range(0.85, 1.1), rng.randf_range(0.3, 0.7))
			step = 9.0
		elif kind == "meadow" and fposmod(s, 420.0) < 200.0:
			# A row on the landward side, then none: the picture leans left.
			step = 10.0
			_poplar(p, section.at(s, -section.canal_side(s), 5.0), rng.randf_range(0.85, 1.05), rng.randf_range(0.35, 0.7))
		elif kind == "polder" and fposmod(s, 900.0) > 620.0:
			step = 11.0
			_poplar(p, section.at(s, -section.canal_side(s), 4.8), rng.randf_range(0.8, 1.05), rng.randf_range(0.3, 0.7))
		s += step * rng.randf_range(0.92, 1.08)
	# Distant rows along other canals and roads.
	var k := 100.0
	while k < p.route.length + 600.0:
		var at_s := fposmod(k, p.route.length)
		var side := -1.0 if rng.randf() < 0.5 else 1.0
		var origin := p.route.point(at_s) + p.route.right(at_s) * side * rng.randf_range(190.0, 520.0)
		var dir := (p.route.forward(at_s) * rng.randf_range(-1.0, 1.0) + p.route.right(at_s) * rng.randf_range(-1.0, 1.0)).normalized()
		for i in rng.randi_range(8, 26):
			var at := origin + dir * i * 9.0
			at.y = 0.0
			if p.clear_of_road(at, 90.0):
				_put(p, "poplar2", at, rng.randf_range(0.9, 1.15), rng.randf_range(0.3, 0.6), 192, 0.0, 2200.0)
		k += rng.randf_range(160.0, 320.0)


func _tree(p: Planting, at: Vector3, size: float, tone: float) -> void:
	var yaw := p.rng.randf() * TAU
	_put(p, "tree0", at, size, tone, 32, 0.0, 70.0, yaw)
	_put(p, "tree1", at, size, tone, 64, 70.0, 280.0, yaw)
	_put(p, "tree2", at, size, tone, 192, 280.0, 2400.0, yaw)


static func _span(route: Route, kind: String) -> Vector2:
	for e: Dictionary in route.data.scenery:
		if e.kind == kind:
			return Vector2(e.from, minf(e.to, route.length))
	return Vector2.ZERO


## Cattle, hay, fences, copses, hedges and orchards.
func _fields(p: Planting) -> void:
	var rng := p.rng
	# Herds, well out on the meadows: [s, side of the road, metres, head].
	var rise := _span(p.route, "mill")
	var wood := _span(p.route, "wood")
	for herd: Array in [[220.0, -1.0, 55.0, 6], [900.0, -1.0, 48.0, 9], [1200.0, -1.0, 80.0, 7], [2150.0, -1.0, 75.0, 8],
			[3300.0, 1.0, 60.0, 8], [4700.0, -1.0, 46.0, 9], [5800.0, 1.0, 55.0, 6], [wood.y + 300.0, -1.0, 50.0, 9],
			[rise.y + 500.0, 1.0, 60.0, 7], [p.route.length - 1100.0, -1.0, 55.0, 8]]:
		for i in herd[3]:
			var s: float = herd[0] + rng.randf_range(-22, 22)
			var d: float = herd[2] + rng.randf_range(-9, 14)
			var at := section.at(s, herd[1], d)
			if section.in_canal(at.x, at.z, 2.0) or not p.clear_of_road(at, 30.0):
				continue
			_put(p, ["cow", "cow", "cow", "cow_stand", "cow_lie"][i % 5], at, rng.randf_range(0.92, 1.08), 0.5, 48, 0.0, 700.0)
	# Round bales on the cut fields.
	for field: Array in [[560.0, 26.0, 40], [1560.0, 34.0, 25], [4850.0, 22.0, 35], [wood.y + 700.0, 30.0, 45]]:
		for i in field[2]:
			var s: float = field[0] + rng.randf_range(-90, 90)
			var at := section.at(s, -section.canal_side(s), field[1] + rng.randf_range(0, 45))
			_put(p, "bale", at, rng.randf_range(0.9, 1.1), 0.5, 48, 0.0, 600.0)
	# Pasture rails here and there, never for long.
	for run: Array in [[860.0, 940.0], [2100.0, 2180.0], [4400.0, 4480.0], [wood.y + 200.0, wood.y + 280.0]]:
		var s: float = run[0]
		while s < run[1]:
			var side := -section.canal_side(s)
			var a := section.at(s, side, section.foot(s) + 5.0)
			var b := section.at(s + 3.0, side, section.foot(s + 3.0) + 5.0)
			p.put("fence", Transform3D(Basis(Vector3.UP, atan2(-(b.z - a.z), b.x - a.x)), a.lerp(b, 0.5)), 48, 0.0, 260.0)
			s += 3.0
	# Sheep on the mill rise, and a short rail at its foot; pollards do the rest.
	for i in 26:
		var s := rng.randf_range(rise.x + 200.0, rise.y - 150.0)
		var side := -1.0 if rng.randf() < 0.35 else 1.0
		_put(p, "sheep", section.at(s, side, rng.randf_range(6.0, 17.0)), rng.randf_range(0.85, 1.1), 0.5, 48, 0.0, 420.0)
	for side: float in [-1.0, 1.0]:
		var s := rise.x + 200.0
		while s < rise.y - 200.0:
			if fposmod(s - rise.x + side * 60.0, 240.0) < 90.0:
				var a := section.at(s, side, 3.4)
				var b := section.at(s + 3.0, side, 3.4)
				p.put("fence", Transform3D(Basis.looking_at(b - a, Vector3.UP) * Basis(Vector3.UP, PI / 2), a.lerp(b, 0.5)), 48, 0.0, 200.0)
			elif fposmod(s - rise.x, 9.0) < 3.0 and side < 0.0:
				_willow(p, section.at(s, side, 4.6), rng.randf_range(0.7, 0.9), rng.randf_range(0.3, 0.7))
			s += 3.0
	# The wooded dyke: trees close on both sides, opening now and then.
	var w := wood.x
	while w < wood.y:
		for side: float in [-1.0, 1.0]:
			if side == section.canal_side(w):
				if rng.randf() < 0.3:
					_put(p, "bush", section.at(w, side, rng.randf_range(3.6, 5.0)), rng.randf_range(0.5, 0.9), rng.randf_range(0.3, 0.6), 48, 0.0, 400.0)
				continue
			if sin(w * 0.017) < 0.75:
				_tree(p, section.at(w + rng.randf_range(-2, 2), side, rng.randf_range(7.0, 9.0)), rng.randf_range(1.1, 1.6), rng.randf_range(0.2, 0.6))
				_tree(p, section.at(w + rng.randf_range(-3, 3), side, rng.randf_range(10.0, 22.0)), rng.randf_range(0.9, 1.7), rng.randf_range(0.15, 0.55))
				_put(p, "bush", section.at(w + 3.0, side, rng.randf_range(3.6, 8.0)), rng.randf_range(0.5, 1.0), rng.randf_range(0.3, 0.6), 48, 0.0, 400.0)
		w += 6.5
	# Farm orchards.
	for place: Dictionary in p.route.data.places:
		if place.kind != "farm":
			continue
		var centre := section.at(place.s, place.side, place.d)
		for i in 14:
			var a := rng.randf() * TAU
			var at := centre + Vector3(cos(a), 0, sin(a)) * rng.randf_range(19.0, 34.0)
			at.y = 0.0
			if p.clear_of_road(at, 8.0) and not section.in_canal(at.x, at.z, 3.0):
				_tree(p, at, rng.randf_range(0.7, 1.35), rng.randf_range(0.2, 0.7))
	# Copses and hedge lines out to the horizon.
	var k := 0.0
	while k < p.route.length + 800.0:
		var s := fposmod(k, p.route.length)
		for side: float in [-1.0, 1.0]:
			var near := rng.randf_range(90.0, 800.0)
			var origin := p.route.point(s) + p.route.right(s) * side * near
			var long := rng.randf_range(30.0, 110.0)
			for i in rng.randi_range(5, 16):
				var at := origin + Vector3(rng.randf_range(-long, long), 0, rng.randf_range(-11, 11))
				at.y = 0.0
				if p.clear_of_road(at, 70.0):
					_tree(p, at, rng.randf_range(0.8, 1.7), rng.randf_range(0.15, 0.6))
		k += 70.0
	# Village gardens: trees behind the houses.
	var village := _span(p.route, "village")
	var g := village.x - 20.0
	while g < village.y + 20.0:
		for side: float in [-1.0, 1.0]:
			if rng.randf() < 0.75:
				_tree(p, section.at(g, side, rng.randf_range(15.0, 24.0)), rng.randf_range(0.8, 1.45), rng.randf_range(0.25, 0.7))
		g += 8.0
	# A few lone trees and bushes near enough to pass.
	var s := 150.0
	while s < p.route.length:
		var kind := p.route.scenery(s)
		if kind == "mill" or kind == "farm":
			var side := -1.0 if kind != "mill" or rng.randf() < 0.6 else 1.0
			_put(p, "bush", section.at(s, side, rng.randf_range(3.6, 9.0)), rng.randf_range(0.5, 1.0), rng.randf_range(0.3, 0.7), 48, 0.0, 400.0)
		s += rng.randf_range(14.0, 40.0)


# --- landmarks ----------------------------------------------------------------

## A built thing that moves or grows as the ride goes: a node of its own.
func _add(root: Node3D, kit: MeshKit, at: Vector3, yaw: float) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	mi.mesh = _props.single(kit)
	mi.position = at
	mi.rotation.y = yaw
	root.add_child(mi)
	return mi


## A built thing that stands still, drawn together with its neighbours.
func _build(kit: MeshKit, at: Vector3, yaw: float) -> void:
	_props.add(kit, Transform3D(Basis(Vector3.UP, yaw), at))


## A single tree among the buildings; they are all drawn at the end.
func _plant_tree(variant: int, at: Vector3, size: float) -> void:
	if not _trees.has(variant):
		_trees[variant] = [] as Array[Transform3D]
	_trees[variant].append(Transform3D(Basis.from_scale(Vector3.ONE * size), at))


## Yaw that turns a model's +z to face `dir`.
func _facing(dir: Vector3) -> float:
	return atan2(dir.x, dir.z)


func extras(root: Node3D, p: Planting) -> void:
	_route = p.route
	var rng := RandomNumberGenerator.new()
	rng.seed = 77
	_paint_clouds(root)
	_props = Batch.new(part, _material("prop", {"to_sun": _to_sun()}), 360.0)
	_trees.clear()
	for place: Dictionary in p.route.data.places:
		var at := section.at(place.s, place.side, place.d)
		var to_road: Vector3 = -p.route.right(place.s) * float(place.side)
		match place.kind:
			"farm":
				_build(Structures.farm(rng), at, _facing(to_road) + rng.randf_range(-0.3, 0.3))
			"lockhouse":
				_build(Structures.lockhouse(), at, _facing(to_road))
			"mill":
				var mill := _add(root, Structures.mill(), at, 0.0)
				# The sails face the climb, turned a little from the road: the hub
				# then stands off it, and the sails never reach it
				# (tools/check_movers.gd).
				mill.rotation.y = _facing(-p.route.forward(place.s - 250.0) - to_road * 0.45)
				_mill = mill
				_sails = Node3D.new()
				_sails.position = Vector3(0, 8.6, 3.2)
				# They turn about this axis of theirs (tools/check_movers.gd).
				_sails.set_meta("turns", Vector3.BACK)
				mill.add_child(_sails)
				_add(_sails, Structures.sails(), Vector3.ZERO, 0.0)
	# The village street along the last stretch, houses all but touching.
	for side: float in [-1.0, 1.0]:
		var village := _span(p.route, "village")
		var s := village.x + 90.0 + (4.0 if side > 0.0 else 0.0)
		while s < village.y - 60.0:
			var w := rng.randf_range(4.6, 8.6)
			var back := rng.randf_range(5.6, 9.2)
			var mid := s + w * 0.5
			var yaw := _facing(-p.route.right(mid) * side)
			var at := section.at(mid, side, back)
			_build(Structures.house(rng, w), at, yaw)
			_build(Structures.front(rng, w + 0.4, back - 1.75), at, yaw)
			var gap := rng.randf_range(0.15, 0.5)
			if rng.randf() < 0.2:
				# A side lane: a garden wall with a tree leaning over it.
				gap = rng.randf_range(5.0, 8.0)
				var here := s + w + gap * 0.5
				var back_yaw := _facing(-p.route.right(here) * side)
				_build(Structures.garden_wall(gap), section.at(here, side, 6.4), back_yaw)
				var variant := rng.randi() % 3
				var spot := section.at(here, side, rng.randf_range(9.0, 11.0))
				_plant_tree(variant, spot, rng.randf_range(0.6, 0.85))
			s += w + gap
	for s: float in p.route.data.bridges:
		var at := p.route.point(s)
		_build(Structures.drawbridge(at.y), at, _facing(-p.route.forward(s)))
	var locks: Array = p.route.data.locks
	var mid: float = (locks[0] + locks[1]) * 0.5
	var c := section.canal(mid)
	var start := p.route.point(mid) + p.route.right(mid) * section.canal_side(mid) * (c.x if section.canal_side(mid) > 0.0 else c.x + c.y)
	start.y = 0.0
	var fw := p.route.forward(mid)
	# Gates span the canal: x across to the right, z back along the route.
	_build(Structures.lock_gates(c.y, locks[1] - locks[0]), start, _facing(-fw))
	for i in p.route.data.barges.size():
		var home: float = p.route.data.barges[i]
		var node := _add(root, Structures.barge(), Vector3.ZERO, 0.0)
		_barges.append([node, home, 0.5])
	_add_church(root)
	_add_water_tower(root)
	_wayside()
	_props.flush(root)
	for variant: int in _trees:
		p.multimesh(root, mesh("tree0", variant), null, _trees[variant])
	_birds(root)


func _paint_clouds(root: Node3D) -> void:
	# Composed for the first view (heading north), then strewn round.
	var near := Cloudscape.strew([
		[-31.0, 11.5, 18.0, 12.0], [26.0, 17.0, 23.0, 15.0], [1.5, 26.0, 10.0, 5.5], [-66.0, 8.0, 14.0, 9.0],
		[68.0, 9.0, 13.0, 8.0], [5.0, 9.0, 9.0, 5.0],
	], 16, Vector2(8.0, 30.0), Vector2(8.0, 20.0), Vector2(0.48, 0.7), 4)
	var far := Cloudscape.strew([
		[-4.0, 4.6, 8.5, 3.6], [-40.0, 3.0, 9.0, 3.0], [39.0, 3.4, 10.0, 3.2], [19.0, 2.2, 4.0, 1.5],
	], 26, Vector2(1.6, 6.5), Vector2(3.0, 9.0), Vector2(0.3, 0.42), 9)
	near.sort_custom(func(a: Array, b: Array) -> bool: return a[1] > b[1])
	far.sort_custom(func(a: Array, b: Array) -> bool: return a[1] < b[1])
	Cloudscape.bake(root, near, far, {"lit": Color("#f6eed6"), "half_lit": Color("#e2ddcd"), "shaded": Color("#b9bcb8"),
		"belly": Color("#7c8c9b")}, [sky_material(), water_material(), ditch_material()])


func _add_church(root: Node3D) -> void:
	_church_mats.clear()
	var at: Array = _route.data.church
	var mats := {}
	var colours := {"door": "#2f3b38", "window": "#2c4056", "stone": "#b7a58a", "slate": "#465766", "roof_line": "#384652", "roof_dark": "#465766", "frame": "#d8d0bc"}
	var material := func(name: String) -> Material:
		if not mats.has(name):
			var m := ShaderMaterial.new()
			m.shader = load(World.root().path_join("worlds/flemish_sky/church.gdshader"))
			m.set_shader_parameter("albedo", Color(colours[name]))
			m.set_shader_parameter("haze_colour", Color("#647a8c"))
			m.set_shader_parameter("to_sun", _to_sun())
			mats[name] = m
			_church_mats.append(m)
		return mats[name]
	var mi := MeshInstance3D.new()
	mi.mesh = Structures.church().build(material)
	mi.position = Vector3(at[0], -1.0, at[1])
	mi.rotation.y = 0.3
	_church = mi
	root.add_child(mi)
	_build(Structures.churchyard(), Vector3(at[0], 0.0, at[1]), 0.3)


## The second far mark, ahead on the way home: a water tower beyond the south
## end of the loop.
func _add_water_tower(root: Node3D) -> void:
	var at: Array = _route.data.tower
	_tower = _add(root, Structures.water_tower(), Vector3(at[0], -1.0, at[1]), 0.0)


## Things to ride towards on the long stretches home: shrines under limes, iron
## wind pumps in the fields, anglers on the bank.
func _wayside() -> void:
	for spot: Array in [[9250.0, -1.0], [14650.0, -1.0], [3700.0, -1.0]]:
		var s: float = spot[0]
		var side: float = -section.canal_side(s)
		var yaw := _facing(-_route.right(s) * side)
		_build(Structures.shrine(), section.at(s, side, 4.4), yaw)
		for k: float in [-3.2, 3.2]:
			_plant_tree(int(k > 0.0), section.at(s + k, side, 6.2), 0.75)
	for spot: Array in [[8600.0, 1.0, 34.0], [10150.0, -1.0, 28.0], [13350.0, -1.0, 40.0], [14150.0, -1.0, 24.0]]:
		var side: float = -section.canal_side(spot[0]) if section.canal_side(spot[0]) == spot[1] else spot[1]
		_build(Structures.wind_pump(), section.at(spot[0], side, spot[2]), _facing(-_route.forward(spot[0])))
	for s: float in [640.0, 4700.0, 13250.0, 13900.0, 14900.0]:
		var side := section.canal_side(s)
		var at := section.at(s, side, section.canal(s).x - 0.35)
		_build(Structures.angler(), at, _facing(_route.right(s) * side))


## Flocks wheeling over the fields and the water.
func _birds(root: Node3D) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 8
	var kit := MeshKit.new()
	for side: float in [-1.0, 1.0]:
		var a := Vector3(0, 0, -0.1)
		var b := Vector3(side * 0.35, 0.1, -0.02)
		var c := Vector3(side * 0.75, -0.02, 0.2)
		for tri: Array in [[a, b, Vector3(0, 0, 0.16), 0.0, 0.45, 0.0], [a.lerp(b, 1.0), c, b + Vector3(0, 0, 0.14), 0.45, 1.0, 0.45]]:
			var i := kit.vertex("bird", tri[0], Vector3.UP, Color(1, 1, 1, tri[3]))
			kit.vertex("bird", tri[1], Vector3.UP, Color(1, 1, 1, tri[4]))
			kit.vertex("bird", tri[2], Vector3.UP, Color(1, 1, 1, tri[5]))
			kit.index("bird", i, i + 1, i + 2)
	var mat := _material("flyer", {"albedo": Color("#2e3438")})
	var mesh := kit.build(func(_n: String) -> Material: return mat)
	# [s, metres right, height, birds]
	for flock: Array in [[270.0, -26.0, 19.0, 5], [330.0, 22.0, 26.0, 4], [740.0, -40.0, 20.0, 9], [1800.0, 25.0, 16.0, 6],
			[2900.0, 40.0, 14.0, 24], [3200.0, 20.0, 22.0, 14], [4600.0, -30.0, 40.0, 7], [6100.0, -20.0, 34.0, 12],
			[8000.0, 30.0, 18.0, 8], [11500.0, -25.0, 30.0, 11], [13600.0, 30.0, 16.0, 16]]:
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.use_custom_data = true
		mm.mesh = mesh
		mm.instance_count = flock[3]
		var anchor := _route.point(flock[0]) + _route.right(flock[0]) * float(flock[1])
		for i in int(flock[3]):
			mm.set_instance_transform(i, Transform3D(Basis.from_scale(Vector3.ONE * rng.randf_range(0.95, 1.35)), Vector3.ZERO))
			mm.set_instance_custom_data(i, Color(rng.randf(), rng.randf(), rng.randf(), 0))
		var node := MultiMeshInstance3D.new()
		node.multimesh = mm
		node.position = anchor + Vector3(0, flock[2], 0)
		node.custom_aabb = AABB(Vector3(-60, -20, -60), Vector3(120, 40, 120))
		root.add_child(node)


func update(s: float, _canopy: float) -> void:
	if _sails:
		_sails.rotation.z = -s * 0.04 - Time.get_ticks_msec() * 0.00045
	# Barges make their slow way; tied to the ride, so they stop with it.
	for b: Array in _barges:
		var ahead: float = fposmod(b[1] - s + _route.length * 0.5, _route.length) - _route.length * 0.5
		var at := fposmod(b[1] + ahead * 0.16, _route.length)
		var c := section.canal(at)
		var p := _route.point(at) + _route.right(at) * section.canal_side(at) * (c.x + c.y * float(b[2]))
		p.y = Section.WATER
		var node: Node3D = b[0]
		node.position = p
		node.rotation.y = _facing(_route.forward(at))
		node.visible = c.y >= 8.5 and section.to_bridge(at) > 16.0 and (at < _route.data.locks[0] - 18.0 or at > _route.data.locks[1] + 18.0)
	# The mill too is drawn larger than life while far, to lead the way home.
	if _mill:
		var off := _route.point(s).distance_to(_mill.position)
		_mill.scale = Vector3.ONE * clampf(pow(off / 420.0, 0.8), 1.0, MILL_LARGEST)
	if _tower:
		var off := _route.point(s).distance_to(_tower.position)
		_tower.scale = Vector3.ONE * clampf(pow(off / 600.0, 0.75), 1.0, 3.0)
	# The tower stands larger than life while it is far, so that it is on the
	# horizon from the first metre and grows slowly all the way.
	if _church:
		var far := Vector2(_route.point(s).x - _church.position.x, _route.point(s).z - _church.position.z).length()
		var k := maxf(1.0, 2.3 * pow(far / 700.0, 0.75))
		_church.scale = Vector3(k * 0.85, k, k * 0.85)
		for m in _church_mats:
			m.set_shader_parameter("haze", clampf(remap(far, 250.0, 2500.0, 0.12, 0.88), 0.12, 0.88))
