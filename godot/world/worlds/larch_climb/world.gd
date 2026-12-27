extends "../../kits/leafpaint/world.gd"
## The Larch Climb: a rough lane up through open larch wood, ferns, boulders and
## flowers, and above the last trees three snow peaks with a blue glacier.

const Peaks := preload("../../kits/leafpaint/peaks.gd")
const Props := preload("props.gd")

const PANEL_COLOUR := "#15261f"  ## the app's panels over this world (world.json)
const PICTURE_AT := 1620.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Val Roseg, Pontresina", "lat": 46.488, "lon": 9.897}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["Larch wood", 240], ["Alp", 1650], ["Tree line", 2900], ["Meadow", 4200]]
## [kind, metres along, side (+1 right), metres from the lane's centre, turn
## from facing the lane (rad), cleared radius, scale, [shadow radius, height]]
const LANDMARKS := [
	["trough", 260.0, 1.0, 4.2, 0.45, 5.0, 1.1, [1.0, 1.0]],
	["logs", 610.0, -1.0, 6.5, 1.0, 7.0, 1.15, [2.2, 1.0]],
	["sign", 930.0, 1.0, 3.0, -0.2, 4.0, 1.1, [0.5, 1.6]],
	["marmot", 1140.0, -1.0, 4.6, 0.3, 5.0, 1.0, [1.2, 0.5]],
	["cross", 1380.0, 1.0, 4.4, -0.45, 6.0, 1.15, [1.0, 1.8]],
	["cow", 1585.0, -1.0, 8.0, 0.9, 6.0, 1.0, [1.2, 0.8]],
	["cow", 1610.0, -1.0, 16.0, -0.6, 6.0, 0.95, [1.2, 0.8]],
	["cow", 1665.0, 1.0, 13.0, 2.4, 6.0, 1.05, [1.2, 0.8]],
	["bridge", 1790.0, 1.0, 0.0, 1.5708, 7.0, 1.0, []],
	["barn", 2030.0, 1.0, 17.0, 0.55, 15.0, 1.1, [4.5, 3.0]],
	["bench", 2330.0, -1.0, 3.6, 0.35, 5.0, 1.15, [1.1, 0.6]],
	["cairn", 2700.0, 1.0, 3.8, 0.0, 5.0, 1.2, [0.8, 1.0]],
	["hut", 2990.0, -1.0, 13.0, 0.7, 14.0, 1.15, [4.5, 3.0]],
	# The way down has its own places to arrive at, a few hundred metres apart.
	["cross", 3950.0, 1.0, 6.0, -0.45, 6.0, 1.0, [1.0, 1.8]],
	["barn", 4400.0, -1.0, 15.0, 0.6, 15.0, 1.1, [4.5, 3.0]],
	["cow", 4440.0, -1.0, 7.0, 1.9, 6.0, 1.0, [1.2, 0.8]],
	["cairn", 4850.0, 1.0, 4.4, 0.0, 5.0, 1.3, [0.8, 1.0]],
	["hut", 5300.0, 1.0, 14.0, 0.7, 14.0, 1.15, [4.5, 3.0]],
	["logs", 5850.0, 1.0, 10.0, 1.0, 7.0, 1.15, [2.2, 1.0]],
	["chalet", 6300.0, -1.0, 13.0, 0.4, 14.0, 1.1, [4.5, 3.0]],
]
## The hamlet below, on the line of the way down: [kind, x, z, yaw, scale]. Its
## spire stands ahead through the meadows from 4 km on.
const HAMLET := [
	["church", 640.0, -170.0, 3.14, 1.45],
	["chalet", 668.0, -150.0, 2.7, 1.0],
	["chalet", 615.0, -135.0, 3.5, 0.9],
	["chalet", 690.0, -205.0, 2.2, 1.0],
	["chalet", 648.0, -105.0, 3.1, 0.85],
]


const RAMPS := {
	"leaf": ["#132e22", "#1f4530", "#305f37", "#4d7f3c", "#7fa344", "#bcc55a"],
	"needle": ["#1f3d26", "#33582b", "#4f772f", "#74953a", "#9cb446", "#c6d05e"],
	"pine": ["#0f261b", "#183a28", "#224a31", "#2f5c3a", "#447343", "#62894c"],
	"shrub": ["#14291f", "#1d3b2a", "#2b4f31", "#3f6636", "#5b7f3d", "#85a04a"],
	"grass": ["#1b3722", "#2a502e", "#3f6b34", "#5a853c", "#93a646", "#c9cc6a"],
	"fern": ["#17351f", "#275229", "#3a6b3c", "#578b3e", "#86a945", "#c2c65c"],
}
const PAINTS := {
	"bark": ["#3a2a1f", {"streaks": 0.3, "shade": Color(0.62, 0.62, 0.75)}],
	"flower_cream": ["#f8f4dc", {"shade": Color(0.8, 0.85, 0.9)}],
	"flower_yellow": ["#f2c83a", {"shade": Color(0.8, 0.78, 0.7)}],
	"flower_lilac": ["#b98fd4", {"shade": Color(0.75, 0.75, 0.9)}],
	"flower_coral": ["#e8735a", {"shade": Color(0.75, 0.65, 0.75)}],
	"flower_rose": ["#c0566e", {"shade": Color(0.75, 0.65, 0.8)}],
	"flower_gold": ["#e9c43a", {"shade": Color(0.82, 0.76, 0.7)}],
	"flower_down": ["#f6f4ea", {"shade": Color(0.82, 0.86, 0.92)}],
	"timber": ["#7a5437", {"shade": Color(0.55, 0.52, 0.66), "rim": 0.3}],
	"pale": ["#c9a873", {"shade": Color(0.68, 0.64, 0.7)}],
	"dark": ["#2c2119", {}],
	"shingle": ["#8d6a55", {"shade": Color(0.6, 0.6, 0.76), "rim": 0.3}],
	"red": ["#c4483a", {"shade": Color(0.68, 0.58, 0.7)}],
	"sign": ["#f4c430", {"shade": Color(0.82, 0.75, 0.68)}],
	"water": ["#8fd0d4", {}],
	"white": ["#eee8da", {"shade": Color(0.72, 0.76, 0.86)}],
	"hide": ["#8a4f30", {"shade": Color(0.6, 0.55, 0.7), "rim": 0.4}],
	"fur": ["#9a7448", {"shade": Color(0.62, 0.56, 0.68), "rim": 0.5}],
	"stone": ["#9aa096", {"shade": Color(0.55, 0.6, 0.74), "rim": 0.45}],
	"moss": ["#7d9a3c", {"shade": Color(0.5, 0.64, 0.7), "rim": 0.35}],
}
const FOOT := 80.0
## The range to the north, from the great peak with its glacier outwards. Each
## is a skeleton of crests (see kits/leafpaint/peaks.gd).
const RANGE := [
	# The great peak: a second summit, a shoulder, a long ridge falling west,
	# and two high arms towards the valley with the glacier between them.
	{"at": Vector2(150, -6900), "seed": 3, "steep": 1.0, "gully": 120.0, "spacing": 34.0, "snow": 640.0, "crests": [
		[Vector3(-3250, 200, 550), Vector3(-2312, 620, 385), Vector3(-1500, 1080, 220), Vector3(-950, 1220, 165), Vector3(-538, 1180, 66), Vector3(0, 1900, 0)],
		[Vector3(0, 1900, 0), Vector3(325, 1500, -44), Vector3(700, 1640, -22), Vector3(1075, 1160, 110), Vector3(1625, 760, 286), Vector3(2250, 300, 385)],
		[Vector3(0, 1900, 0), Vector3(-400, 1420, 330), Vector3(-875, 1120, 880), Vector3(-1025, 640, 1430), Vector3(-1125, 150, 1925)],
		[Vector3(700, 1640, -22), Vector3(650, 1300, 462), Vector3(950, 920, 990), Vector3(1062, 360, 1650)]],
		"glacier": [Vector3(75, 1270, 462), Vector3(-112, 960, 682), Vector3(125, 690, 990), Vector3(-100, 440, 1298), Vector3(50, 220, 1694)],
		"widths": [72, 150, 144, 204, 126]},
	# West, a broad dome.
	{"at": Vector2(-3100, -6700), "seed": 8, "steep": 0.72, "gully": 80.0, "spacing": 44.0, "snow": 560.0, "crests": [
		[Vector3(-1006, 546, 220), Vector3(-374, 1105, 0), Vector3(42, 1222, -44), Vector3(474, 1118, 0), Vector3(920, 650, 176)],
		[Vector3(42, 1222, -44), Vector3(-115, 728, 572), Vector3(-230, 208, 990)]]},
	# East, a saw of a crest.
	{"at": Vector2(3300, -6550), "seed": 21, "steep": 1.25, "gully": 130.0, "spacing": 32.0, "snow": 560.0, "crests": [
		[Vector3(-1092, 390, 286), Vector3(-618, 1248, 66), Vector3(-402, 988, 44), Vector3(-129, 1430, 0), Vector3(115, 1092, 22),
			Vector3(374, 1287, -22), Vector3(618, 936, 33), Vector3(891, 1144, 0), Vector3(1581, 390, 220)],
		[Vector3(-129, 1430, 0), Vector3(-316, 728, 506), Vector3(-288, 195, 935)]]},
	# Far off, pale and low.
	{"at": Vector2(-4300, -7600), "seed": 31, "steep": 0.8, "spacing": 100.0, "snow": 620.0, "air": 0.45, "crests": [
		[Vector3(-2156, 360, 110), Vector3(-719, 1200, 0), Vector3(144, 960, 0), Vector3(862, 1320, 0), Vector3(2156, 504, 0)]]},
	{"at": Vector2(1100, -8900), "seed": 32, "steep": 0.8, "spacing": 100.0, "snow": 700.0, "air": 0.5, "crests": [
		[Vector3(-2300, 600, 0), Vector3(-1006, 1380, 0), Vector3(0, 1080, 0), Vector3(1294, 1620, 0), Vector3(2875, 600, 0)]]},
	{"at": Vector2(4700, -6800), "seed": 33, "steep": 0.85, "spacing": 100.0, "snow": 620.0, "air": 0.4, "crests": [
		[Vector3(-1725, 360, 550), Vector3(-288, 1320, 0), Vector3(719, 960, 0), Vector3(1869, 1140, 0)]]},
	# To the sides of the valley, for the bends.
	{"at": Vector2(-5200, -2600), "seed": 34, "steep": 0.7, "spacing": 120.0, "snow": 640.0, "air": 0.3, "crests": [
		[Vector3(0, 600, -1650), Vector3(144, 1128, -550), Vector3(0, 840, 330), Vector3(288, 1080, 1430)]]},
	{"at": Vector2(5200, -1800), "seed": 35, "steep": 0.7, "spacing": 120.0, "snow": 640.0, "air": 0.3, "crests": [
		[Vector3(0, 480, -1650), Vector3(-144, 1104, -660), Vector3(0, 780, 330), Vector3(-288, 1056, 1540)]]},
]
## Between the last trees and the snow: a wooded spur and a bare one.
const SPURS := [
	{"kind": 1, "at": Vector2(-1500, -4900), "seed": 41, "steep": 0.55, "gully": 40.0, "spacing": 44.0, "teeth": 34.0, "crests": [
		[Vector3(-1725, 448, 0), Vector3(-805, 688, 60), Vector3(115, 480, 0), Vector3(805, 304, 200), Vector3(1322, 64, 420)]]},
	{"kind": 1, "at": Vector2(1750, -4850), "seed": 42, "steep": 0.55, "gully": 40.0, "spacing": 44.0, "teeth": 34.0, "crests": [
		[Vector3(-1438, 64, 400), Vector3(-805, 400, 120), Vector3(0, 624, 0), Vector3(690, 496, 60), Vector3(1725, 672, 0)]]},
	{"kind": 2, "at": Vector2(-900, -5450), "seed": 43, "steep": 0.62, "gully": 70.0, "spacing": 44.0, "crests": [
		[Vector3(-1610, 672, 0), Vector3(-920, 896, 0), Vector3(-172, 688, 60), Vector3(437, 288, 250), Vector3(690, 48, 500)]]},
	{"kind": 2, "at": Vector2(1500, -5400), "seed": 44, "steep": 0.62, "gully": 70.0, "spacing": 44.0, "crests": [
		[Vector3(-977, 64, 500), Vector3(-575, 416, 200), Vector3(0, 832, 0), Vector3(690, 640, 0), Vector3(1495, 896, 0)]]},
]


func _init() -> void:
	look = {
		"sun": [262.0, 34.0],
		"open_coins": 0.04,
		"road_coins": 0.3,
		"sunlit": 0.3,
		"road_shade": Color(0.5, 0.58, 0.72),
		"ramps": RAMPS,
		"paints": PAINTS,
		"sky": {"cumulus": true, "zenith": Color("#4f8cbc"), "middle": Color("#8fbdd4"), "horizon": Color("#d5e6de"),
			"glow": Color("#eeefd4"), "cloud": Color("#f6f4e4")},
		"ground": {"scree_from": 260.0, "scree": Color("#a7a993"), "meadow": true, "drift_0": Color("#e3c646"), "drift_1": Color("#e9efd9"), "drift_2": Color("#a98cc4"),
			"crop_0": Color("#6c9642"), "crop_1": Color("#557f3e"), "crop_2": Color("#8da84a"), "crop_3": Color("#47703c"),
			"soil": Color("#76583c"), "soil_2": Color("#93714c"), "pebble": Color("#b9b7a4"),
			"verge": Color("#4a7a39"), "bank": Color("#355f36"), "litter": Color("#47663a"), "hedge": Color("#4a733c"),
			"shade_tint": Color(0.72, 0.76, 0.82), "sun_tint": Color(1.9, 1.75, 1.25)},
		"road": [["#8d8a72", "#a5a086"], ["#76654c", "#a18d68"], ["#9a9478", "#77765f"]],
		"grass": ["#456f37", "#6d8f3c"],
		"water": ["#4f9aa0", "#d6f0ea"],
		"ridges": ["#3f6e62", "#5d8a86", "#7ea6ac"],
		"haze": "#c3dbdc",
		"rider": {"frame": "#e8e4da", "black": "#1b2024", "shorts": "#1f2f3d", "jersey": RiderLooks.OWN_IN.larch_climb,
			"stripe": "#fdf3c4", "skin": "#d9a07c", "helmet": "#f4ecd8", "shoe": "#e8e4d8", "rim": "#8a938c"},
	}


## Low and close behind him: the horizon sits mid-picture, so that the climb
## shows and the summit stands clear above the trees.
func camera_rig() -> Dictionary:
	return {"height": 2.45, "distance": 5.2, "turn": 0.22}


func land_rules() -> Dictionary:
	var rules := super()
	rules.merge({
		"relief": 44.0, "rise": 70.0, "valley_slope": 0.45, "bank": 0.35, "banks": {"wood": 0.7, "old": 0.9, "young": 0.4, "dense": 1.0},
		"canopy": {"wood": 0.35, "old": 0.4, "young": 0.2, "dense": 0.65}, "far_wood": -0.05,
		"ridges": [[1900.0, 250.0, 90.0], [2700.0, 340.0, 130.0], [3400.0, 390.0, 170.0]],
	}, true)
	return rules


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": look.sun[0], "elevation": look.sun[1], "colour": Color("#fdf3d0")},
		"fog": {"colour": Color("#b7d3d4"), "begin": 60.0, "end": 2200.0, "curve": 0.7, "max": 0.82, "scatter": 0.2},
		"glow": 0.25,
		"fov": 66.0,
	}


## The lead car of a race's start: a little bus.
func lead_car_style() -> Dictionary:
	return {"kind": "bus", "paint": Color("#3f6f9a"), "roof": Color("#f2ead2")}


## A race's gantries: larch, reddened by the weather.
func gantry_style() -> Dictionary:
	return {"form": "timber", "linear": true,
		"post": Color("#83492c"), "beam": Color("#83492c"), "board": Color("#3a2418"),
		"dark": Color("#2a1a12"), "light": Color("#f2e8cc"), "letters": Color("#f2e8cc"), "red": Color("#e0362a")}


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	var family := int(kind.right(1))
	match kind.rstrip("0123"):
		"crowna": kit = Kit.crown(0, family)
		"crownb": kit = Kit.crown(1, family)
		"card": kit = Kit.card(family, ("pine" if family == 3 else "needle") + "2")
		"far": kit = Kit.card(family, ("pine" if family == 3 else "needle") + "3")
		"bole": kit = Kit.bole(family)
		"grass": kit = Kit.grass(28, 0.34, 0.04, 0.42, variant)
		"grass_tall": kit = Kit.grass(20, 0.72, 0.045, 0.3, variant)
		"fern": kit = Kit.fern(8, 6, variant) if family == 0 else Kit.fern(5, 3, variant)
		"flower_cream", "flower_lilac": kit = Kit.flowers(kind, 9, 0.4, 0.04, variant)
		"flower_yellow": kit = Kit.flowers(kind, 12, 0.24, 0.034, variant)
		"flower_coral": kit = Kit.flowers(kind, 6, 0.55, 0.04, variant)
		"flower_gold": kit = Kit.spike(kind, 3, 0.95, 0.036, 3, variant)
		"flower_down": kit = Kit.spike(kind, 9, 0.45, 0.04, 1, variant)
		"alpenrose": kit = Kit.shrub(variant, "flower_rose")
		"bilberry": kit = Kit.shrub(2 + variant)
		"boulder": kit = Kit.boulder(variant)
		"rock": kit = Kit.rock(variant)
		_: push_error("no mesh for " + kind)
	return kit.build(part)


var _cleared: Array[Vector3] = []  ## (x, z, radius) kept free for landmarks


## Where the lane, a landmark or the torrent wants the ground to itself.
func _blocked(at: Vector3, margin := 0.0) -> bool:
	for c in _cleared:
		if Vector2(at.x - c.x, at.z - c.y).length_squared() < (c.z + margin) * (c.z + margin):
			return true
	return false


func _clearings(route: Route) -> void:
	_cleared.clear()
	for e: Array in LANDMARKS:
		# The spot itself, and the way the eye comes to it.
		for k in 3:
			var s: float = e[1] - k * 9.0
			var at := route.point(s) + route.right(s) * float(e[2]) * float(e[3])
			_cleared.append(Vector3(at.x, at.z, e[5] * (1.0 - k * 0.25)))
	for e: Array in HAMLET:
		_cleared.append(Vector3(e[1], e[2], 18.0))


func plant(p: Planting) -> void:
	for job in plant_jobs():
		job.call(p)


func plant_jobs() -> Array[Callable]:
	_noise.seed = 31
	_noise.frequency = 1.0
	_clearings(_route)
	var jobs: Array[Callable] = []
	for i in ceili(_route.length / 150.0):
		jobs.append(_lane.bind(i * 150.0, (i + 1) * 150.0))
	for i in 16:
		jobs.append(_forest.bind(i / 16.0, (i + 1) / 16.0))
	jobs.append(_torrent)
	# The mountains are shaped here too, so that preparing a ride ahead of time
	# has them on disk and no start waits for them.
	for spec: Dictionary in _peak_specs():
		jobs.append(func(_p: Planting) -> void: Peaks.shaped(spec))
	return jobs


## Boulders along the torrent's banks and standing in its water.
func _torrent(p: Planting) -> void:
	var water := p.land.water
	for i in range(0, water.size() - 1, 2):
		var w := water[i]
		var side := Vector3(water[i + 1].z - w.z, 0, w.x - water[i + 1].x).normalized()
		for e: float in [-1.0, 1.0, p.rng.randf_range(-0.6, 0.6)]:
			if p.rng.randf() < 0.45:
				continue
			var mid := absf(e) < 0.9
			var at := w + side * e * p.rng.randf_range(4.2, 6.0)
			var size := p.rng.randf_range(0.25, 0.6 if mid else 1.1)
			if not p.clear_of_road(at, size + 1.9):
				continue
			at.y = w.y if mid else maxf(p.land.height(at.x, at.z), w.y)
			p.put("rock" if size > 0.5 else "boulder", p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU), 96, 0.0, 400.0)
	_batch(p)


## A larch, or one time in eight an arolla pine among them. Its levels hang on
## the same sprays and change over lobe by lobe (see the needles shader).
func _larch(p: Planting, at: Vector3, size: float, tone: float, pines := 0.125) -> void:
	var family := 3 if p.rng.randf() < pines else p.rng.randi() % 2
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU,
		Vector3(p.rng.randf_range(-0.04, 0.04), 0, p.rng.randf_range(-0.04, 0.04)))
	var custom := Color(tone, p.rng.randf(), 0.0, 0)
	p.put("crowna%d" % family, t, 40, 0.0, 46.0, custom)
	p.put("crownb%d" % family, t, 64, 46.0, 125.0, custom)
	p.put("card%d" % family, t, 128, 125.0, 480.0, custom)
	p.put("bole%d" % family, t, 64, 0.0, 150.0, custom)


## The verges, the undergrowth and the rocks, metre by metre.
func _lane(p: Planting, from: float, to: float) -> void:
	var rng := p.rng
	var s := from
	while s < minf(to, p.route.length):
		var kind := p.route.scenery_mixed(s, rng.randf())
		var shade := p.land.canopy(s)
		var open := kind in ["meadow", "treeline"]
		var drift := sin(s * 0.051) + sin(s * 0.019 + 1.0)
		for side: float in [-1.0, 1.0]:
			for i in roundi(5 * p.detail):
				_ground(p, "grass0", p.at(s + rng.randf(), side, rng.randf_range(1.5, 3.6)), rng.randf_range(0.6, 1.2),
					rng.randf_range(0.35, 0.75), shade)
			for i in roundi((5 if open else 6) * p.detail):
				var at := p.at(s + rng.randf(), side, rng.randf_range(2.4, 10.0))
				if not p.clear_of_road(at, 2.0) or _blocked(at, -1.5) or p.land.water_distance(at.x, at.z) < 5.5:
					continue
				var tone := rng.randf_range(0.3, 0.75)
				var patch := _noise.get_noise_2d(at.x * 0.09, at.z * 0.09)
				if patch < (0.45 if kind == "old" else (-0.1 if kind == "young" else 0.18)):
					_ground(p, "fern0", at, rng.randf_range(0.8, 1.6), tone, shade)
					_lod(p, "fern1", p.xform(at, Vector3.ONE * rng.randf_range(0.9, 1.6), rng.randf() * TAU), 5,
						Color(tone, rng.randf(), shade, 0))
				else:
					_ground(p, "grass_tall", at, rng.randf_range(0.6, 1.3), tone + 0.05, shade, 90.0)
			# Young larches and bushes make the wall of leaves at rider's height.
			# Young ones stand in thickets, walls of green and dark with a long
			# look into the wood between them.
			var thicket := _noise.get_noise_2d(s * 0.035, side * 17.0)
			if not open and rng.randf() < (0.9 if kind == "young" else (0.02 if kind == "old" else (0.6 if thicket > 0.12 else 0.04))):
				var at := p.at(s + rng.randf(), side, rng.randf_range(4.0, 12.0))
				if p.clear_of_road(at, 3.6) and not _blocked(at, 1.0):
					_larch(p, at - Vector3(0, 0.6, 0), rng.randf_range(0.18, 0.45), rng.randf_range(0.2, 0.75))
			# Flowers in drifts, thickest in the meadows.
			for i in roundi((5 if open else 2) * p.detail):
				if rng.randf() > (0.9 if drift > 0.0 else 0.35):
					continue
				var d := rng.randf_range(1.7, 9.0 if open else 4.5)
				var choice: String = ["flower_yellow", "flower_cream", "flower_lilac", "flower_yellow"][int(s / 70.0 + side + 4) % 4]
				if rng.randf() < 0.12 and drift > 1.0:
					choice = "flower_coral"
				_ground(p, choice, p.at(s + rng.randf(), side, d), rng.randf_range(0.8, 1.4), 0.6, shade)
			_floor(p, s, side, open, shade)
		s += 1.0
	_batch(p)


## Alpenrose and bilberry, gentian and cotton grass, and the boulders.
func _floor(p: Planting, s: float, side: float, open: bool, shade: float) -> void:
	var rng := p.rng
	var kind_here := p.route.scenery_mixed(s, rng.randf())
	if kind_here == "treeline":
		if rng.randf() < 0.05:
			var at := p.at(s + rng.randf(), side, rng.randf_range(4.0, 24.0))
			if p.clear_of_road(at, 3.0) and not _blocked(at, 2.0):
				var size := rng.randf_range(0.5, 1.6)
				p.put("rock", p.xform(at, Vector3.ONE * size, rng.randf() * TAU), 48, 0.0, 500.0)
		# Dwarf pine in low dark mats, and tongues of scree reaching down.
		if rng.randf() < 0.45:
			var at := p.at(s + rng.randf(), side, rng.randf_range(3.5, 22.0))
			if p.clear_of_road(at, 2.6) and not _blocked(at, 1.0) and _noise.get_noise_2d(at.x * 0.07, at.z * 0.07) > -0.05:
				var size := rng.randf_range(0.6, 1.3)
				p.put("bilberry", p.xform(at - Vector3(0, 0.1, 0), Vector3(size, size * 0.7, size), rng.randf() * TAU), 48, 0.0, 120.0, Color(0.4, rng.randf(), 0, 0))
		for i in 3:
			var at := p.at(s + rng.randf(), side, rng.randf_range(2.6, 30.0))
			if _noise.get_noise_2d(at.x * 0.02 + 9.0, at.z * 0.09) > 0.12 and p.clear_of_road(at, 2.2) and not _blocked(at):
				var size := rng.randf_range(0.12, 0.55)
				p.put("boulder", p.xform(at, Vector3.ONE * size, rng.randf() * TAU), 48, 0.0, 130.0)
	if rng.randf() < (0.06 if open else 0.3):
		var d := rng.randf_range(2.7, 13.0)
		var bush := "alpenrose" if _noise.get_noise_2d(s * 0.09, side * 9.0 + d * 0.05) > -0.05 else "bilberry"
		for i in rng.randi_range(2, 4):
			var at := p.at(s + rng.randf_range(-1.5, 1.5), side, d + rng.randf_range(-1.0, 1.0))
			var size := rng.randf_range(0.4, 1.05)
			if p.clear_of_road(at, 2.2) and not _blocked(at) and p.land.water_distance(at.x, at.z) > 5.0:
				p.put(bush, p.xform(at, Vector3.ONE * size, rng.randf() * TAU), 48, 0.0, 72.0, Color(rng.randf_range(0.35, 0.7), rng.randf(), shade * 0.5, 0))
	if rng.randf() < (0.1 if open else 0.05) * p.detail:
		var at := p.at(s + rng.randf(), side, rng.randf_range(2.6, 9.0))
		var damp := _noise.get_noise_2d(at.x * 0.06 + 40.0, at.z * 0.06)
		if damp < -0.1 and open:
			_ground(p, "flower_down", at, rng.randf_range(0.8, 1.3), 0.6, shade)
		elif damp > 0.12:
			_ground(p, "flower_gold", at, rng.randf_range(0.7, 1.2), 0.6, shade, 110.0)
	# Pebbles along the lane, and boulders standing among the trunks.
	if rng.randf() < 0.22:
		var size := rng.randf_range(0.08, 0.22)
		p.put("boulder", p.xform(p.at(s + rng.randf(), side, rng.randf_range(1.6, 2.4)), Vector3.ONE * size, rng.randf() * TAU),
			48, 0.0, 70.0)
	if rng.randf() < (0.022 if open else (0.3 if kind_here == "old" else 0.1)):
		var d := rng.randf_range(3.4, 18.0)
		var size := rng.randf_range(0.5, 1.15) + (1.0 if rng.randf() < 0.2 else 0.0)
		# Near the lane only small ones: a big one there fills the picture.
		size = minf(size, (d - 2.2) * 0.3)
		var at := p.at(s + rng.randf(), side, d)
		if p.clear_of_road(at, size + 1.6) and not _blocked(at, size):
			p.put("rock", p.xform(at + Vector3(0, size * 0.12, 0), Vector3.ONE * size, rng.randf() * TAU), 48, 0.0, 500.0)


## The larches near the lane, and the forest on the slopes around.
func _forest(p: Planting, from: float, to: float) -> void:
	var area := p.area(120.0)
	var step := 6.5
	var rows := ceili(area.size.y / step)
	var z := area.position.y + floori(rows * from) * step
	var end := area.position.y + floori(rows * to) * step
	while z < end:
		var x := area.position.x
		while x < area.end.x:
			var px := x + p.rng.randf_range(-2.6, 2.6)
			var pz := z + p.rng.randf_range(-2.6, 2.6)
			x += step
			var near: Array = p.route.nearest(px, pz, 100.0)
			var d: float = near[0]
			var kind: String = p.route.scenery_mixed(near[1], p.rng.randf())
			var grove := _noise.get_noise_2d(px * 0.014, pz * 0.014)
			var tone := clampf(0.42 + _noise.get_noise_2d(px * 0.03, pz * 0.03) * 0.5 + p.rng.randf_range(-0.12, 0.12), 0.05, 0.95)
			var base := p.land.height(px, pz)
			if d < 75.0:
				if d < 4.8 or (d < 6.5 and p.rng.randf() < 0.45):
					continue
				# Meadows keep their views: a few trees only, and none close.
				var keep: float = {"wood": 0.72, "young": 0.6, "old": 0.3, "dense": 0.95, "meadow": 0.1}.get(kind, 0.2)
				if kind == "meadow" and d < 16.0:
					continue
				if grove < -0.3 or p.rng.randf() > keep * (1.0 if d < 28.0 else 0.45):
					continue
				var at := Vector3(px, base, pz)
				if _blocked(at, 2.0) or p.land.water_distance(px, pz) < 7.0:
					continue
				# The last trees are small and bent.
				var stunt := 1.0 - 0.6 * smoothstep(2450.0, 2900.0, near[1]) * (1.0 - smoothstep(3200.0, 3700.0, near[1]))
				match kind:
					"old":
						_larch(p, at, p.rng.randf_range(1.15, 1.55), minf(tone + 0.1, 0.95), 0.0)
					"young":
						_larch(p, at, p.rng.randf_range(0.35, 0.75), minf(tone + 0.25, 0.95), 0.0)
					"dense":
						_larch(p, at, p.rng.randf_range(0.7, 1.2), tone * 0.45, 0.75)
					_:
						_larch(p, at, p.rng.randf_range(0.65, 1.15) * stunt, tone)
			elif grove > -0.08 and p.rng.randf() < 0.11 and base < 330.0:
				var family := 3 if p.rng.randf() < 0.2 else 0
				p.put("far%d" % family, p.xform(Vector3(px, base, pz), Vector3.ONE * p.rng.randf_range(0.65, 1.1), p.rng.randf() * TAU),
					384, 0.0, 3000.0, Color(tone, p.rng.randf(), 0.0, 0))
		z += step
	_batch(p)


func _peak_specs() -> Array:
	return (RANGE + SPURS).map(func(spec: Dictionary) -> Dictionary: return spec.merged({"foot": FOOT}))


func extras(root: Node3D, p: Planting) -> void:
	_landmarks(root, p)
	var specs := _peak_specs()
	var materials := specs.map(_peak_material)
	Peaks.build_all(root, specs, materials)
	# A cloud across the west flank of the great peak, another under the saw,
	# and snow blowing off the summit: they give the range its size.
	for e: Array in [[Vector3(-850, 900, -5900), Vector2(1500, 420), false], [Vector3(2500, 720, -5700), Vector2(1100, 300), false],
			[Vector3(480, 2000, -6900), Vector2(900, 260), true]]:
		var quad := QuadMesh.new()
		quad.size = e[1]
		var node := MeshInstance3D.new()
		node.mesh = quad
		node.position = e[0]
		node.material_override = _material("cloudbank", {"top": Color("#f6f5ea"), "under": Color("#c3d5de"), "plume": e[2]})
		node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		root.add_child(node)
	var casts := {}
	for family in 4:
		casts["bole%d" % family] = [0.8, 14.0, 1.8, 15.0]
	var stands := []
	for e: Array in LANDMARKS:
		if not e[7].is_empty():
			var at := p.route.point(e[1]) + p.route.right(e[1]) * float(e[2]) * float(e[3])
			stands.append([at, e[7][0], e[7][1]])
	_shade_map(root, p, casts, stands)
	_beams(root, p, Color("#cfe8ee"), 0.09, 0.2)
	_air(root, p, [["motes", 180, Color("#fdf6d8")]])


func _landmarks(root: Node3D, p: Planting) -> void:
	var meshes := {}
	for e: Array in LANDMARKS:
		var s: float = e[1]
		var side: float = e[2]
		var at := p.route.point(s) + p.route.right(s) * side * float(e[3])
		at.y = p.route.point(s).y if e[0] == "bridge" else p.land.height(at.x, at.z)
		if not meshes.has(e[0]):
			meshes[e[0]] = Props.build(e[0]).build(part)
		# Turned to face the lane, then by its own angle.
		var to_lane := -p.route.right(s) * side
		var yaw := atan2(to_lane.x, to_lane.z) + float(e[4]) * side
		if e[0] == "bridge":
			var fw := p.route.forward(s)
			yaw = atan2(fw.x, fw.z)
		var node := MeshInstance3D.new()
		node.mesh = meshes[e[0]]
		node.transform = Transform3D(Basis(Vector3.UP, yaw).scaled(Vector3.ONE * float(e[6])), at)
		node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		root.add_child(node)
	for e: Array in HAMLET:
		if not meshes.has(e[0]):
			meshes[e[0]] = Props.build(e[0]).build(part)
		var node := MeshInstance3D.new()
		node.mesh = meshes[e[0]]
		node.transform = Transform3D(Basis(Vector3.UP, e[3]).scaled(Vector3.ONE * float(e[4])),
			Vector3(e[1], p.land.height(e[1], e[2]) - 0.4, e[2]))
		node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		root.add_child(node)


func _peak_material(spec: Dictionary) -> Material:
	var kind: int = spec.get("kind", 0)
	# [lit rock, shaded rock]
	var rock: Array = [["#8c96a8", "#52627f"], ["#4f8070", "#35605c"], ["#8fb0b0", "#688d99"]][kind]
	return _material("peaks", {"kind": kind, "lit": Color("#f2f3ea"), "shade": Color("#a3bbd6"),
		"rock_lit": Color(rock[0]), "rock_shade": Color(rock[1]), "ice_lit": Color("#c2e7e4"), "ice_line": Color("#4285b0"),
		"haze": Color("#bfd9dd"), "light_dir": Vector3(-0.78, 0.5, 0.38).normalized(), "snow_line": spec.get("snow", 600.0),
		"foot_low": [120.0, -20.0, 40.0][kind], "foot_high": [800.0, 260.0, 420.0][kind], "air": spec.get("air", [0.06, 0.12, 0.2][kind])})
