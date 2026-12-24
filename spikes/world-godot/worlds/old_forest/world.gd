extends World
## The Old Forest: the patterned manner's lowland wood. Very tall trunks as a
## rhythm, boughs hanging like embroidery, a calm dark floor with pools of
## light, and ahead a pale gold mist full of small dark firs.
##
## Value plan: trunks and boughs darkest, the floor dark and quiet, the road
## warm in the middle, the mist the only light thing.

const Kit := preload("../../kits/patterned/kit.gd")
const Scatter := preload("scatter.gd")
const Landmarks := preload("landmarks.gd")
var SHADERS := World.root().path_join("kits/patterned/shaders") + "/"

const SUN_AZIMUTH := 262.0
const SUN_ELEVATION := 9.0
const LIGHT := Vector3(-0.8, 0.45, 0.32)

const BARK := Color("#10262d")
const BARK_PALE := Color("#8b9a86")
const BOUGH := Color("#153841")
const CROWN := Color("#0c2129")
const FIR := Color("#163a42")
const FIR_SMALL := Color("#21504d")

var _solid: ShaderMaterial
var _land: Landscape
var _scatter: Scatter  ## held so that the jobs' callables stay alive


func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	var all := {"light_dir": LIGHT.normalized(), "haze_colour": Color("#8aab86"), "glow_colour": Color("#f2dc8c"),
		"haze_near": 24.0, "haze_far": 380.0, "haze_max": 0.92, "mist_amount": 0.0}
	all.merge(params, true)
	for k in all:
		m.set_shader_parameter(k, all[k])
	return m


func solid() -> ShaderMaterial:
	if not _solid:
		_solid = _material("solid")
	return _solid


func land_rules() -> Dictionary:
	var rules := super.land_rules()
	rules.merge({"relief": 9.0, "rise": 30.0, "valley_slope": 0.0, "bank": 0.25,
		"ridges": [[2500.0, 40.0, 40.0], [3200.0, 90.0, 60.0], [4300.0, 160.0, 90.0]]}, true)
	return rules


func make_land(route: Route) -> Landscape:
	_land = super.make_land(route)
	return _land


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#f3dfa6")},
		"fog": {"colour": Color.WHITE, "begin": 1000.0, "end": 9000.0, "curve": 1.0, "max": 0.0, "scatter": 0.0},
		"fov": 62.0,
	}


func camera_rig() -> Dictionary:
	return {"height": 2.6, "distance": 5.2}


func sky_material() -> Material:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + "sky.gdshader")
	var lines: Array[Vector4] = []
	for i in 10:
		lines.append(Vector4(deg_to_rad(i * 67.0), deg_to_rad(10.0 + (i * 7) % 13), deg_to_rad(8.0), i * 1.3))
	for k: Array in [["top", Color("#173f49")], ["middle", Color("#5f8c74")], ["horizon", Color("#d6d093")],
			["below", Color("#7fa488")], ["glow", Color("#f4e29c")], ["cloud", Color("#d9d8a8")],
			["to_sun", Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))], ["lines", lines]]:
		m.set_shader_parameter(k[0], k[1])
	return m


func ground_material(_l: Landscape) -> Material:
	return _material("floor", {"ground": Color("#1a3b3f"), "moss": Color("#1f4543"), "pool": Color("#55774f"),
		"line": Color("#4f8a70")})


func road_material(_surface: int) -> Material:
	return _material("road", {"surface": Color("#6e4a45"), "surface_2": Color("#85604a"), "thread": Color("#d8bf87"),
		"far_gold": Color("#e6cd8e"), "haze_max": 0.75, "haze_far": 600.0})


func water_material() -> Material:
	return null


func ridge_material(layer: int) -> Material:
	var flat := Color(["#6b9079", "#8aa883", "#adbb8b"][mini(layer, 2)])
	return _material("massif", {"lit": flat, "shade": flat, "foot_colour": Color("#d0ce93"), "ray": flat,
		"foot_low": -20.0, "foot_high": 90.0, "air": 0.0, "rays": 0.0, "ice": false})


func rider_material(part: String) -> Material:
	if part == "shadow":
		return _material("shadow", {"colour": Color("#0b1a1f"), "strength": 0.55})
	var colours := {"frame": "#ead9ab", "black": "#0c1c25", "shorts": "#10262f", "jersey": "#d9603f",
		"stripe": "#ead9ab", "skin": "#d9a283", "helmet": "#f3e4b4", "shoe": "#e8e2cc", "rim": "#53707a"}
	return _material("solid", {"albedo": Color(colours[part]), "sway": 0.0, "haze_max": 0.0, "fade_near": 0.0})


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"giant0": kit = Scatter.giant(variant, 2)
		"giant1": kit = Scatter.giant(variant, 1)
		"giant2": kit = Scatter.giant(variant, 0)
		"beech0": kit = Scatter.beech(variant, 2)
		"beech1": kit = Scatter.beech(variant, 0)
		"fir0": kit = Kit.fir(FIR if variant == 0 else FIR_SMALL, 11, 8, variant)
		"fir1": kit = Kit.fir(FIR if variant == 0 else FIR_SMALL, 6, 5, variant)
		"fir2": kit = Kit.fir(FIR, 3, 5, variant)
		"tuft_green0": kit = Kit.tuft(Color("#2f6b58"), Color("#6fa878"), 15, 5, 0.022, variant)
		"tuft_green1": kit = Kit.tuft(Color("#2f6b58"), Color("#6fa878"), 7, 3, 0.05, variant)
		"tuft_olive0": kit = Kit.tuft(Color("#5f8a5e"), Color("#c3cc7c"), 15, 5, 0.022, variant)
		"tuft_olive1": kit = Kit.tuft(Color("#5f8a5e"), Color("#c3cc7c"), 7, 3, 0.05, variant)
		"tuft_gold0": kit = Kit.tuft(Color("#b39442"), Color("#efd888"), 15, 5, 0.022, variant)
		"tuft_gold1": kit = Kit.tuft(Color("#b39442"), Color("#efd888"), 7, 3, 0.05, variant)
		"tuft_coral0": kit = Kit.tuft(Color("#a9523f"), Color("#e8825c"), 15, 5, 0.022, variant)
		"tuft_coral1": kit = Kit.tuft(Color("#a9523f"), Color("#e8825c"), 7, 3, 0.05, variant)
		"rock": kit = Kit.rock(Color("#2c5254") if variant == 0 else Color("#3f6658"), variant)
		_:
			push_error("unknown kind " + kind)
			return null
	var m := solid()
	return kit.build(func(_n: String) -> Material: return m)


func plant_jobs() -> Array[Callable]:
	_scatter = Scatter.new(_land)
	var s := _scatter
	return [s.verges.bind(0), s.verges.bind(1), s.trees, s.depths.bind(0), s.depths.bind(1), s.depths.bind(2),
		s.depths.bind(3)]


func extras(root: Node3D, _p: Planting) -> void:
	Landmarks.build(root, _land, solid())
