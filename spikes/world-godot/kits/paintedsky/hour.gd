extends RefCounted
## The painted sky over an hour's ride: fair weather, a bank of cloud coming
## over, then a clearing into low golden light. A world returns `keys()` from
## clock_keys() and passes each state to `apply()` with all its materials.


static func keys(azimuth: float, elevation: float, fog: Color) -> Array:
	return [
		_key(0.0, azimuth, elevation, Color("#fff0cc"), fog, Color.WHITE, 0.0, 0.0, Color.WHITE),
		_key(24.0, azimuth + 16.0, elevation - 6.0, Color("#dde4ee"), fog.lerp(Color("#8b98a6"), 0.6),
				Color(0.9, 0.93, 0.98), 0.75, 1.0, Color(0.8, 0.83, 0.9)),
		_key(52.0, azimuth + 36.0, elevation - 20.0, Color("#ffd69a"), fog.lerp(Color("#c4a892"), 0.6),
				Color(1.13, 0.98, 0.8), 0.1, 0.35, Color(1.12, 0.95, 0.8)),
	]


static func _key(minute: float, azimuth: float, elevation: float, sun: Color, fog: Color, light: Color,
		overcast: float, cover: float, cloud: Color) -> Dictionary:
	return {"minute": minute, "sun": {"azimuth": azimuth, "elevation": elevation, "colour": sun}, "fog": fog,
		"light": light, "overcast": overcast, "cover": cover, "cloud": cloud}


static func to_sun(sun: Dictionary) -> Vector3:
	var az := deg_to_rad(float(sun.azimuth))
	var el := deg_to_rad(float(sun.elevation))
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


static func apply(materials: Array, state: Dictionary) -> void:
	var sun := to_sun(state.sun)
	for m: ShaderMaterial in materials:
		m.set_shader_parameter("light_tint", state.light)
		m.set_shader_parameter("overcast", state.overcast)
		m.set_shader_parameter("cover", state.cover)
		m.set_shader_parameter("cloud_tint", state.cloud)
		m.set_shader_parameter("to_sun", sun)
