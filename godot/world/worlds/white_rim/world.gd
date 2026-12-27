extends World
## White Rim Road: a canyon lap after the Canyonlands road of that name. Off
## the mesa's brink, down the red wall on a cut shelf, out along the white
## bench over the basin, and back up the same layers.
##
## Value plan: a deep blue sky, red rock in the middle values, the White Rim and
## the domes the lights, the basin's violet the far dark.

const Shelf := preload("shelf.gd")
const Wall := preload("wall.gd")
const Climb := preload("climb.gd")
const Kit := preload("../../kits/poster/kit.gd")
const Land := preload("land.gd")
const Ground := preload("terrain.gd")
const Landmarks := preload("landmarks.gd")
const Props := preload("props.gd")
const Scatter := preload("scatter.gd")
var SHADERS := World.root().path_join("worlds/white_rim/shaders") + "/"

const PANEL_COLOUR := "#241018"  ## the app's panels over this world (world.json)
## The foot of the first descent lies at the east end of the road, the junction with the
## Shafer Trail and Potash Road: 38.459278, -109.79472, by Wikipedia's "White Rim Road" alone.
const ANCHOR := {"place": "White Rim Road, Canyonlands", "lat": 38.46065, "lon": -109.78495}
const SUN_AZIMUTH := 108.0  ## at the start; clock_keys() moves it
const SUN_ELEVATION := 23.0
## Where the world's picture is taken: the gooseneck, whole. tools/make_pictures.gd
## draws it in the morning light; the committed one is at noon (minute 32).
const PICTURE_AT := 7850.0

var _land: Land
var _painted: Array[ShaderMaterial] = []  ## what the hour repaints
var _sky: ShaderMaterial
var _solid: ShaderMaterial
var _rock: ShaderMaterial


static func _to_sun(azimuth: float, elevation: float) -> Vector3:
	var az := deg_to_rad(azimuth)
	var el := deg_to_rad(elevation)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	m.set_shader_parameter("light_dir", _to_sun(SUN_AZIMUTH, SUN_ELEVATION))
	for k: String in params:
		m.set_shader_parameter(k, params[k])
	_painted.append(m)
	return m


func land_rules() -> Dictionary:
	var rules := super.land_rules()
	rules.merge({"own_relief": true, "ridges": []}, true)
	return rules


## The canyon goes on: the river and the buttes well beyond the road.
func map_bounds(road: Rect2) -> Rect2:
	return road.grow(1800.0)


func make_land(route: Route) -> Landscape:
	_land = Land.new(route, land_rules())
	return _land


func make_terrain(land: Landscape) -> Terrain:
	return Ground.new(land, self)


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#fff0d8")},
		"fog": {"colour": Color.WHITE, "begin": 1000.0, "end": 9000.0, "curve": 1.0, "max": 0.0, "scatter": 0.0},
		"fov": 62.0,
		"vista": {"brink": 0.7, "drop": 0.55, "foot": 0.4, "rim": 0.3, "hogback": 0.9, "climb": 0.4},
	}


## At the brink and along the lip of the overlook the eye rises a little and
## looks a little towards what lies below, then settles back (geo.json
## "lift" says where and how much).
func camera(s: float, eye: Vector3, target: Vector3) -> Array:
	if OS.has_environment("WHITE_RIM_NO_LIFT"):
		return [eye, target]
	var at := fposmod(s, _land.route.length)
	for e: Array in _land.geo.lift:
		var w := smoothstep(e[0], e[1], at) * (1.0 - smoothstep(e[2], e[3], at))
		if w <= 0.0:
			continue
		var look := target - eye
		var to := Vector2(e[6], e[7]) - Vector2(eye.x, eye.z)
		var lean: float = e[5]
		look = look.rotated(Vector3.UP, -clampf(Vector2(look.x, look.z).angle_to(to), -lean, lean) * w)
		var up := Vector3(0, float(e[4]) * w, 0)
		# The head tips down with the rise, so that the rider keeps his place.
		return [eye + up, eye + up + look - up * 0.7]
	return [eye, target]


## A little higher than elsewhere, to see over the rim into the basin.
func camera_rig() -> Dictionary:
	return {"height": 3.4, "distance": 5.6, "turn": 0.3}


## The day turns over the lap: a clear morning with shade still in the gorge,
## a high white noon at the river, and a low western sun on the climb home while
## the shadow comes up the gorge behind. Red stays red; there is no blue hour.
func clock_keys() -> Array:
	return [
		_hour(0.0, 108.0, 23.0, "#ffe9c8", ["#3d6c9e", "#83b0c8", "#f3e2c4", "#b09aa2"],
				Color(1.04, 0.96, 0.87), Color(0.71, 0.66, 0.79), Color(0.53, 0.48, 0.66), Color("#b4b2c6"), -225.0,
				Color(0.78, 0.69, 0.84), Color(1.1, 1.05, 1.0), 0.95),
		_hour(32.0, 178.0, 56.0, "#fffaf0", ["#23558c", "#5f9ac2", "#dfe0d4", "#a3939e"],
				Color(1.0, 0.98, 0.95), Color(0.78, 0.69, 0.74), Color(0.61, 0.50, 0.62), Color("#a9aec2"), -400.0,
				Color(0.78, 0.69, 0.84), Color(1.0, 1.0, 1.0), 1.0),
		_hour(72.0, 246.0, 15.0, "#ffc98a", ["#31527f", "#8a8fae", "#f6c78e", "#b0838a"],
				Color(1.13, 0.90, 0.70), Color(0.69, 0.55, 0.68), Color(0.51, 0.40, 0.59), Color("#c49a98"), -150.0,
				Color(0.90, 0.73, 0.72), Color(1.6, 1.28, 1.1), 0.95),
	]


static func _hour(minute: float, azimuth: float, elevation: float, sun: String, sky: Array, light: Color,
		shade: Color, deep: Color, haze: Color, shadow: float, shadow_tint: Color, bounce: Color,
		water: float) -> Dictionary:
	return {"minute": minute, "sun": {"azimuth": azimuth, "elevation": elevation, "colour": Color(sun)},
		"top": Color(sky[0]), "middle": Color(sky[1]), "horizon": Color(sky[2]), "below": Color(sky[3]),
		"light": light, "shade": shade, "deep": deep, "haze": haze, "shadow": shadow,
		"shadow_tint": shadow_tint, "bounce": bounce, "water": water}


func apply_clock(state: Dictionary) -> void:
	var to_sun := _to_sun(state.sun.azimuth, state.sun.elevation)
	for m: ShaderMaterial in _painted + ([_solid] if _solid else []):
		# The far mountains keep their own light: snow is never a silhouette.
		if not m.has_meta("far"):
			m.set_shader_parameter("light_dir", to_sun)
		for k: Array in [["light_tint", state.light], ["shade_tint", state.shade],
				["deep_tint", state.deep], ["haze_colour", state.haze], ["shadow_level", state.shadow], ["shadow_tint", state.shadow_tint],
				["bounce", Vector3(state.bounce.r, state.bounce.g, state.bounce.b)],
				["reflected", state.middle.lerp(state.horizon, 0.2)], ["glow", state.water]]:
			m.set_shader_parameter(k[0], k[1])
	if _sky:
		for k: String in ["top", "middle", "horizon", "below"]:
			_sky.set_shader_parameter(k, state[k])
		_sky.set_shader_parameter("to_sun", to_sun)


func sky_material() -> Material:
	var m := ShaderMaterial.new()
	_sky = m
	m.shader = load(World.root().path_join("kits/poster/shaders/sky.gdshader"))
	var bars: Array[Vector4] = []
	for c: Array in [[-42.0, 11.0, 5.0, 0.32], [-39.0, 11.9, 2.6, 0.3], [58.0, 9.0, 7.0, 0.35], [63.0, 9.9, 3.0, 0.3],
			[104.0, 13.0, 4.0, 0.3], [101.0, 13.8, 2.0, 0.26], [-120.0, 8.0, 7.0, 0.35], [-113.0, 8.9, 3.0, 0.3],
			[170.0, 10.0, 5.0, 0.3], [22.0, 15.0, 3.5, 0.3], [25.0, 15.8, 1.8, 0.26], [-78.0, 14.0, 4.0, 0.3]]:
		bars.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]), deg_to_rad(c[3])))
	for k: Array in [["top", Color("#2b5c96")], ["middle", Color("#6ea3c8")], ["horizon", Color("#e8dcc4")],
			["below", Color("#a98f98")], ["sun", Color("#fff3d0")], ["cloud", Color("#e6e3d8")],
			["to_sun", _to_sun(SUN_AZIMUTH, SUN_ELEVATION)], ["bars", bars], ["bar_count", bars.size()]]:
		m.set_shader_parameter(k[0], k[1])
	return m


## The rock shader is dear, and the engine orders by depth only in slabs of
## hundreds of metres: these say what of the rock is drawn before what, so that
## what is hidden is mostly never shaded (lower first; all else is 0). The
## cliffs beside the road hide the most; the ground lies behind them; the cut
## shelf dives under the ground. It costs nothing to look at, but where two of
## them lie exactly in one surface the later now wins. Where the ground is what
## hides the cliffs (the overlook, about 7.5 km) this order costs a little.
const CLIFFS_DRAWN := -1
const GROUND_DRAWN := 1
const SHELF_DRAWN := 2


func _rock_drawn(order: int) -> ShaderMaterial:
	var m := _material("rock")
	m.render_priority = order
	return m


func ground_material(_l: Landscape) -> Material:
	return _rock_drawn(GROUND_DRAWN)


func road_material(_surface: int) -> Material:
	return _material("road")


func water_material() -> Material:
	return null


func ridge_material(_layer: int) -> Material:
	return null


## The lead car of a race's start: a pick-up.
func lead_car_style() -> Dictionary:
	return {"kind": "pickup", "paint": Color("#2f8f8a"), "roof": Color("#efe6d2")}


## A race's gantries: rusted pipe, as of the old workings on the bench.
func gantry_style() -> Dictionary:
	return {"form": "steel", "linear": false,
		"post": Color("#9a5136"), "beam": Color("#9a5136"), "board": Color("#3a1c1c"),
		"dark": Color("#2a1416"), "light": Color("#f4ead2"), "letters": Color("#f4ead2"), "red": Color("#e8432c")}

## The plants' paint, but for the fade at the eye, and in the hour's light.
func gantry_material() -> Material:
	var mat: ShaderMaterial = _plants().duplicate()
	mat.set_shader_parameter("fade_near", 0.0)
	mat.set_shader_parameter("sway", 0.0)
	_painted.append(mat)
	return mat


func rider_material(part: String) -> Material:
	if part == "shadow":
		var s := ShaderMaterial.new()
		s.shader = load(World.root().path_join("kits/poster/shaders/shadow.gdshader"))
		s.set_shader_parameter("colour", Color("#3a1620"))
		s.set_shader_parameter("strength", 0.5)
		return s
	var colours := {"frame": "#f0e4c8", "black": "#161014", "shorts": "#1d1c28", "jersey": RiderLooks.OWN_IN.white_rim,
		"stripe": "#f0e4c8", "skin": "#d9a283", "helmet": "#f4ead2", "shoe": "#ece6d8", "rim": "#6b5a60"}
	return _material("flat", {"albedo": Color(colours[part]), "air": 0.0})


## For tools/check_ground.gd: what is solid beside the terrain.
func solids(land: Landscape) -> Array:
	return Shelf.pieces(land) + Climb.pieces(land, true)


## The plants' material: kits/poster's, in this world's light and air.
func _plants() -> Material:
	if not _solid:
		_solid = ShaderMaterial.new()
		_solid.shader = load(World.root().path_join("kits/poster/shaders/solid.gdshader"))
		for k: Array in [["light_dir", _to_sun(SUN_AZIMUTH, SUN_ELEVATION)], ["haze_colour", Color("#ada8bd")],
				["haze_far", 6000.0], ["mist_amount", 0.0], ["shade_tint", Color(0.82, 0.72, 0.76)]]:
			_solid.set_shader_parameter(k[0], k[1])
	return _solid


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	var mat := _plants()
	if kind in ["talus", "rubble", "grit"]:
		return _stone(variant)
	match kind:
		"blackbrush": kit = Props.bush(Color("#5f5a3a"), Color("#a69a66"), 130, variant)
		"silver": kit = Props.bush(Color("#8c9077"), Color("#c4c6a6"), 150, variant)
		"brush_far": kit = Props.bush(Color("#55492f"), Color("#857a55"), 9, variant)
		"grass": kit = Kit.tuft(Color("#d0a152"), Color("#f2d488"), 17, variant)
		"yucca": kit = Props.yucca(variant)
		"juniper": kit = Props.juniper(variant)
		"block", "block_far", "pale", "pebble":
			if not _rock:
				_rock = _material("rock")
			mat = _rock
			if kind == "pale":
				kit = Props.plate(Props.PALE, variant)
			else:
				kit = Props.block(Props.ROCK, 0.55 if kind == "pebble" else 0.72, variant + (2 if kind == "block_far" else 0))
		_:
			push_error("unknown kind " + kind)
			return null
	return kit.build(func(_n: String) -> Material: return mat)


## A fallen block of the wall's own rock, one metre long: planted at every size.
func _stone(variant: int) -> Mesh:
	if not _rock:
		_rock = _material("rock")
	var made := Wall.slab(Vector3.ZERO, Vector3.ONE, variant * 1.9, 0.0, 0.8 + 0.2 * variant)
	var v: PackedVector3Array = made[0]
	var uv := PackedVector2Array()
	for q in v:
		uv.append(Vector2((q.x + q.z) * 3.0 + variant * 7.0, 1.6 + q.y))
	var nor := PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	# COLOR.b a touch: a stone lying loose (rock.gdshader).
	var col := PackedColorArray()
	for c: Color in made[2]:
		col.append(Color(c.r, c.g, 0.06, c.a))
	var mesh := Ground._mesh(v, nor, col, uv, made[1])
	mesh.surface_set_material(0, _rock)
	return mesh


## Cheaper levels leave out the grit and thin the small stones.
func quality_rules(quality: String) -> Dictionary:
	if quality != "igpu":
		return {}
	return {"drop": ["grit"], "keep": {"rubble": 0.6}}


func extras(root: Node3D, _p: Planting) -> void:
	var far := _material("flat", {"air": 0.35, "haze_far": 30000.0, "light_dir": Vector3(-0.4, 0.8, 0.0)})
	far.set_meta("far", true)
	Landmarks.build(root, _land, _material("rock"), _rock_drawn(CLIFFS_DRAWN), _rock_drawn(SHELF_DRAWN), far,
			_material("water", {"haze_far": 30000.0}))
	var paintings: Array = Climb.paintings(_land)
	for m: ShaderMaterial in _painted:
		m.set_shader_parameter("painted_at", paintings[0])
		m.set_shader_parameter("painted_kind", paintings[1])
		m.set_shader_parameter("painted_heading", paintings[2])
		m.set_shader_parameter("painted_count", paintings[1].size())


func plant(p: Planting) -> void:
	Scatter.new(_land).plant(p)
