extends World
## The Hairpins: a high pass at first light in the patterned manner. A warm
## road along a blue valley floor, eight hairpins up a dark flank to a lit
## refuge at the col, a long way down the side valley.
##
## Value plan: a dark teal mountain under a pale sky, the road and its tufts the
## warm middle values, gold only on snow, windows and the road seen far off.

const Kit := preload("../../kits/patterned/kit.gd")
const Massif := preload("../../kits/mountains/massif.gd")
const Land := preload("land.gd")
const Scatter := preload("scatter.gd")
const Landmarks := preload("landmarks.gd")
var SHADERS := World.root().path_join("kits/patterned/shaders") + "/"

const PANEL_COLOUR := "#0e2228"  ## the app's panels over this world (world.json)
const PICTURE_AT := 7950.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Bourg-Saint-Pierre, Great St Bernard", "lat": 45.949, "lon": 7.209}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["Pine wood", 1700], ["First hairpin", 2600], ["The col", 7950], ["Descent", 10400], ["Larch wood", 12300]]
const SUN_AZIMUTH := 14.0  ## behind the peaks, a little east of the col
const SUN_ELEVATION := 7.0
## The painted light on the near things: low, from the east.
const LIGHT := Vector3(0.86, 0.4, -0.3)

const FIR := Color("#173c45")
const FIR_FAR := Color("#1f4750")
const GOLD := Color("#ead9ab")
const LARCH := Color("#8f7a35")
## Whether first light advances to morning over the hour: the owner's choice,
## not yet made. While false the light stands at its first key.
const ADVANCING := false
## The rock cuts' two tones, leg by leg of different stone.
const CRAGS := {"crag": [Color("#21404a"), Color("#33555c")], "crag_warm": [Color("#54403c"), Color("#7a5b4a")],
	"crag_pale": [Color("#4f7276"), Color("#7a9a96")]}

var _solid: ShaderMaterial
var _land: Land
var _scatter: Scatter  ## held so that the jobs' callables stay alive
var _painted: Array[ShaderMaterial] = []  ## what the hour repaints
var _sky: ShaderMaterial


func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	var all := {"light_dir": LIGHT.normalized(), "haze_colour": Color("#4d727a"), "glow_colour": Color("#a9b58c"),
		"haze_near": 150.0, "haze_far": 3800.0, "haze_max": 0.7,
		"away_air": Color(0.66, 0.47, 0.55, 0.6)}
	all.merge(params, true)
	for k in all:
		m.set_shader_parameter(k, all[k])
	_painted.append(m)
	return m


func solid() -> ShaderMaterial:
	if not _solid:
		_solid = _material("solid")
	return _solid


func land_rules() -> Dictionary:
	var rules := super.land_rules()
	rules.merge({"relief": 14.0, "rise": 90.0, "valley_slope": 0.0, "bank": 0.2, "banks": {"hairpins": 1.8, "col": 1.0},
		"falls": {"hairpins": 30.0, "descent": 18.0, "col": 24.0},
		"ridges": [[3000.0, 150.0, 130.0], [4200.0, 260.0, 160.0]]}, true)
	return rules


## North of the col the ground is a straight trench, cut so that the peaks
## stand in a notch (land.gd): scenery for the eye, not a place to draw.
func map_bounds(road: Rect2) -> Rect2:
	return road.grow_individual(850.0, 250.0, 850.0, 850.0)


func make_land(route: Route) -> Landscape:
	_land = Land.new(route, land_rules())
	return _land


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#f3dfa6")},
		"fog": {"colour": Color.WHITE, "begin": 1000.0, "end": 9000.0, "curve": 1.0, "max": 0.0, "scatter": 0.0},
		"fov": 62.0,
		"vista": {"hairpins": 1.0, "col": 0.6, "descent": 0.6},
	}


## First light, the sun on the ridges, early morning.
func clock_keys() -> Array:
	if not ADVANCING:
		return []
	var keys := []
	for k: Array in [
			[0.0, 0.0, 0.0, "#f3dfa6", "#4d727a", "#a9b58c", "#ffffff", "#102b3d", "#2f6068", "#8ea891", "#f0dc9e", 430.0],
			[25.0, 8.0, 5.0, "#ffd890", "#668083", "#d9bd86", "#fff0dc", "#1d4257", "#4f7f80", "#d2b98a", "#ffd98c", 260.0],
			[55.0, 20.0, 13.0, "#fff0c8", "#7fa0a4", "#d8d6ac", "#fffaf0", "#3b6c8a", "#76a7ac", "#d3dcb8", "#fff0c0", 80.0]]:
		keys.append({"minute": k[0], "sun": {"azimuth": SUN_AZIMUTH + k[1], "elevation": SUN_ELEVATION + k[2],
				"colour": Color(k[3])},
			"fog": Color.WHITE, "haze": Color(k[4]), "toward": Color(k[5]), "tint": Color(k[6]), "top": Color(k[7]),
			"middle": Color(k[8]), "horizon": Color(k[9]), "glow": Color(k[10]), "sun_down_to": k[11]})
	return keys


func apply_clock(state: Dictionary) -> void:
	for m in _painted:
		m.set_shader_parameter("haze_colour", state.haze)
		m.set_shader_parameter("glow_colour", state.toward)
		m.set_shader_parameter("light_tint", state.tint)
		m.set_shader_parameter("sun_down_to", state.sun_down_to)
	if _sky:
		for k: String in ["top", "middle", "horizon", "glow"]:
			_sky.set_shader_parameter(k, state[k])
		var az := deg_to_rad(float(state.sun.azimuth))
		var el := deg_to_rad(float(state.sun.elevation))
		_sky.set_shader_parameter("to_sun", Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el)))


func camera_rig() -> Dictionary:
	return {"height": 3.0, "distance": 5.4, "turn": 0.32}


func sky_material() -> Material:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	var m := ShaderMaterial.new()
	_sky = m
	m.shader = load(SHADERS + "sky.gdshader")
	var lines: Array[Vector4] = []
	for c: Array in [[-38.0, 17.0, 11.0, 0.0], [-33.0, 15.0, 8.0, 2.0], [34.0, 13.0, 12.0, 1.0], [39.0, 11.0, 9.0, 4.0],
			[-95.0, 20.0, 10.0, 3.0], [88.0, 16.0, 11.0, 5.0], [150.0, 22.0, 12.0, 1.5], [-160.0, 12.0, 9.0, 0.5],
			[5.0, 25.0, 7.0, 2.5], [-70.0, 9.0, 8.0, 4.5]]:
		lines.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]), c[3]))
	for k: Array in [["top", Color("#102b3d")], ["middle", Color("#2f6068")], ["horizon", Color("#8ea891")],
			["below", Color("#54797f")], ["glow", Color("#f0dc9e")], ["cloud", GOLD],
			["to_sun", Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))], ["lines", lines],
			["belt", Color(0.82, 0.55, 0.57, 0.8)]]:
		m.set_shader_parameter(k[0], k[1])
	return m


func ground_material(_l: Landscape) -> Material:
	return _material("ground", {"valley": Color("#1d4650"), "slope": Color("#1b3f47"), "high": Color("#2c5357"),
		"wood": Color("#112e38"), "line": Color("#4f8272"), "scree": Color("#6f9089"), "sunlit": Color("#d9c48a"), "haze_max": 0.55,
		"pasture": Color("#4f6b45"), "snow": Color("#cfd2b0"), "snow_from": 330.0, "east_from": 330.0,
		"east_grass": Color("#5c7446"), "east_gold": Color("#a98d48"), "east_rose": Color("#8d5650")})


func road_material(_surface: int) -> Material:
	return _material("road", {"surface": Color("#7a5349"), "surface_2": Color("#8d654b"), "thread": Color("#d8bf87"),
		"far_gold": Color("#e6cd8e")})


func water_material() -> Material:
	return null


func ridge_material(layer: int) -> Material:
	var flat := Color("#35606a") if layer == 0 else Color("#54797f")
	return _material("massif", {"lit": flat, "shade": flat, "foot_colour": Color("#8ca493"), "ray": flat,
		"foot_low": -40.0, "foot_high": 160.0, "air": 0.0, "rays": 0.0, "ice": false})


## The lead car of a race's start: a rally hatchback.
func lead_car_style() -> Dictionary:
	return {"kind": "rally", "paint": Color("#ead9ab"), "roof": Color("#c9543c")}


## A race's gantries: painted steel, as beside an alpine road.
func gantry_style() -> Dictionary:
	return {"form": "steel", "linear": false,
		"post": Color("#d7d2bd"), "beam": Color("#d7d2bd"), "board": Color("#10303a"),
		"dark": Color("#10303a"), "light": Color("#ead9ab"), "letters": Color("#ead9ab"), "red": Color("#e0362a")}

func gantry_material() -> Material:
	return _material("solid", {"sway": 0.0, "fade_near": 0.0})


func rider_material(part: String) -> Material:
	if part == "shadow":
		return _material("shadow", {"colour": Color("#0c1c25"), "strength": 0.5})
	var colours := {"frame": "#ead9ab", "black": "#0c1c25", "shorts": "#10262f", "jersey": RiderLooks.OWN_IN.hairpins,
		"stripe": "#ead9ab", "skin": "#d9a283", "helmet": "#f3e4b4", "shoe": "#e8e2cc", "rim": "#53707a"}
	# Vertex colours are absent on the rider: white, then tinted.
	return _material("solid", {"albedo": Color(colours[part]), "sway": 0.0, "haze_max": 0.0, "mist_amount": 0.0,
		"fade_near": 0.0})


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"fir0": kit = Kit.fir(FIR, 13, 9, variant)
		"fir1": kit = Kit.fir(FIR, 7, 6, variant)
		"fir2": kit = Kit.fir(FIR_FAR, 3, 5, variant)
		"tuft_green0": kit = Kit.tuft(Color("#3f7d68"), Color("#8fae62"), 17, 5, 0.022, variant)
		"tuft_green1": kit = Kit.tuft(Color("#3f7d68"), Color("#8fae62"), 7, 3, 0.05, variant)
		"tuft_olive0": kit = Kit.tuft(Color("#8fae62"), Color("#d6d08a"), 17, 5, 0.022, variant)
		"tuft_olive1": kit = Kit.tuft(Color("#8fae62"), Color("#d6d08a"), 7, 3, 0.05, variant)
		"tuft_gold0": kit = Kit.tuft(Color("#c2a050"), Color("#ead9ab"), 15, 5, 0.022, variant)
		"tuft_gold1": kit = Kit.tuft(Color("#c2a050"), Color("#ead9ab"), 7, 3, 0.05, variant)
		"tuft_coral0": kit = Kit.tuft(Color("#b05a46"), Color("#e8825c"), 15, 5, 0.022, variant)
		"tuft_coral1": kit = Kit.tuft(Color("#b05a46"), Color("#e8825c"), 7, 3, 0.05, variant)
		"larch0": kit = Kit.fir(LARCH, 11, 7, variant)
		"larch1": kit = Kit.fir(LARCH, 6, 5, variant)
		"larch2": kit = Kit.fir(LARCH, 3, 5, variant)
		"rock": kit = Kit.rock(Color("#3a5f66") if variant == 0 else Color("#4a6c70"), variant)
		"wall":
			# A stretch of dry wall, 1.5 m along x.
			kit = MeshKit.new()
			Kit.box(kit, Vector3(0, 0.14, 0), Vector3(1.66, 0.46, 0.4), Color("#476468"), Basis.IDENTITY, Kit.BEDDED)
			Kit.box(kit, Vector3(0, 0.4, 0), Vector3(1.68, 0.08, 0.48), Color("#8a9d8c"))
		"crag", "crag_warm", "crag_pale":
			# A rock cut: leaning bedded prisms with broken heads, about 1
			# long (x), 1 high and 1 deep.
			kit = MeshKit.new()
			var rng := RandomNumberGenerator.new()
			rng.seed = 500 + variant
			var tones: Array = CRAGS[kind]
			# Broad shoulders that overlap into one face, a few of them breaking
			# upwards, rubble at their feet.
			var x := -0.52
			while x < 0.46:
				var r := rng.randf_range(0.17, 0.3)
				var tall := rng.randf_range(0.45, 0.8) + (0.4 if rng.randf() < 0.2 else 0.0)
				Kit.prism(kit, Vector3(x + r * 0.4, -0.25, rng.randf_range(-0.2, 0.2)), r, tall + 0.25, rng,
					tones[0] if rng.randf() < 0.55 else tones[1], rng.randf_range(0.65, 0.95), rng.randf_range(0.15, 0.55))
				x += r * 0.7
			for i in 5:
				Kit.prism(kit, Vector3(rng.randf_range(-0.55, 0.55), -0.2, 0.3 + rng.randf() * 0.15), rng.randf_range(0.05, 0.1),
					rng.randf_range(0.2, 0.42), rng, tones[1], 0.35, 1.0)
		"marker":
			kit = MeshKit.new()
			Kit.box(kit, Vector3(0, 0.45, 0), Vector3(0.13, 1.1, 0.13), Color("#10262f"))
			Kit.box(kit, Vector3(0, 0.86, 0), Vector3(0.16, 0.18, 0.16), GOLD, Basis.IDENTITY, Kit.LIT)
		_:
			push_error("unknown kind " + kind)
			return null
	var m := solid()
	return kit.build(func(_n: String) -> Material: return m)


func plant_jobs() -> Array[Callable]:
	_scatter = Scatter.new(_land)
	var s := _scatter
	return [s.verges.bind(0), s.verges.bind(1), s.roadside, s.stands.bind(0), s.stands.bind(1),
		s.stands.bind(2), s.stands.bind(3), s.rocks]


func _massif_material(mat: String) -> Material:
	var c: Array = {"snow": ["#ead9ab", "#8aa6a6"], "rock": ["#5b808a", "#3b5d6a"], "ice": ["#d6e0cc", "#9dbdb8"],
		"moraine": ["#5b808a", "#3b5d6a"], "scree": ["#809b98", "#587880"], "forest": ["#23474f", "#1b3b45"]}[mat]
	return _material("massif", {"lit": Color(c[0]), "shade": Color(c[1]), "foot_colour": Color("#8ca493"),
		"ray": Color("#4f8189") if mat == "ice" else GOLD, "foot_low": 150.0, "foot_high": 750.0, "air": 0.02,
		"rays": 0.3 if mat == "rock" else 0.0, "ray_low": 500.0, "ray_high": 1500.0, "ice": mat == "ice"})


func extras(root: Node3D, _p: Planting) -> void:
	var mats := {}
	var material := func(name: String) -> Material:
		if not mats.has(name):
			mats[name] = _massif_material(name)
		return mats[name]
	# [x, z, height, radius, snow, seed, ridges, fall, glacier bearing?]
	for e: Array in [
			# Behind the col: the great horn with its glacier, two companions.
			[-1000.0, -5200.0, 2100.0, 2000.0, 0.42, 3, 8, 1.1, PI * 0.93], [900.0, -5600.0, 1800.0, 1400.0, 0.4, 8, 6, 1.25],
			[-3000.0, -4900.0, 1500.0, 1600.0, 0.4, 12, 7, 0.9], [2500.0, -4600.0, 1550.0, 1500.0, 0.42, 15, 9, 0.8],
			[3700.0, -2400.0, 2200.0, 1700.0, 0.4, 21, 8, 1.0], [-3900.0, -1800.0, 2100.0, 1900.0, 0.42, 27, 7, 0.9],
			# Across the valley, for the legs that look south.
			[-1800.0, 5200.0, 1500.0, 1500.0, 0.34, 31, 8, 1.1, 0.0], [900.0, 5600.0, 1800.0, 1400.0, 0.3, 33, 6, 1.25],
			[3600.0, 1600.0, 1900.0, 1600.0, 0.4, 37, 9, 0.8], [-3800.0, 1900.0, 1800.0, 1700.0, 0.4, 41, 7, 1.0]]:
		var spec := {"pos": Vector3(e[0], -60.0, e[1]), "height": e[2], "radius": e[3], "snow": e[4], "seed": e[5],
			"ridges": e[6], "fall": e[7], "forest": 0.74}
		if e.size() > 8:
			spec["glacier"] = e[8]
			spec["glacier_form"] = "tongue"
		Massif.build(root, spec, material)
	Landmarks.build(root, _land, solid(), _material("solid", {"haze_max": 0.12, "mist_amount": 0.0, "fade_near": 0.0, "sway": 0.0}),
		_material("ribbon", {"colour": Color("#ffe6a0"), "haze_max": 0.08, "mist_amount": 0.0}),
		_material("ribbon", {"colour": Color("#10303a"), "drop": 1.0, "haze_max": 0.5}))
