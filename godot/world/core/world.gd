class_name World
extends RefCounted
## The contract of a world. A world lives in res://worlds/<id>/, its `world.gd`
## extends this class, and it needs nothing outside its directory but core/.
## See README.md.

var id := ""
var route_override := ""  ## a route file from outside, instead of the world's
## The ride's minutes, set by the view before every update(). What update() moves
## with time goes by this and never by the machine's clock: a still of one moment
## of a ride (this and where the rider is) then shows it in the same place.
var minutes := 0.0
## Where _material() finds a shader, with the slash: _shader_dir()'s.
var SHADERS := _shader_dir()
var _solid: ShaderMaterial  ## solid()'s, once made


## The directory this whole thing lives in, wherever a host has put it.
static func root() -> String:
	var script: Script = World
	return script.resource_path.get_base_dir().get_base_dir()


static func load_world(p_id: String) -> World:
	var path := root().path_join("worlds/%s/world.gd" % p_id)
	var script: GDScript = load(path) if ResourceLoader.exists(path) else null
	if not script or not script.can_instantiate():
		return null
	var w: World = script.new()
	w.id = p_id
	return w


## The worlds present, in name order.
static func ids() -> PackedStringArray:
	var out := PackedStringArray()
	var worlds := root().path_join("worlds")
	for d in DirAccess.get_directories_at(worlds):
		if FileAccess.file_exists(worlds.path_join(d).path_join("world.gd")):
			out.append(d)
	out.sort()
	return out


## The direction towards a sun at `azimuth` (degrees, as on a compass, north
## being -z) and `elevation` (degrees).
static func sun_direction(azimuth: float, elevation: float) -> Vector3:
	var az := deg_to_rad(azimuth)
	var el := deg_to_rad(elevation)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


## For sky shaders' cloud bars and lines: rows of [azimuth, elevation, half
## length, a fourth number], in degrees; the fourth too where
## `fourth_in_degrees`.
static func sky_marks(rows: Array, fourth_in_degrees := true) -> Array[Vector4]:
	var marks: Array[Vector4] = []
	for c: Array in rows:
		marks.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]),
			deg_to_rad(c[3]) if fourth_in_degrees else c[3]))
	return marks


## The folder of the shaders this world paints with, its own or its kit's.
func _shader_dir() -> String:
	return ""


## What every material of _material() is given, unless it names its own.
func _shader_defaults() -> Dictionary:
	return {}


## A material of a shader: a name in SHADERS, or a whole path.
func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(shader if shader.is_absolute_path() else SHADERS + shader + ".gdshader")
	var all := _shader_defaults()
	all.merge(params, true)
	for k: String in all:
		m.set_shader_parameter(k, all[k])
	return m


## The one material of the "solid" shader that the built things share.
func solid() -> ShaderMaterial:
	if not _solid:
		_solid = _material("solid", _solid_params())
	return _solid


func _solid_params() -> Dictionary:
	return {}


func dir() -> String:
	return root().path_join("worlds/" + id)


func route_path() -> String:
	return route_override if route_override != "" else dir() + "/route.json"


## What a cheaper tier leaves out, by kind (names may use * and ?), applied
## when the meshes are made: {"drop": [kind], "range": {kind: factor of the
## drawing distance}, "keep": {kind: share of the instances}}.
func quality_rules(_quality: String) -> Dictionary:
	return {}


## The material of the rider's shadow. By default flat and hard-edged in the
## colour and strength of the world's rider_material("shadow"). A kit styles it
## with a shader that includes core/shaders/rider_shadow.gdshaderinc.
func rider_shadow() -> Material:
	var mat := ShaderMaterial.new()
	mat.shader = load(World.root().path_join("core/shaders/rider_shadow.gdshader"))
	var own := rider_material("shadow") as ShaderMaterial
	if own:
		for pair: Array in [["colour", "shadow_colour"], ["strength", "shadow_strength"]]:
			var value: Variant = own.get_shader_parameter(pair[0])
			if value != null:
				mat.set_shader_parameter(pair[1], value)
	return mat


## How much of the rider's shadow shows at `s`: 0 where he is in shade already.
func shadow_amount(_s: float) -> float:
	return 1.0


## Landform rules, read by Landscape and Terrain. Override and merge.
func land_rules() -> Dictionary:
	return {
		"relief": 24.0,  ## height of the random hills, m
		"rise": 20.0,  ## how the far surroundings rise, m
		"valley_slope": 0.036,  ## land falls towards the water; 0 for none
		"bank": 0.12, "banks": {},  ## scenery kind -> roadside bank height, m
		"falls": {},  ## scenery kind -> drop of the land on its view side, m
		"woods": {},  ## scenery kind -> [full, none] woodland distance, m
		"canopy": {},  ## scenery kind -> 0..1 closedness over the road
		"far_wood": 0.22,  ## noise level above which distant land is wooded
		# [radius, crest height, variation] of each distant hill line, m.
		"ridges": [[1750.0, 55.0, 55.0], [2500.0, 105.0, 80.0], [3500.0, 170.0, 120.0], [5000.0, 260.0, 170.0]],
	}


## The land itself. A world whose relief the rules cannot describe returns its
## own Landscape (and Terrain below); everything else reads them.
func make_land(route: Route) -> Landscape:
	return Landscape.new(route, land_rules())


func make_terrain(land: Landscape) -> Terrain:
	return Terrain.new(land, self)


## The camera's three numbers: eye height above the road and distance behind
## the rear wheel (metres, at a 62 degree field of view), and how far the head
## turns to a view (radians). See core/camera.gd; merge over these.
func camera_rig() -> Dictionary:
	return {"height": 2.8, "distance": 5.2, "turn": 0.22}


## A last word on the camera: given the rider's distance and the usual eye and
## target, returns [eye, target].
func camera(_s: float, eye: Vector3, target: Vector3) -> Array:
	return [eye, target]


## Light, air and camera cues. `time` picks a time of day if the world has several.
## Keys: sun {azimuth, elevation, colour}, fog {colour, begin, end, curve, max,
## scatter}, glow, shadows, vista {kind: weight}, river [kinds].
func settings(_time: String) -> Dictionary:
	return {}


func sky_material() -> Material:
	return null


func ground_material(_land: Landscape) -> Material:
	return null


## 0 tarmac, 1 packed earth, 2 cobbles. UV = (m across, m along), COLOR.r canopy.
func road_material(_surface: int) -> Material:
	return null


func water_material() -> Material:
	return null


## Distant hill line `layer`, 0 nearest.
func ridge_material(_layer: int) -> Material:
	return null


func rider_material(_part: String) -> Material:
	return null


## The vegetation and prop kit: the mesh of `kind`, variant 0 or 1.
func mesh(_kind: String, _variant: int) -> Mesh:
	return null


## The scatter rules: what grows where.
func plant(_p: Planting) -> void:
	pass


## `plant` cut into independent jobs, each given its own Planting and run on a
## worker thread: they may read anything but must write nothing shared. The
## default is one job.
func plant_jobs() -> Array[Callable]:
	return [plant]


## For the map (tools/make_maps.gd): the field the ground shader paints at a
## point, as any number that differs from the neighbouring fields'; 0 where it
## paints none. A world that paints fields says here what its shader does.
func map_parcel(_land: Landscape, _x: float, _z: float) -> int:
	return 0


## For the map: what is worth showing around the route's box `road`, both in
## plan x and z (the box's top is its north). Core's land is built in detail to
## 900 m; past that there is only backdrop.
func map_bounds(road: Rect2) -> Rect2:
	return road.grow(850.0)


## For the map: the level of flat land that no mesh shows where it is, because
## it follows the eye; NAN for land that is all meshes.
func map_floor() -> float:
	return NAN


## For the map: the outlines, in plan x and z, of still water that only a
## shader shapes. Water with its own mesh needs nothing here.
func map_ponds(_land: Landscape) -> Array[PackedVector2Array]:
	return []


## The colours and form of a race's gantries here (core/gantry.gd, STYLE, says
## which there are), and the material they are drawn with: one that shows the
## vertex colour, unshaded or painted as the world's built things are.
func gantry_style() -> Dictionary:
	return {}


func gantry_material() -> Material:
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	return mat


## The car that leads a race's neutral start here (core/lead_car.gd): {kind (one
## of LeadCar.KINDS), paint, roof}, the colours as they are seen, and the material
## its body is drawn with: the same manner as the gantries.
func lead_car_style() -> Dictionary:
	return {"kind": "estate", "paint": Color("#b8402e"), "roof": Color("#f0e2bc")}


func lead_car_material() -> Material:
	return gantry_material()


## Landmarks, air effects and anything else.
func extras(_root: Node3D, _p: Planting) -> void:
	pass


## Called every frame with the rider's distance, `minutes` set.
func update(_s: float, _canopy: float) -> void:
	pass


## The light over the ride: two or three states, each {"minute": m, "sun":
## {azimuth, elevation, colour}, "fog": colour, and anything else numeric or
## Color the world wants back}. Empty (the default): the light stands still.
func clock_keys() -> Array:
	return []


## The state between the keys at the current minute; repaint materials here
## (the palette's top steps, `to_sun` uniforms). The core moves its own sun and
## fog colour itself.
func apply_clock(_state: Dictionary) -> void:
	pass


static func clock_state(keys: Array, minute: float) -> Dictionary:
	var i := 0
	while i < keys.size() - 2 and minute > float(keys[i + 1].minute):
		i += 1
	var a: Dictionary = keys[i]
	var b: Dictionary = keys[mini(i + 1, keys.size() - 1)]
	var span := maxf(float(b.minute) - float(a.minute), 0.001)
	return _mix(a, b, smoothstep(0.0, 1.0, (minute - float(a.minute)) / span))


static func _mix(a: Variant, b: Variant, t: float) -> Variant:
	if a is Dictionary:
		var out := {}
		for k: Variant in a:
			out[k] = _mix(a[k], b.get(k, a[k]), t)
		return out
	if a is Color:
		return a.lerp(b, t)
	if a is float or a is int:
		return lerpf(a, b, t)
	return a
