extends World
## The Balcony Road: a shelf cut into warm rock above a deep valley, in the
## flat-poster manner. Every colour below is the colour on screen, before the
## four tones of kits/poster/shaders/solid.gdshader.

const Kit := preload("../../kits/poster/kit.gd")
const Massif := preload("../../kits/mountains/massif.gd")
const Land := preload("land.gd")
const ValleyTerrain := preload("terrain.gd")
const Cliffs := preload("cliffs.gd")
const Scatter := preload("scatter.gd")
const Landmarks := preload("landmarks.gd")
var SHADERS := World.root().path_join("kits/poster/shaders") + "/"

const PANEL_COLOUR := "#2a2236"  ## the app's panels over this world (world.json)
const PICTURE_AT := 5900.0  ## m along the route: the place of picture.webp
## The real place the route is laid at for a ride's positions (world.json).
const ANCHOR := {"place": "Gorges de Daluis, French Alps", "lat": 44.046, "lon": 6.844}
## The named places of the lap, m along the road, for the app's plan of it.
const PLAN_PLACES := [["Gallery", 1200], ["Chapel", 1900], ["Tunnel", 3700], ["Valley head", 6000], ["Forest", 8500], ["Village", 11500]]
const SUN_AZIMUTH := 46.0  ## the disc in the sky, right of where the clock tile stands
const SUN_ELEVATION := 21.0
## The painted light that decides which faces are lit: from the south-east, so
## that the faces of the west wall part into lit ones and shaded ones.
const LIGHT := Vector3(0.5, 0.5, 0.71)

const SWAY_STEP := 2.0

const FIR := Color("#35604c")
const FIR_FAR := Color("#3b5c57")
const TRUNK := Color("#4f3a40")
const LEAF := Color("#2f5446")
const LEAF_LIGHT := Color("#6d9257")
const BLADE := Color("#4f7a4e")
const BLADE_LIGHT := Color("#93a960")

var _land: Land
var _cliffs: Cliffs
var _solid: ShaderMaterial
var _rider_parts: Array[ShaderMaterial] = []
var _birds: Node3D
var _time := 0.0
var _sway := PackedVector3Array()  ## see _make_sway
var _scatter: Scatter  ## held so that the jobs' callables stay alive


func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	var all := {"light_dir": LIGHT.normalized(), "haze_colour": Color("#849ca4"), "haze_near": 180.0,
		"haze_far": 3200.0, "haze_max": 0.86, "mist_colour": Color("#b8adb6"), "mist_amount": 0.3, "mist_top": 70.0}
	all.merge(params, true)
	for k in all:
		m.set_shader_parameter(k, all[k])
	return m


func solid() -> ShaderMaterial:
	if not _solid:
		_solid = _material("solid")
	return _solid


func land_rules() -> Dictionary:
	return {"own_relief": true}


func make_land(route: Route) -> Landscape:
	_land = Land.new(route)
	return _land


func make_terrain(land: Landscape) -> Terrain:
	var t := ValleyTerrain.new(land, self)
	_cliffs = Cliffs.new(land, solid(), _material("fall", {"water": Color("#a9d3d2"), "foam": Color("#f4efdd")}))
	_cliffs.compute()
	t.cliffs = _cliffs
	return t


func settings(_time_name: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#fdefc8")},
		# Distance is painted by the shaders, not by the engine.
		"fog": {"colour": Color.WHITE, "begin": 1000.0, "end": 9000.0, "curve": 1.0, "max": 0.0, "scatter": 0.0},
		"fov": 58.0,
	}


## The core camera frames the rider; this world only turns the head a little
## towards what there is to see, stands towards the wall, and ducks under rock.
## The core damps the heading but not the eye's place, so everything here must
## be continuous along the road: a step shows as a jerk.
func camera(s: float, eye: Vector3, target: Vector3) -> Array:
	var route := _land.route
	if _sway.is_empty():
		_make_sway()
	var f := fposmod(s, route.length) / SWAY_STEP
	var i := int(f)
	var v := _sway[i % _sway.size()].lerp(_sway[(i + 1) % _sway.size()], f - i)
	var lean := v.x
	var inside := v.y
	eye -= route.right(s - 5.0) * (lean * 0.45 + v.z)
	eye.y -= 0.5 * inside
	target.y -= 0.5 * inside
	target = eye + (target - eye).rotated(Vector3.UP, -lean * 0.13)
	return [eye, target]


## Per SWAY_STEP metres: how far to lean (+ to the left of the view side),
## how far under rock, and the step aside from the gallery's pillars.
func _make_sway() -> void:
	var route := _land.route
	var count := int(route.length / SWAY_STEP) + 1
	var raw := PackedVector3Array()
	var seat: Array = _land.marks.viewpoint
	for i in count:
		var s := i * SWAY_STEP
		var graded := _land.graded(s)
		var inside := 1.0 if _land.in_mark("tunnel", s, 6.0) or _land.in_mark("gallery", s, 6.0) else 0.0
		var lean := _land.open_side(s) * (1.0 - graded)
		match _land.zone(s):
			"shelf": lean += 0.75 * graded
			"meadow_north", "pasture": lean += 0.25 * graded
		lean *= 1.0 - inside
		if s > seat[0] - 50.0 and s < seat[1] + 20.0:
			lean += 0.9 * _land.open_side(s)
		var aside := 0.9 * _land.open_side(s) if _land.in_mark("gallery", s, 12.0) else 0.0
		raw.append(Vector3(clampf(lean, -1.0, 1.0), inside, aside))
	# Two box filters over 80 m: every step above becomes a long, soft move.
	var span := int(40.0 / SWAY_STEP)
	for pass_ in 2:
		var soft := PackedVector3Array()
		for i in count:
			var sum := Vector3.ZERO
			for k in range(-span, span + 1):
				sum += raw[posmod(i + k, count)]
			soft.append(sum / (2 * span + 1))
		raw = soft
	_sway = raw


func sky_material() -> Material:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + "sky.gdshader")
	var params := {"top": Color("#27566b"), "middle": Color("#6fa5a8"), "horizon": Color("#efdcae"),
		"below": Color("#aab0ae"), "sun": Color("#fdefc8"), "cloud": Color("#ecd6ae"),
		"to_sun": Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el)), "sun_size": 0.045}
	# Cloud bars, in pairs of unequal length: [azimuth, elevation, half length, half height] in degrees.
	var bars: Array[Vector4] = []
	for c: Array in [[-24.0, 17.5, 9.0, 0.55], [-21.5, 18.8, 4.0, 0.55], [11.0, 13.0, 7.5, 0.5], [13.0, 14.2, 3.2, 0.5],
			[47.0, 11.0, 6.5, 0.45], [78.0, 21.0, 8.0, 0.6], [81.0, 22.5, 3.5, 0.6], [-75.0, 24.0, 7.0, 0.6],
			[150.0, 15.0, 10.0, 0.6], [147.0, 16.4, 4.0, 0.6], [-140.0, 19.0, 9.0, 0.55], [115.0, 9.0, 6.0, 0.4]]:
		bars.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]), deg_to_rad(c[3])))
	params["bar_count"] = bars.size()
	bars.resize(16)
	params["bars"] = bars
	for k in params:
		m.set_shader_parameter(k, params[k])
	return m


func ground_material(_l: Landscape) -> Material:
	return _material("land", {"field_a": Color("#d9ad52"), "field_b": Color("#c48a4e"), "field_c": Color("#b9bc68"),
		"field_d": Color("#86a058"), "hedge": Color("#4d6f4c"), "meadow": Color("#708f57"), "meadow_2": Color("#819c5a"),
		"forest": Color("#3f624f"), "rock": Color("#a9705f"), "rock_2": Color("#bb8069")})


func road_material(_surface: int) -> Material:
	return _material("road", {"surface": Color("#6f6273"), "surface_2": Color("#75677a"), "dust": Color("#93808a"),
		"line": Color("#ead59c")})


func water_material() -> Material:
	return _material("water", {"water": Color("#4f9aa0"), "deep": Color("#478b98"), "streak": Color("#9ccbc4"),
		"shore": Color("#e8d8a8")})


## The lead car of a race's start: a van.
func lead_car_style() -> Dictionary:
	return {"kind": "van", "paint": Color("#efe3c8"), "roof": Color("#c8503c")}


## A race's gantries: painted steel, pale against the rock.
func gantry_style() -> Dictionary:
	return {"form": "steel", "linear": false,
		"post": Color("#ece3d0"), "beam": Color("#ece3d0"), "board": Color("#2b3a4c"),
		"dark": Color("#24303f"), "light": Color("#f6ecd2"), "letters": Color("#f6ecd2"), "red": Color("#e0362a")}

func gantry_material() -> Material:
	return _material("solid", {"sway": 0.0, "fade_near": 0.0})


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#3d2f4c"), "strength": 0.72})
	var colours := {"frame": "#e8e0d0", "black": "#1d2433", "shorts": "#24303f", "jersey": RiderLooks.OWN_IN.balcony_road,
		"stripe": "#f6dc9a", "skin": "#e0a582", "helmet": "#fbeec4", "shoe": "#f1ead8", "rim": "#6b6478"}
	var m := _material("solid", {"albedo": Color(colours[name]), "sway": 0.0, "haze_max": 0.0, "mist_amount": 0.0, "fade_near": 0.0})
	_rider_parts.append(m)
	return m


func update(s: float, _canopy: float) -> void:
	var dark := 1.0 if _land.in_mark("tunnel", s) else 0.0
	for m in _rider_parts:
		m.set_shader_parameter("dim", dark * 0.6)
	if _birds:
		_time = Time.get_ticks_msec() / 1000.0
		for i in _birds.get_child_count():
			var bird: Node3D = _birds.get_child(i)
			# Its circle is that of its place among the three of its home, 14 to 22 m
			# wide: with the flock's count it grew to some 200 m, over the road.
			var k: int = bird.get_meta("turn")
			var a := _time * (0.09 + 0.02 * k) + i * 2.1
			bird.position = bird.get_meta("home") + Vector3(cos(a), 0.12 * sin(a * 2.0), sin(a)) * (14.0 + k * 4.0)


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"fir0": kit = Kit.fir(FIR, TRUNK, 5, 8, variant)
		"fir1": kit = Kit.fir(FIR, TRUNK, 3, 6, variant)
		"fir2": kit = Kit.fir(FIR_FAR, TRUNK, 2, 5, variant)
		"poplar0": kit = Kit.poplar(Color("#4a7250") if variant == 0 else Color("#5b7f4d"), TRUNK, variant)
		"shrub0": kit = Kit.shrub(LEAF, LEAF_LIGHT, 5, variant, 2)
		"shrub1": kit = Kit.shrub(LEAF, LEAF_LIGHT, 2, variant)
		"tuft": kit = Kit.tuft(BLADE, BLADE_LIGHT, 11, variant)
		"tuft_dark": kit = Kit.tuft(Color("#2f5446"), BLADE, 10, variant)
		"flower_cream": kit = Kit.flowers(Color("#fbefc9"), BLADE, 9, variant)
		"flower_orange": kit = Kit.flowers(Color("#f3a455"), BLADE, 8, variant)
		"flower_coral": kit = Kit.flowers(Color("#e0675c"), BLADE, 7, variant)
		"tree": kit = Kit.round_tree(LEAF, LEAF_LIGHT, TRUNK, variant)
		"stone": kit = Kit.stone(Color("#f1dfba"))
		"fence":
			# Three metres of post and rail along x.
			kit = MeshKit.new()
			for x: float in [-1.45, 0.0]:
				kit.box(Kit.S, Vector3(x, 0.32, 0), Vector3(0.14, 1.05, 0.14), Color("#e6d0a6"))
			for y: float in [0.45, 0.72]:
				kit.box(Kit.S, Vector3(0, y, 0), Vector3(3.0, 0.09, 0.06), Color("#c9a87e"))
		"boulder": kit = Kit.boulder(Color("#a9766a") if variant == 0 else Color("#b79a8a"), variant)
		"wall":
			# Three metres of dry stone along x, its coping pale.
			kit = MeshKit.new()
			kit.box(Kit.S, Vector3(0, -0.12, 0), Vector3(3.05, 0.6, 0.4), Color("#a8897c"))
			kit.box(Kit.S, Vector3(0, 0.22, 0), Vector3(3.08, 0.09, 0.48), Color("#c9b194"))
	var m := solid()
	return kit.build(func(_n: String) -> Material: return m)


func plant_jobs() -> Array[Callable]:
	_scatter = Scatter.new(_land, _cliffs)
	var s := _scatter
	return [s.verges, s.faces, s.woods.bind(0), s.woods.bind(1), s.woods.bind(2), s.floor_of_valley, s.stones,
		s.roadsides.bind(0), s.roadsides.bind(1)]


func extras(root: Node3D, _p: Planting) -> void:
	_mountains(root)
	Landmarks.build(root, _land, _cliffs, solid())
	_add_birds(root)


func _massif_material(mat: String) -> Material:
	var colours: Array = {"snow": ["#f5e8cf", "#bcb6cc", "#aaa5c2"], "rock": ["#a1919f", "#7d7496", "#6c688b"],
		"ice": ["#d5ece8", "#b0d3da", "#6fa1b8"], "moraine": ["#a59aa8", "#877d99", "#76708c"],
		"scree": ["#cbb7ad", "#a99ba8", "#948aa0"], "forest": ["#5f7f7a", "#506e70", "#476167"],
		"hill": ["#718d7c", "#5e7b76", "#557070"]}[mat]
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + "massif.gdshader")
	for e: Array in [["lit", Color(colours[0])], ["shade", Color(colours[1])], ["deep", Color(colours[2])],
			["foot_colour", Color("#b7abb0")], ["light_dir", Vector3(-0.55, 0.45, 0.7).normalized()],
			["foot_low", 0.0 if mat == "hill" else 40.0], ["foot_high", 200.0 if mat == "hill" else 700.0],
			["air", 0.3 if mat == "hill" else 0.1], ["ice", mat == "ice"], ["band_colour", Color("#e9dcc0")],
			["band_low", 1e9 if mat == "hill" else 430.0], ["band_high", 1e9 if mat == "hill" else 690.0]]:
		m.set_shader_parameter(e[0], e[1])
	return m


func _mountains(root: Node3D) -> void:
	var mats := {}
	var material := func(name: String) -> Material:
		if not mats.has(name):
			mats[name] = _massif_material(name)
		return mats[name]
	# [x, z, height, radius, snow, seed, ridges, fall, glacier?]. No two summits
	# alike: a sharp horn, a broad snow dome, a long double crest, rock teeth.
	var list := [
		# The head of the valley: the great one with its glacier, right of
		# centre; a horn and a dome beside it.
		# A broad shoulder with the ice, a single sharp horn, a long snow dome,
		# low rock teeth: no two summits of one height or one shape.
		[900.0, -9300.0, 2050.0, 1950.0, 0.5, 11, 8, 0.82, PI], [-450.0, -8700.0, 1650.0, 850.0, 0.3, 3, 4, 1.35],
		[2400.0, -9000.0, 1150.0, 1600.0, 0.7, 5, 9, 0.55], [-1500.0, -9500.0, 1000.0, 1700.0, 0.62, 13, 10, 0.6],
		[3500.0, -9300.0, 1700.0, 900.0, 0.36, 7, 5, 1.2], [4200.0, -8500.0, 900.0, 1300.0, 0.18, 9, 11, 0.8],
		[-2700.0, -8100.0, 1250.0, 1300.0, 0.42, 19, 7, 0.9], [4200.0, -6700.0, 760.0, 1500.0, 0.12, 23, 9, 0.65],
		# Around the sides and behind.
		[-3100.0, -2600.0, 1000.0, 1300.0, 0.3, 31, 7, 1.0], [2900.0, -2300.0, 1050.0, 1200.0, 0.32, 37, 6, 1.2],
		[3000.0, 300.0, 950.0, 1300.0, 0.25, 41, 9, 0.75], [-2900.0, 1300.0, 900.0, 1200.0, 0.2, 43, 7, 1.0],
		[200.0, 4600.0, 1800.0, 1600.0, 0.45, 47, 8, 1.05, 0.0], [-700.0, 4300.0, 1250.0, 800.0, 0.3, 49, 5, 1.3],
		[-1900.0, 3600.0, 1150.0, 1400.0, 0.5, 53, 10, 0.68], [2100.0, 3700.0, 1400.0, 1200.0, 0.38, 59, 6, 1.15],
	]
	for e: Array in list:
		var spec := {"pos": Vector3(e[0], -10.0, e[1]), "height": e[2], "radius": e[3], "snow": e[4], "seed": e[5],
			"ridges": e[6], "fall": e[7], "scree": true, "forest": clampf(1.0 - 520.0 / e[2], 0.62, 0.8)}
		if e.size() > 8:
			spec["glacier"] = e[8]
			spec["glacier_form"] = "tongue"
		Massif.build(root, spec, material)
	# Wooded foothills closing the floor of the valley, before the range.
	var hill := {}
	var wooded := func(name: String) -> Material:
		if not hill.has(name):
			hill[name] = _massif_material("hill")
		return hill[name]
	for e: Array in [[-350.0, -6300.0, 420.0, 800.0, 61], [620.0, -6700.0, 560.0, 900.0, 67], [-1200.0, -5900.0, 520.0, 850.0, 71],
			[1500.0, -6100.0, 470.0, 800.0, 73]]:
		Massif.build(root, {"pos": Vector3(e[0], -10.0, e[1]), "height": e[2], "radius": e[3], "snow": 0.0, "seed": e[4]}, wooded)


func _add_birds(root: Node3D) -> void:
	_birds = Node3D.new()
	root.add_child(_birds)
	var m := solid()
	var mesh := Kit.bird(Color("#2c3147")).build(func(_n: String) -> Material: return m)
	var route := _land.route
	var s := 90.0
	while s < route.length:
		var out := route.right(s) * _land.open_side(s)
		for i in 3:
			var bird := MeshInstance3D.new()
			bird.mesh = mesh
			var home := route.point(s) + route.forward(s) * (90.0 + i * 16.0) + out * (90.0 + i * 11.0) + Vector3(0, i * 3.5 - 4.0, 0)
			# Out over the valley only: never where another stretch of road passes.
			if route.nearest(home.x, home.z, 80.0)[0] < 70.0:
				bird.free()
				continue
			bird.set_meta("home", home)
			bird.set_meta("turn", i)
			bird.position = home
			bird.scale = Vector3.ONE * (3.0 - i * 0.5)
			_birds.add_child(bird)
		s += 520.0
