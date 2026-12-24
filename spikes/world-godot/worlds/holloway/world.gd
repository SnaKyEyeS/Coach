extends World
## The Holloway: a sunken Flemish lane in deep summer, roofed with leaves,
## opening now and then onto a valley. Painted, not lit: every colour below is
## the colour on screen.

const Kit := preload("res://kits/leafpaint/kit.gd")
const SHADERS := "res://kits/leafpaint/shaders/"

const RAMPS := {
	"leaf": ["#0d251c", "#1b4029", "#2c6034", "#4a8638", "#8fb443", "#d9e274"],
	"puff": ["#2c5540", "#3a6a44", "#4c7f48", "#66954c", "#8aae58", "#b4c86c"],
	"grass": ["#14321f", "#255231", "#3c7236", "#5f9639", "#94b846", "#d2dc72"],
	"fern": ["#102c1d", "#1d472b", "#2f6632", "#4b8a37", "#74a83f", "#b6cc58"],
}
const SUN_AZIMUTH := 95.0
const SUN_ELEVATION := 32.0

## The roof of the lane in cross-section: metres from the centre, above the road.
const ARCH := [
	Vector2(3.0, 0.9), Vector2(3.5, 2.1), Vector2(4.1, 3.3), Vector2(4.2, 4.7),
	Vector2(3.4, 5.8), Vector2(2.2, 6.5), Vector2(0.8, 6.9),
]

var _materials := {}
var _rider_parts: Array[ShaderMaterial] = []
var _noise := FastNoiseLite.new()


func land_rules() -> Dictionary:
	var rules := super()
	rules.merge({
		"relief": 30.0, "rise": 30.0, "bank": 0.3,
		"banks": {"tunnel": 1.3, "sunken": 3.0, "opening": 0.7},
		"falls": {"opening": 17.0},
		"woods": {"tunnel": [26.0, 48.0], "sunken": [45.0, 80.0]},
		"canopy": {"tunnel": 1.0, "sunken": 1.0},
		"far_wood": 0.2,
		"ridges": [[1700.0, 50.0, 55.0], [2400.0, 100.0, 85.0], [3300.0, 165.0, 120.0], [4700.0, 250.0, 170.0]],
	}, true)
	return rules


func settings(_time: String) -> Dictionary:
	return {
		"sun": {"azimuth": SUN_AZIMUTH, "elevation": SUN_ELEVATION, "colour": Color("#fdf3c4")},
		"fog": {"colour": Color("#bcdcc4"), "begin": 25.0, "end": 1900.0, "curve": 0.55, "max": 0.78, "scatter": 0.35},
		"glow": 0.35,
		"vista": {"opening": 1.0},
	}


func _to_sun() -> Vector3:
	var az := deg_to_rad(SUN_AZIMUTH)
	var el := deg_to_rad(SUN_ELEVATION)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


func _material(shader: String, params: Dictionary) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	for k in params:
		m.set_shader_parameter(k, params[k])
	return m


func _paint(colour: String, extra := {}) -> ShaderMaterial:
	var params := {"albedo": Color(colour), "to_sun": _to_sun()}
	params.merge(extra)
	return _material("paint", params)


## Materials by the part names used in the kit.
func part(name: String) -> Material:
	if _materials.has(name):
		return _materials[name]
	var m: ShaderMaterial
	if RAMPS.has(name):
		var params := {"to_sun": _to_sun(), "sway": 0.035}
		for i in 6:
			params["c%d" % i] = Color(RAMPS[name][i])
		match name:
			"grass":
				params.merge({"leaf_weight": 0.3, "height_weight": 0.6, "sun_weight": 0.0, "dapple": 0.55, "sway": 0.07}, true)
			"fern":
				params.merge({"leaf_weight": 0.2, "height_weight": 0.45, "sun_weight": 0.0, "dapple": 0.5, "sway": 0.05}, true)
		m = _material("puff" if name == "puff" else "leaf", params)
	else:
		match name:
			"bark": m = _paint("#2e2b1f", {"streaks": 0.25, "shade": Color(0.6, 0.65, 0.75)})
			"flower_cream": m = _paint("#fdf3c4", {"shade": Color(0.8, 0.85, 0.85)})
			"flower_yellow": m = _paint("#f2cf3a", {"shade": Color(0.8, 0.8, 0.7)})
			"flower_lilac": m = _paint("#c8a2d8", {"shade": Color(0.75, 0.75, 0.9)})
			"flower_coral": m = _paint("#e8735a", {"shade": Color(0.75, 0.65, 0.75)})
			"wall_white": m = _paint("#efe6cc", {"vertex_shade": 1.0})
			"wall_brick": m = _paint("#b9705a", {"vertex_shade": 1.0})
			"roof_red": m = _paint("#a8503f", {"vertex_shade": 1.0})
			"roof_slate": m = _paint("#536a70", {"vertex_shade": 1.0})
			"window", "window_dark": m = _paint("#2f4248")
			"frame": m = _paint("#e8e2cc")
			"wood_dark": m = _paint("#4a3a2a")
			_: m = _paint("#ff00ff")
	_materials[name] = m
	return m


func sky_material() -> Material:
	return _material("sky", {"zenith": Color("#9fd0cc"), "middle": Color("#cfe7d6"), "horizon": Color("#e6efcf"),
		"glow": Color("#fdf0ba"), "cloud": Color("#f8f6dc"), "to_sun": _to_sun()})


func ground_material(land: Landscape) -> Material:
	return _material("ground", {
		"fields": ImageTexture.create_from_image(land.field_image), "field_size": Landscape.FIELD,
		"crop_0": Color("#a9c062"), "crop_1": Color("#7fa552"), "crop_2": Color("#c9c878"), "crop_3": Color("#5f8f55"),
		"verge": Color("#3f7236"), "bank": Color("#2a5130"), "litter": Color("#35532c"), "hedge": Color("#3c6b42"),
		"shade_tint": Color(0.66, 0.74, 0.76), "sun_tint": Color(2.1, 1.95, 1.25), "to_sun": _to_sun()})


func road_material(surface: int) -> Material:
	var colours: Array = [["#8d8a72", "#a5a086"], ["#8f805c", "#b3a076"], ["#9a9478", "#77765f"]][surface]
	return _material("road", {"surface": surface, "albedo": Color(colours[0]), "albedo_2": Color(colours[1]),
		"grass": Color("#3f7236"), "grass_2": Color("#6f9a40"),
		"shade_tint": Color(0.68, 0.72, 0.74), "sun_tint": Color(1.85, 1.72, 1.28)})


func water_material() -> Material:
	return _material("water", {"deep": Color("#2f5c52"), "sky": Color("#bfe0d4")})


func ridge_material(layer: int) -> Material:
	var m := ShaderMaterial.new()
	m.shader = load("res://core/shaders/ridge.gdshader")
	m.set_shader_parameter("near_colour", Color(["#6d9c70", "#7aa991", "#8db8ac", "#a3c7bf"][layer]))
	m.set_shader_parameter("haze", Color("#d5e8cf"))
	m.set_shader_parameter("amount", [0.1, 0.16, 0.22, 0.3][layer])
	m.set_shader_parameter("mist", 0.6)
	return m


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#0c1a18"), "strength": 0.5})
	var colours := {"frame": "#e8e4da", "black": "#1b2024", "shorts": "#1f2f3d", "jersey": "#e8735a",
		"stripe": "#fdf3c4", "skin": "#d9a07c", "helmet": "#f4ecd8", "shoe": "#e8e4d8", "rim": "#8a938c"}
	var m := _paint(colours[name], {"rim": 0.0 if name in ["shorts", "black"] else 0.85, "shade": Color(0.66, 0.66, 0.8)})
	_rider_parts.append(m)
	return m


func update(_s: float, canopy: float) -> void:
	for m in _rider_parts:
		m.set_shader_parameter("dapple", canopy * 0.55)


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"clump0": kit = Kit.clump(72, 0.27, 0.72, variant)
		"clump1": kit = Kit.clump(24, 0.52, 0.72, variant)
		"clump2": kit = Kit.clump(9, 0.95, 0.66, variant)
		"trunk": kit = Kit.trunk(variant)
		"grass0": kit = Kit.grass(30, 0.34, 0.045, 0.42, variant)
		"grass_tall": kit = Kit.grass(22, 0.8, 0.05, 0.3, variant)
		"fern0": kit = Kit.fern(9, 8, variant)
		"fern1": kit = Kit.fern(6, 4, variant)
		"flower_cream", "flower_lilac": kit = Kit.flowers(kind, 8, 0.42, 0.055, variant)
		"flower_yellow": kit = Kit.flowers(kind, 11, 0.24, 0.042, variant)
		"flower_coral": kit = Kit.flowers(kind, 5, 0.5, 0.05, variant)
		"puff0": kit = Kit.puff(2, variant)
		"puff1": kit = Kit.puff(1, variant)
		"post": kit = Kit.post()
		"herb0": kit = Kit.herb(24, 0.2, variant)
		"herb1": kit = Kit.herb(7, 0.45, variant)
	return kit.build(part)


# --- scatter ---------------------------------------------------------------

## One leaf mass, at every distance.
func _mass(p: Planting, at: Vector3, size: float, tone: float, canopy: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU,
		Vector3(p.rng.randf_range(-0.3, 0.3), 0, p.rng.randf_range(-0.3, 0.3)))
	var custom := Color(tone, p.rng.randf(), canopy, 0)
	p.put("clump0", t, 24, 0.0, 46.0, custom)
	p.put("clump1", t, 24, 46.0, 130.0, custom)
	p.put("clump2", t, 24, 130.0, 420.0, custom)


func _ground(p: Planting, kind: String, at: Vector3, size: float, tone: float, canopy: float, range_end := 70.0) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU), 24, 0.0, range_end,
		Color(tone, p.rng.randf(), canopy, 0))


## A whole tree away from the lane: a trunk and a few masses, a puff afar.
func _tree(p: Planting, x: float, z: float, size: float, tone: float, near: bool) -> void:
	var base := p.land.height(x, z)
	var centre := Vector3(x, base + 4.8 * size, z)
	var custom := Color(tone, p.rng.randf(), 0.0, 0)
	if near:
		p.put("trunk", p.xform(Vector3(x, base, z), Vector3.ONE * size * 0.8, p.rng.randf() * TAU), 48, 0.0, 170.0)
		for i in 11:
			var off := Vector3(p.rng.randf_range(-2.2, 2.2), p.rng.randf_range(-1.4, 1.9), p.rng.randf_range(-2.2, 2.2)) * size
			var t := p.xform(centre + off, Vector3.ONE * size * p.rng.randf_range(1.5, 2.1), p.rng.randf() * TAU)
			var c := Color(clampf(tone + off.y * 0.09, 0.0, 1.0), custom.g, 0.0, 0)
			p.put("clump1", t, 48, 0.0, 110.0, c)
			if i < 7:
				p.put("clump2", t, 48, 110.0, 190.0, c)
		p.put("puff1", p.xform(centre, Vector3(3.3, 3.0, 3.3) * size, 0.0), 96, 190.0, 2200.0, custom)
	else:
		p.put("puff1", p.xform(centre + Vector3(0, -1.0, 0), Vector3(3.6, 3.4, 3.6) * size, p.rng.randf() * TAU),
			192, 0.0, 2200.0, custom)


func plant(p: Planting) -> void:
	_noise.seed = 11
	_noise.frequency = 1.0
	_lane(p)
	_verges(p)
	_carpet(p)
	_stream(p)
	_woods(p)
	_hedgerows(p)


## The hedges, banks, roof and framing trees of the lane itself.
func _lane(p: Planting) -> void:
	var rng := p.rng
	var route := p.route
	var s := 0.0
	var k := 0
	while s < route.length:
		var kind := route.scenery(s)
		var roof := p.land.canopy(s)
		var open := p.land.open_side(s)
		var here := route.point(s)
		var right := route.right(s)
		for side: float in [-1.0, 1.0]:
			var looks_out := open == side
			var bank := p.land.bank(s, side)
			for i in ARCH.size():
				var a: Vector2 = ARCH[i]
				var lower := i < 3
				if looks_out and i >= 3:
					# Now and then a bough still reaches over, to frame the view.
					if fposmod(s, 46.0) > 9.0 or i < 4:
						continue
				elif looks_out:
					# Only a ragged fringe of low bushes, with real gaps.
					if i > 0 or _noise.get_noise_2d(s * 0.09, side * 9.0) < 0.12:
						continue
				elif not lower:
					# The roof closes as the lane goes into the trees.
					if rng.randf() > roof * 1.1:
						continue
					# Holes to the sky, more of them towards the middle.
					if _noise.get_noise_2d(s * 0.085, i * 0.55 + side * 4.0) < -0.34 + (i - 3) * 0.13:
						continue
				elif i == 2 and roof < 0.3 and _noise.get_noise_2d(s * 0.05, side * 3.0) < 0.0:
					continue
				var d := a.x + rng.randf_range(-0.35, 0.55)
				var y := here.y + a.y + rng.randf_range(-0.4, 0.4)
				if lower:
					d += bank * 0.35
					y += bank * (0.55 - i * 0.12)
				var at := here + right * side * d + route.forward(s) * rng.randf_range(-0.5, 0.5)
				at.y = y
				var size := rng.randf_range(0.8, 1.3) * (0.7 if i == 0 else 1.0)
				if looks_out and lower:
					at = p.at(s, side, rng.randf_range(3.4, 5.0)) + Vector3(0, 0.3, 0)
					size = rng.randf_range(0.6, 1.0)
				if not p.clear_of_road(at, minf(d - 0.6, 2.4)):
					continue
				# Patches of sun on the leaves; dark low down and deep in.
				var patchy := _noise.get_noise_2d(s * 0.11 + side * 31.0, i * 0.4)
				var tone := 0.2 + 0.055 * i + patchy * 0.75 + rng.randf_range(-0.07, 0.07)
				if looks_out:
					tone = (0.5 if lower else 0.3) + patchy * 0.4
				_mass(p, at, size, clampf(tone, 0.02, 1.0), roof)
			# A darker wall behind, so that no daylight leaks through low down.
			if not looks_out and (roof > 0.2 or kind == "opening"):
				for i in 4:
					if kind == "opening" and i > 1:
						continue
					var at := here + right * side * (rng.randf_range(5.0, 6.8) + bank * 0.3)
					at.y = here.y + 0.8 + i * 1.7 + bank * 0.4 + rng.randf_range(-0.5, 0.5)
					if i == 3 and _noise.get_noise_2d(s * 0.06, side * 17.0) < 0.05:
						continue
					if p.clear_of_road(at, 4.0):
						var t := p.xform(at, Vector3.ONE * rng.randf_range(1.6, 2.3), rng.randf() * TAU)
						var c := Color(clampf(0.08 + i * 0.07 + _noise.get_noise_2d(s * 0.07, i + side) * 0.35, 0.0, 1.0), rng.randf(), roof, 0)
						p.put("clump1", t, 32, 0.0, 120.0, c)
						p.put("clump2", t, 32, 120.0, 420.0, c)
			# Trunks, leaning in over the lane.
			var every := 6 if roof > 0.4 else (20 if looks_out else 34)
			if (k + (0 if side < 0 else every / 2)) % every == 0:
				var d := rng.randf_range(3.4, 4.6) + bank * 0.3
				if looks_out:
					d = rng.randf_range(4.0, 6.0)
				var at := p.at(s, side, d)
				if p.clear_of_road(at, 2.6):
					var scale := rng.randf_range(0.8, 1.15)
					var t := p.xform(at, Vector3(scale, scale * rng.randf_range(0.9, 1.2), scale), rng.randf() * TAU,
						-right * side * rng.randf_range(0.02, 0.2))
					p.put("trunk", t, 32, 0.0, 190.0)
					# Leaves over the top, so that no pole stands against the sky.
					for i in 3:
						var tip := t * Vector3(rng.randf_range(-0.6, 0.6), 5.7 + i * 0.45, rng.randf_range(-0.6, 0.6))
						if p.clear_of_road(tip, 1.0) or tip.y - here.y > 4.5:
							_mass(p, tip, rng.randf_range(0.8, 1.1), rng.randf_range(0.2, 0.55), roof)
					if looks_out or roof <= 0.4:
						# A tree standing alone carries its own head.
						var top := t * Vector3(0, 5.9, 0)
						for i in 18:
							var off := Vector3(rng.randf_range(-1.8, 1.8), rng.randf_range(-1.1, 1.3), rng.randf_range(-1.8, 1.8))
							_mass(p, top + off, rng.randf_range(0.9, 1.4),
								clampf(0.36 + off.y * 0.18, 0.05, 1.0), 0.0)
		s += 0.85
		k += 1


## Broad low leaves wherever bare earth would show beside the lane.
func _carpet(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		var roof := p.land.canopy(s)
		var open := p.land.open_side(s)
		for side: float in [-1.0, 1.0]:
			var looks_out := open == side
			var bank := p.land.bank(s, side)
			var count := roundi((3.0 if looks_out else 4.0 + bank * 2.0) * p.detail)
			for i in count:
				var d := rng.randf_range(1.9, 3.5 if looks_out else 6.5)
				var at := p.at(s + rng.randf(), side, d)
				if not p.clear_of_road(at, 1.8):
					continue
				var tone := rng.randf_range(0.12, 0.46) + _noise.get_noise_2d(s * 0.15, side * 5.0 + d * 0.5) * 0.4
				var size := rng.randf_range(0.8, 1.5)
				# Lay the rosette along the bank, not flat in it.
				var down := p.at(s, side, d - 0.5)
				var rise := atan2(at.y - down.y, 0.5)
				var t := Transform3D(Basis(p.route.forward(s), -rise * side) * Basis(Vector3.UP, rng.randf() * TAU), at)
				t = t.scaled_local(Vector3.ONE * size)
				var custom := Color(tone, rng.randf(), roof, 0)
				p.put("herb0", t, 24, 0.0, 32.0, custom)
				p.put("herb1", t, 24, 32.0, 90.0, custom)
			# Short tufts that break the straight edge of the lane.
			for i in roundi(3 * p.detail):
				_ground(p, "grass0", p.at(s + rng.randf(), side, rng.randf_range(1.45, 1.75)), rng.randf_range(0.3, 0.55),
					rng.randf_range(0.3, 0.6), roof, 45.0)
		s += 1.0


## Grass, ferns and flowers from the wheel to the foot of the hedge.
func _verges(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < p.route.length:
		var roof := p.land.canopy(s)
		var open := p.land.open_side(s)
		var drift := sin(s * 0.063) + sin(s * 0.021 + 2.0)
		for side: float in [-1.0, 1.0]:
			var looks_out := open == side
			for i in roundi(4 * p.detail):
				var d := rng.randf_range(1.55, 2.7)
				_ground(p, "grass0", p.at(s + rng.randf(), side, d), rng.randf_range(0.7, 1.2), rng.randf_range(0.28, 0.6), roof)
			for i in roundi(3 * p.detail):
				var at := p.at(s + rng.randf(), side, rng.randf_range(2.4, 6.0))
				if not p.clear_of_road(at, 2.0):
					continue
				var pick := rng.randf()
				var tone := rng.randf_range(0.25, 0.7) + (0.12 if looks_out else 0.0)
				if not looks_out and pick < 0.45 + roof * 0.25:
					_ground(p, "fern0", at, rng.randf_range(0.8, 1.6), tone, roof, 34.0)
					p.put("fern1", p.xform(at, Vector3.ONE * rng.randf_range(0.9, 1.5), rng.randf() * TAU), 24, 34.0, 80.0,
						Color(tone, rng.randf(), roof, 0))
				else:
					_ground(p, "grass_tall", at, rng.randf_range(0.7, 1.3), tone + 0.08, roof)
			# Flowers in drifts at the lane's edge.
			for i in roundi(2 * p.detail):
				if rng.randf() > (0.35 if drift < 0.0 else 0.85):
					continue
				var d := rng.randf_range(1.7, 3.6)
				var choice: String = "flower_cream" if drift > 0.8 else "flower_yellow" if sin(s * 0.11 + side) > 0.2 else "flower_lilac"
				if looks_out and rng.randf() < 0.2:
					choice = "flower_coral"
				_ground(p, choice, p.at(s + rng.randf(), side, d), rng.randf_range(0.6, 0.95), 0.6, roof)
			# The meadow running down from an opening.
			if looks_out:
				for i in roundi(5 * p.detail):
					var at := p.at(s + rng.randf(), side, rng.randf_range(5.0, 17.0))
					_ground(p, "grass_tall" if rng.randf() < 0.85 else "flower_cream", at, rng.randf_range(0.8, 1.4), rng.randf_range(0.5, 0.85), 0.0, 90.0)
				for i in roundi(3 * p.detail):
					var at := p.at(s + rng.randf(), side, rng.randf_range(4.0, 14.0))
					var t := p.xform(at, Vector3.ONE * rng.randf_range(0.9, 1.7), rng.randf() * TAU)
					var custom := Color(rng.randf_range(0.45, 0.75), rng.randf(), 0.0, 0)
					p.put("herb0", t, 24, 0.0, 32.0, custom)
					p.put("herb1", t, 24, 32.0, 90.0, custom)
				if int(s) % 3 == 0:
					var a := p.at(s, side, 3.1)
					var b := p.at(s + 3.0, side, 3.1)
					var t := Transform3D(Basis.looking_at(b - a, Vector3.UP).scaled_local(Vector3(1, 1, (b - a).length() / 2.5)), a)
					p.put("post", t, 48, 0.0, 140.0)
		s += 1.0


func _stream(p: Planting) -> void:
	var land := p.land
	for i in range(0, land.water.size() - 1):
		var w := land.water[i]
		var along := (land.water[i + 1] - w).normalized()
		var across := along.cross(Vector3.UP)
		for side: float in [-1.0, 1.0]:
			if sin(i * 0.19 + side) > 0.0:
				var at := w + across * side * p.rng.randf_range(4.8, 6.8)
				at.y = maxf(land.height(at.x, at.z), w.y)
				if p.clear_of_road(at, 2.6):
					_ground(p, "grass_tall", at, p.rng.randf_range(1.2, 1.8), 0.6, 0.0, 200.0)
			if i % 3 == (0 if side < 0 else 1) and p.rng.randf() < 0.7:
				var at := w + across * side * p.rng.randf_range(7.5, 12.0)
				if p.clear_of_road(at, 10.0):
					_tree(p, at.x, at.z, p.rng.randf_range(0.6, 1.0), p.rng.randf_range(0.4, 0.7), true)


func _woods(p: Planting) -> void:
	var area := p.area(150.0)
	var z := area.position.y
	while z < area.end.y:
		var x := area.position.x
		while x < area.end.x:
			var px := x + p.rng.randf_range(-3.0, 3.0)
			var pz := z + p.rng.randf_range(-3.0, 3.0)
			x += 8.0
			if p.land.woodness(px, pz) < 0.6:
				continue
			var d: float = p.route.nearest(px, pz, 120.0)[0]
			if d < 10.5 or p.land.water_distance(px, pz) < 10.0:
				continue
			var tone := 0.3 + _noise.get_noise_2d(px * 0.02, pz * 0.02) * 0.6 + p.rng.randf_range(-0.1, 0.1)
			_tree(p, px, pz, p.rng.randf_range(0.75, 1.25), clampf(tone, 0.05, 0.9), d < 45.0)
		z += 8.0


## Hedges and standing trees along the field boundaries of the valley.
func _hedgerows(p: Planting) -> void:
	var area := p.area(250.0)
	var z := area.position.y
	while z < area.end.y:
		var x := area.position.x
		while x < area.end.x:
			var px := x + p.rng.randf_range(-1.0, 1.0)
			var pz := z + p.rng.randf_range(-1.0, 1.0)
			x += 4.0
			var f := p.land.field(px, pz)
			if f[1] > 2.2:
				continue
			var a: Vector2i = f[0]
			var b: Vector2i = f[2]
			if hash(a.x * 7919 + b.x * 7919 + (a.y + b.y) * 104729 + a.x * b.y + b.x * a.y) % 100 > 68:
				continue
			var d: float = p.route.nearest(px, pz, 24.0)[0]
			if d < 22.0 or p.land.water_distance(px, pz) < 14.0 or p.land.woodness(px, pz) > 0.5:
				continue
			var tone := p.rng.randf_range(0.2, 0.6)
			if p.rng.randf() < 0.11:
				_tree(p, px, pz, p.rng.randf_range(0.7, 1.2), tone, d < 60.0)
			else:
				var size := p.rng.randf_range(1.2, 2.0)
				var at := Vector3(px, p.land.height(px, pz) + size * 0.5, pz)
				var custom := Color(tone, p.rng.randf(), 0.0, 0)
				if d < 170.0:
					var t := p.xform(at, Vector3.ONE * size * 1.35, p.rng.randf() * TAU)
					p.put("clump1", t, 64, 0.0, 110.0, custom)
					p.put("clump2", t, 64, 110.0, 260.0, custom)
					p.put("puff1", p.xform(at, Vector3(size, size * 0.85, size), 0.0), 64, 260.0, 1500.0, custom)
				else:
					p.put("puff1", p.xform(at, Vector3(size, size * 0.85, size), p.rng.randf() * TAU), 192, 0.0, 1500.0, custom)
		z += 4.0


func extras(root: Node3D, p: Planting) -> void:
	Buildings.build(root, p.land, part)
	_beams(root, p)
	_air(root, p)


## Sunbeams slanting through the holes in the roof.
func _beams(root: Node3D, p: Planting) -> void:
	var sun := _to_sun()
	var axis := (Vector3(sun.x, 0, sun.z).normalized() * 0.55 + Vector3.UP * 0.84).normalized()
	var list: Array[Transform3D] = []
	var s := 0.0
	while s < p.route.length:
		if p.land.canopy(s) > 0.6:
			var side := 1.0 if p.rng.randf() < 0.5 else -1.0
			var at := p.route.point(s) + p.route.right(s) * side * p.rng.randf_range(0.0, 3.0)
			var x := axis.cross(Vector3.RIGHT).normalized() * p.rng.randf_range(0.4, 1.4)
			var z := x.cross(axis).normalized()
			list.append(Transform3D(Basis(x, axis * 9.0, z), at + axis * 3.5))
		s += 7.0
	var quad := QuadMesh.new()
	quad.size = Vector2.ONE
	p.multimesh(root, quad, _material("shaft", {"colour": Color("#fdf0b0"), "strength": 0.16}), list, 20.0)


## Pollen and the odd falling leaf around the camera.
func _air(root: Node3D, p: Planting) -> void:
	for kind: Array in [["motes", 220, Color("#fdf3c4")], ["falling", 24, Color("#c9d45e")]]:
		var list: Array[Transform3D] = []
		for i in int(kind[1]):
			list.append(Transform3D(Basis.IDENTITY, Vector3(p.rng.randf() * 30.0, p.rng.randf() * 6.0, p.rng.randf() * 30.0)))
		var quad := QuadMesh.new()
		quad.size = Vector2(2, 2)
		p.multimesh(root, quad, _material(kind[0], {"colour": kind[2]}), list, 100000.0)
