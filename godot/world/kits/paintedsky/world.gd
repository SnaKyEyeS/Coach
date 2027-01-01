extends World
## What every painted-sky world does the same way: the painted materials by the
## surface names of the meshes, the sky, the hour's weather over the ride and the
## rider's paint. A world gives its ramps, solids and sky colours, and its
## settings() give the sun and the fog.

const Hour := preload("hour.gd")

var _materials := {}
var _painted: Array = []  # every painted material, for the hour
var _sky: ShaderMaterial


func _shader_dir() -> String:
	return World.root().path_join("kits/paintedsky/shaders") + "/"


func clock_keys() -> Array:
	var given := settings("")
	return Hour.keys(given.sun.azimuth, given.sun.elevation, given.fog.colour)


func apply_clock(state: Dictionary) -> void:
	Hour.apply(_painted, state)


func _to_sun() -> Vector3:
	var sun: Dictionary = settings("").sun
	return sun_direction(sun.azimuth, sun.elevation)


# --- materials -------------------------------------------------------------

func _material(shader: String, params := {}) -> ShaderMaterial:
	var m := super(shader, params)
	_painted.append(m)
	return m


## [RAMPS, SWAY] of the world: the surfaces painted as foliage, name -> four
## colours, and how far each sways.
func _ramps() -> Array:
	return [{}, {}]


## Name -> [colour, stroke strength] of the other surfaces.
func _solids() -> Dictionary:
	return {}


## What a world's solid surface of `name` has beyond its colour and strokes.
func _dress(_m: ShaderMaterial, _name: String) -> void:
	pass


## The material of the surface `name`.
func part(name: String) -> Material:
	if _materials.has(name):
		return _materials[name]
	var m: ShaderMaterial
	var ramps: Dictionary = _ramps()[0]
	if ramps.has(name):
		var params := {"sway": _ramps()[1][name]}
		for i in 4:
			params["c%d" % i] = Color(ramps[name][i])
		m = _material("foliage", params)
	else:
		var d: Array = _solids().get(name, ["#ff00ff", 0.0])
		m = _material("solid", {"albedo": Color(d[0]), "strokes": d[1], "to_sun": _to_sun()})
		_dress(m, name)
		if name.begins_with("flower"):
			m.set_shader_parameter("shade", Color(0.92, 0.92, 0.95))
	_materials[name] = m
	return m


## The material of a surface of a planted mesh: the same, but it fades.
func planted(name: String) -> Material:
	if _ramps()[0].has(name):
		return part(name)
	var key := "planted_" + name
	if not _materials.has(key):
		var m: ShaderMaterial = part(name).duplicate()
		m.shader = load(SHADERS + "solid_planted.gdshader")
		_materials[key] = m
		_painted.append(m)
	return _materials[key]


## {uniform: colour} of the sky, which the water reflects.
func _sky_colours() -> Dictionary:
	return {}


## One sky, asked for by core and by extras (which paints the clouds into it),
## in either order.
func sky_material() -> Material:
	if not _sky:
		_sky = _material("sky", _sky_colours())
	return _sky


func gantry_material() -> Material:
	return _material("solid", {"albedo": Color.WHITE, "strokes": 0.1, "to_sun": _to_sun()})


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#1d1a10"), "strength": 0.55})
	var colours := {"frame": "#e8e2d0", "black": "#1f1e1c", "shorts": "#23252a", "jersey": RiderLooks.OWN_IN[id],
		"stripe": "#f0e6cc", "skin": "#d39a76", "helmet": "#eee6d0", "shoe": "#e8e4d8", "rim": "#b9b6a8"}
	return _material("solid", {"albedo": Color(colours[name]), "strokes": 0.06, "to_sun": _to_sun(),
		"stroke_scale": Vector3(0.12, 0.05, 0.12)})


func plant(p: Planting) -> void:
	for job in plant_jobs():
		job.call(p)
