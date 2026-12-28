extends World
## Poster Country: rolling farmland on a long golden evening, the Balcony
## Road's lowland sibling in the flat-poster manner. Flat ochre fields, dark
## poplars, a village spire against a low sun. Nothing is textured.
##
## Value plan: a dark green foreground and dark trees against bright ochre
## middle ground, rose and violet distance, the sky the lightest thing near
## the horizon.

const ShaderNoise := preload("../../core/noise.gd")
const Kit := preload("../../kits/poster/kit.gd")
const Land = preload("land.gd")
const Scatter := preload("scatter.gd")
const Landmarks := preload("landmarks.gd")
var SHADERS := World.root().path_join("kits/poster/shaders") + "/"

const PANEL_COLOUR := "#2a2236"  ## the app's panels over this world (world.json)
const PICTURE_AT := 986.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Saint-Félix-Lauragais, Occitanie", "lat": 43.449, "lon": 1.888}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["Avenue", 360], ["Village", 1600], ["Wheat", 3100], ["Sunflowers", 4500], ["Windmills", 5700], ["Orchard", 7500], ["Farm", 11300]]
const SUN_AZIMUTH := 283.0  ## low in the west, ahead of the long southern side
const SUN_ELEVATION := 6.0
## The painted light on the near things: from the sun's side, higher.
const LIGHT := Vector3(-0.78, 0.5, 0.38)

const POPLAR := [Color("#24413c"), Color("#2c4a41")]
const LEAF := Color("#1f3b36")
const LEAF_LIGHT := Color("#4f7355")
const TRUNK := Color("#3a2a35")
const BLADE := Color("#3f6b4f")
const BLADE_LIGHT := Color("#8a9a55")

var _solid: ShaderMaterial
var _land: Landscape
var _scatter: Scatter  ## held so that the jobs' callables stay alive


func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	var all := {"light_dir": LIGHT.normalized(), "haze_colour": Color("#a9707a"), "haze_near": 140.0,
		"haze_far": 3600.0, "haze_max": 0.82, "mist_colour": Color("#c98a78"), "mist_amount": 0.0, "mist_top": 20.0}
	all.merge(params, true)
	for k in all:
		m.set_shader_parameter(k, all[k])
	return m


func solid() -> ShaderMaterial:
	if not _solid:
		_solid = _material("solid", {"light_tint": Color("#fff0d2"), "shade_tint": Color("#b7a0c0"),
			"deep_tint": Color("#98809f"), "high": 1.14})
	return _solid


func land_rules() -> Dictionary:
	var rules := super.land_rules()
	rules.merge({"relief": 34.0, "rise": 46.0, "valley_slope": 0.0, "bank": 0.05, "far_wood": 0.34,
		"canopy": {"avenue": 1.0, "alley": 1.0},
		"falls": {"windmills": 26.0, "avenue": 8.0},
		"ridges": [[3300.0, 46.0, 44.0], [4300.0, 105.0, 70.0], [5600.0, 190.0, 110.0]]}, true)
	return rules


func make_land(route: Route) -> Landscape:
	_land = Land.new(route, land_rules())
	return _land


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#ffe2a8")},
		"fog": {"colour": Color.WHITE, "begin": 1000.0, "end": 9000.0, "curve": 1.0, "max": 0.0, "scatter": 0.0},
		"fov": 60.0,
	}


func sky_material() -> Material:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + "sky.gdshader")
	# Cloud bars: a long one with a shorter one riding it, around the sky.
	var bars: Array[Vector4] = []
	for c: Array in [[-112.0, 7.5, 11.0, 0.8], [-107.0, 8.8, 5.0, 0.7], [-70.0, 16.0, 13.0, 0.9], [-75.0, 17.6, 6.0, 0.8],
			[-128.0, 19.0, 10.0, 0.8], [30.0, 12.0, 14.0, 0.9], [38.0, 13.6, 6.0, 0.8], [110.0, 21.0, 12.0, 1.0],
			[165.0, 9.0, 9.0, 0.7], [-10.0, 23.0, 8.0, 0.8], [-160.0, 14.0, 9.0, 0.8], [-88.0, 4.2, 6.0, 0.5]]:
		bars.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]), deg_to_rad(c[3])))
	for k: Array in [["top", Color("#31506a")], ["middle", Color("#b0687a")], ["horizon", Color("#f6b263")],
			["below", Color("#8c6470")], ["sun", Color("#fff0c4")], ["cloud", Color("#d98582")], ["sun_size", 0.098], ["third_ring", 0.09],
			["to_sun", Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))], ["bars", bars], ["bar_count", bars.size()]]:
		m.set_shader_parameter(k[0], k[1])
	return m


## The fields of kits/poster/shaders/fields.gdshader: keep the two alike.
func map_parcel(_land: Landscape, x: float, z: float) -> int:
	var p := Vector2(x, z) + 34.0 * Vector2(ShaderNoise.vnoise(Vector2(x, z) / 190.0), ShaderNoise.vnoise(Vector2(z, x) / 170.0))
	var block := (p / 340.0).floor()
	var q := (p - (block + Vector2.ONE * 0.5) * 340.0).rotated(ShaderNoise.hash21(block) * 3.1416)
	var row := floorf(q.y / 66.0)
	return hash([block, int(row), floori(q.x / 230.0 + ShaderNoise.hash21(Vector2(row, block.x)))])


func ground_material(_l: Landscape) -> Material:
	return _material("fields", {"field_a": Color("#e0ad4e"), "field_b": Color("#c99a45"), "field_c": Color("#d8864a"),
		"field_d": Color("#a9823f"), "field_e": Color("#8a8a46"), "hedge": Color("#54603f"), "meadow": Color("#3c5141"),
		"meadow_2": Color("#485d44"), "wood": Color("#2b4338")})


func road_material(_surface: int) -> Material:
	return _material("road_evening", {"surface": Color("#6d5e71"), "surface_2": Color("#756476"),
		"dust": Color("#8f7278"), "line": Color("#f1cf8e"), "spacing": Scatter.AVENUE_STEP})


func water_material() -> Material:
	return null


func ridge_material(layer: int) -> Material:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + "ridge.gdshader")
	m.set_shader_parameter("colour", Color(["#7c566a", "#8f5f74", "#aa6b7a"][mini(layer, 2)]))
	m.set_shader_parameter("foot", Color("#b9777a"))
	return m


## The lead car of a race's start: a little round car.
func lead_car_style() -> Dictionary:
	return {"kind": "round", "paint": Color("#3d8a86"), "roof": Color("#f4dca8")}


## A race's gantries: painted posts in the poster's cream and plum.
func gantry_style() -> Dictionary:
	return {"form": "timber", "linear": false,
		"post": Color("#f1dfae"), "beam": Color("#f1dfae"), "board": Color("#4a3556"),
		"dark": Color("#4a3556"), "light": Color("#ffeec2"), "letters": Color("#ffeec2"), "red": Color("#d84a34")}

func gantry_material() -> Material:
	return _material("solid", {"sway": 0.0, "fade_near": 0.0})


func rider_material(part: String) -> Material:
	if part == "shadow":
		return _material("shadow", {"colour": Color("#3a2c48"), "strength": 0.7})
	var colours := {"frame": "#ffd98e", "black": "#1c222e", "shorts": "#22303c", "jersey": RiderLooks.OWN_IN.poster_country,
		"stripe": "#f6dc9a", "skin": "#d79c80", "helmet": "#ffeec2", "shoe": "#efe6d2", "rim": "#5a5468"}
	return _material("solid", {"albedo": Color(colours[part]), "sway": 0.0, "haze_max": 0.0, "fade_near": 0.0,
		"light_tint": Color("#fff0d2"), "high": 1.14})


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"poplar0": kit = Kit.poplar(POPLAR[variant % 2], TRUNK, variant)
		"shrub0": kit = Kit.shrub(LEAF, LEAF_LIGHT, 5, variant, 2)
		"shrub1": kit = Kit.shrub(LEAF, LEAF_LIGHT, 2, variant)
		"vine": kit = Kit.shrub(Color("#3f4d36"), Color("#77803f"), 2, variant)
		"tree": kit = Kit.round_tree(LEAF, LEAF_LIGHT, TRUNK, variant)
		"fruit": kit = Kit.round_tree(Color("#4a5a35"), Color("#96934a"), TRUNK, variant)
		"tuft": kit = Kit.tuft(BLADE, BLADE_LIGHT, 11, variant)
		"tuft_dark": kit = Kit.tuft(Color("#24413a"), BLADE, 10, variant)
		"tuft_gold": kit = Kit.tuft(Color("#b08a3e"), Color("#efc766"), 11, variant)
		"flower_cream": kit = Kit.flowers(Color("#ffeec2"), BLADE, 9, variant)
		"flower_orange": kit = Kit.flowers(Color("#f2a65a"), BLADE, 8, variant)
		"flower_coral": kit = Kit.flowers(Color("#e8604c"), BLADE, 7, variant)
		"sunflower": kit = Scatter.sunflower(variant)
		"corn": kit = Scatter.corn(variant)
		"grass": kit = Scatter.grass(Color(0, 0, 0, 0), variant)
		"grass_white": kit = Scatter.grass(Color("#fff0cf"), variant)
		"grass_red": kit = Scatter.grass(Color("#e8604c"), variant)
		"wheat_far": kit = Scatter.patch(Color("#e9bd5c"), Color("#f7d87e"), 0.7, variant)
		"sun_far": kit = Scatter.patch(Color("#4d6436"), Color("#ffd22e"), 0.9, variant)
		"bale": kit = Scatter.bale()
		"stook": kit = Scatter.stook()
		"stone": kit = Kit.stone(Color("#f1d9ae"))
		"fence":
			kit = MeshKit.new()
			for x: float in [-1.45, 0.0]:
				kit.box(Kit.S, Vector3(x, 0.32, 0), Vector3(0.14, 1.05, 0.14), Color("#caa27c"))
			for y: float in [0.45, 0.72]:
				kit.box(Kit.S, Vector3(0, y, 0), Vector3(3.0, 0.09, 0.06), Color("#a67f68"))
		"wall":
			kit = MeshKit.new()
			kit.box(Kit.S, Vector3(0, 0.0, 0), Vector3(3.6, 0.95, 0.35), Color("#c98f74"))
			kit.box(Kit.S, Vector3(0, 0.52, 0), Vector3(3.7, 0.12, 0.45), Color("#f1cf8e"))
		_:
			push_error("unknown kind " + kind)
			return null
	var m := solid()
	return kit.build(func(_n: String) -> Material: return m)


func plant_jobs() -> Array[Callable]:
	_scatter = Scatter.new(_land)
	var s := _scatter
	return [s.verges.bind(0), s.verges.bind(1), s.roadside, s.frames, s.country.bind(0), s.country.bind(1), s.country.bind(2),
		s.country.bind(3)]


func extras(root: Node3D, _p: Planting) -> void:
	Landmarks.build(root, _land, solid())
