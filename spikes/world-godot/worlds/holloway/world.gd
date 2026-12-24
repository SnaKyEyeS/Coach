extends "../../kits/leafpaint/world.gd"
## The Holloway: a sunken Flemish lane in deep summer, roofed with leaves,
## opening now and then onto a valley. Painted, not lit: every colour below is
## the colour on screen.

const Props := preload("props.gd")

const RAMPS := {
	"leaf": ["#0d251c", "#1b4029", "#2c6034", "#4a8638", "#8fb443", "#d9e274"],
	"puff": ["#2c5540", "#3a6a44", "#4c7f48", "#66954c", "#8aae58", "#b4c86c"],
	"grass": ["#14321f", "#255231", "#3c7236", "#5f9639", "#8cb244", "#bccf66"],
	"fern": ["#102c1d", "#1d472b", "#2f6632", "#4b8a37", "#74a83f", "#b6cc58"],
}
const SUN_AZIMUTH := 95.0
const SUN_ELEVATION := 32.0

## The roof of the lane in cross-section: metres from the centre, above the road.
const ARCH := [
	Vector2(3.0, 0.9), Vector2(3.5, 2.1), Vector2(4.1, 3.3), Vector2(4.2, 4.7),
	Vector2(3.4, 5.8), Vector2(2.2, 6.5), Vector2(0.8, 6.9),
]

const PAINTS := {
	"bark": ["#4b3f2c", {"streaks": 0.1, "shade": Color(0.6, 0.65, 0.75)}],
	"flower_cream": ["#fdf3c4", {"shade": Color(0.8, 0.85, 0.85)}],
	"flower_yellow": ["#f2cf3a", {"shade": Color(0.8, 0.8, 0.7)}],
	"flower_lilac": ["#c8a2d8", {"shade": Color(0.75, 0.75, 0.9)}],
	"flower_coral": ["#e8735a", {"shade": Color(0.75, 0.65, 0.75)}],
	"wall_white": ["#efe6cc", {"vertex_shade": 1.0}],
	"wall_brick": ["#b9705a", {"vertex_shade": 1.0}],
	"roof_red": ["#a8503f", {"vertex_shade": 1.0}],
	"roof_slate": ["#536a70", {"vertex_shade": 1.0}],
	"window": ["#2f4248", {}],
	"window_dark": ["#2f4248", {}],
	"frame": ["#e8e2cc", {}],
	"wood_dark": ["#4a3a2a", {}],
	"root": ["#4c3d2a", {"streaks": 0.2, "shade": Color(0.6, 0.62, 0.7)}],
	"stone": ["#98957c", {"shade": Color(0.55, 0.62, 0.68), "rim": 0.35}],
	"moss": ["#5c8a36", {"shade": Color(0.5, 0.66, 0.66), "rim": 0.3}],
	"wood": ["#b39a6a", {"streaks": 0.15, "shade": Color(0.6, 0.62, 0.7)}],
	"whitewash": ["#e9e2c6", {"shade": Color(0.68, 0.74, 0.8)}],
	"tile": ["#b4553e", {"shade": Color(0.66, 0.6, 0.72)}],
	"niche": ["#35503f", {}],
	"door": ["#2e5c48", {}],
	"candle": ["#ffd36a", {"shade": Color(1, 1, 1)}],
	"straw": ["#d9c06a", {"shade": Color(0.66, 0.68, 0.66), "streaks": 0.12}],
	"straw_end": ["#c4a753", {"shade": Color(0.66, 0.68, 0.66)}],
}


func _init() -> void:
	look = {
		"open_coins": 0.02,
		"sunlit": 0.22,
		"road_coins": 0.75,
		"sun": [SUN_AZIMUTH, SUN_ELEVATION],
		"ramps": RAMPS,
		"paints": PAINTS,
		"sky": {"zenith": Color("#9fd0cc"), "middle": Color("#cfe7d6"), "horizon": Color("#e6efcf"),
			"glow": Color("#fdf0ba"), "cloud": Color("#f8f6dc")},
		"ground": {"crop_0": Color("#a9c062"), "crop_1": Color("#7fa552"), "crop_2": Color("#c9c878"), "crop_3": Color("#5f8f55"),
			"soil": Color("#80623c"), "soil_2": Color("#95784c"), "pebble": Color("#c2b892"),
			"verge": Color("#3f7236"), "bank": Color("#2a5130"), "litter": Color("#35532c"), "hedge": Color("#3c6b42"),
			"shade_tint": Color(0.66, 0.74, 0.76), "sun_tint": Color(2.1, 1.95, 1.25)},
		"road": [["#9c997f", "#b4ae92"], ["#a08f66", "#c3b083"], ["#a9a285", "#85836a"]],
		"grass": ["#3f7236", "#6f9a40"],
		"water": ["#2f5c52", "#bfe0d4"],
		"ridges": ["#6d9c70", "#7aa991", "#8db8ac", "#a3c7bf"],
		"haze": "#d5e8cf",
		"rider": {"frame": "#e8e4da", "black": "#1b2024", "shorts": "#1f2f3d", "jersey": "#e8735a",
			"stripe": "#fdf3c4", "skin": "#d9a07c", "helmet": "#f4ecd8", "shoe": "#e8e4d8", "rim": "#8a938c"},
	}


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
		"fog": {"colour": Color("#cfe6bc"), "begin": 22.0, "end": 1900.0, "curve": 0.5, "max": 0.78, "scatter": 0.35},
		"glow": 0.35,
		"vista": {"opening": 1.0},
	}


func mesh(kind: String, variant: int) -> Mesh:
	var kit: MeshKit
	match kind:
		"clump0": kit = Kit.clump(58, 0.29, 0.72, 0, true)
		"clump1": kit = Kit.clump(24, 0.52, 0.72, 0)
		"clump2": kit = Kit.clump(9, 0.95, 0.72, 0)
		"trunk": kit = Kit.trunk(variant)
		"stool": kit = Kit.trunk(variant, 1)
		"field_trunk": kit = Kit.trunk(variant, 2)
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
		"stone": kit = Props.stone(variant)
		"roots": kit = Props.roots(variant)
		"fallen": kit = Props.fallen(variant)
		"gate": kit = Props.gate()
		"chapel": kit = Props.chapel()
		"bale": kit = Props.bale()
		"herb0": kit = Kit.herb(18, 0.23, variant, true)
		"herb1": kit = Kit.herb(7, 0.45, variant)
	return kit.build(part)


# --- scatter ---------------------------------------------------------------

## A whole tree away from the lane: a trunk and a few masses, a puff afar.
func _tree(p: Planting, x: float, z: float, size: float, tone: float, near: bool) -> void:
	var base := p.land.height(x, z)
	var centre := Vector3(x, base + 4.8 * size, z)
	var custom := Color(tone, p.rng.randf(), 0.0, 0)
	if near:
		p.put("field_trunk", p.xform(Vector3(x, base, z), Vector3.ONE * size, p.rng.randf() * TAU), 48, 0.0, 170.0)
		for i in 12:
			var off := Vector3(p.rng.randf_range(-3.0, 3.0), p.rng.randf_range(-1.1, 1.1), p.rng.randf_range(-3.0, 3.0)) * size
			off.y += 0.7 * size - Vector2(off.x, off.z).length_squared() * 0.09 / size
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
	for job in plant_jobs():
		job.call(p)


## The lane in 150 m stretches and the country in bands, for the worker threads.
func plant_jobs() -> Array[Callable]:
	_noise.seed = 11
	_noise.frequency = 1.0
	var jobs: Array[Callable] = [_stream, _set_pieces]
	# Past the end of the lap; each job stops at the route's own length.
	for i in 22:
		for f: Callable in [_lane, _verges, _carpet, _banks]:
			jobs.append(f.bind(i * 150.0, (i + 1) * 150.0))
	for i in 16:
		jobs.append(_woods.bind(i / 16.0, (i + 1) / 16.0))
		jobs.append(_hedgerows.bind(i / 16.0, (i + 1) / 16.0))
	var batched: Array[Callable] = []
	for job in jobs:
		batched.append(func(p: Planting) -> void:
			job.call(p)
			_batch(p))
	return batched


## The hedges, banks, roof and framing trees of the lane itself.
func _lane(p: Planting, from: float, to: float) -> void:
	var rng := p.rng
	var route := p.route
	var k := ceili(from / 0.85)
	var s := k * 0.85
	while s < minf(to, route.length):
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
				if lower and bank > 2.0:
					# Over a deep cutting the leaves start at the top of the bank.
					if i == 0:
						continue
					d += bank * 0.35 + 0.7
					y += bank * 0.82 - i * 0.25
				elif lower:
					d += bank * 0.35
					y += bank * (0.55 - i * 0.12)
				var at := here + right * side * d + route.forward(s) * rng.randf_range(-0.5, 0.5)
				at.y = y
				var size := rng.randf_range(0.8, 1.3) * (0.7 if i == 0 else 1.0)
				if looks_out and lower:
					at = p.at(s, side, rng.randf_range(3.4, 5.0)) + Vector3(0, 0.3, 0)
					size = rng.randf_range(0.6, 1.0)
				if not p.clear_of_road(at, minf(d - 0.6, 2.4)) or _gap(p, s, side):
					continue
				# Dark, calm walls and roof; light only where it has a cause: the
				# rim of a hole to the sky, and now and then a sunlit patch on one side.
				var patchy := _noise.get_noise_2d(s * 0.11 + side * 31.0, i * 0.4)
				var tone := 0.14 + 0.025 * i + patchy * 0.22 + rng.randf_range(-0.04, 0.04)
				if not lower and _noise.get_noise_2d(s * 0.085, i * 0.55 + side * 4.0) < -0.2 + (i - 3) * 0.13:
					tone += 0.42
				var lit := _noise.get_noise_2d(s * 0.035, 77.0) > 0.22 and (_noise.get_noise_2d(s * 0.012, 5.0) > 0.0) == (side > 0.0)
				if lit and i >= 1 and i <= 3:
					tone += 0.4
				if kind == "glade":
					tone += 0.25
				if looks_out:
					tone = (0.5 if lower else 0.3) + patchy * 0.4
				_mass(p, at, size, clampf(tone, 0.02, 1.0), roof)
			# A darker wall behind, so that no daylight leaks through low down.
			if not looks_out and (roof > 0.2 or kind in ["opening", "glade"]) and not _gap(p, s, side):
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
			if roof > 0.4 and (k + (8 if side < 0 else 0)) % 16 == 5 and not _gap(p, s, side):
				var at := p.at(s, side, rng.randf_range(3.6, 4.4) + bank * 0.3)
				if p.clear_of_road(at, 2.8):
					p.put("stool", p.xform(at, Vector3.ONE * rng.randf_range(0.8, 1.1), rng.randf() * TAU), 64, 0.0, 110.0)
			# Boles standing over the lane.
			var every := 16 if roof > 0.4 else (20 if looks_out else 34)
			if (k + (0 if side < 0 else every / 2)) % every == 0:
				var d := rng.randf_range(3.4, 4.6) + bank * 0.3
				if looks_out:
					d = rng.randf_range(4.0, 6.0)
				var at := p.at(s, side, d)
				if p.clear_of_road(at, 2.6) and not _gap(p, s, side):
					var scale := rng.randf_range(0.8, 1.15)
					var t := p.xform(at, Vector3(scale, scale * rng.randf_range(0.9, 1.2), scale), rng.randf() * TAU,
						-right * side * rng.randf_range(0.0, 0.05))
					p.put("trunk", t, 64, 0.0, 190.0)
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
func _carpet(p: Planting, from: float, to: float) -> void:
	var rng := p.rng
	var s := from
	while s < minf(to, p.route.length):
		var roof := p.land.canopy(s)
		var open := p.land.open_side(s)
		for side: float in [-1.0, 1.0]:
			var looks_out := open == side
			var bank := p.land.bank(s, side)
			var count := 0 if _gap(p, s, side) else roundi((3.0 if looks_out else 4.0 + bank * 2.0) * p.detail)
			for i in count:
				var d := rng.randf_range(1.9, 3.5 if looks_out else 6.5)
				var at := p.at(s + rng.randf(), side, d)
				# On a deep bank the plants hang in patches between bare earth.
				if not p.clear_of_road(at, 1.8) or (bank > 2.0 and d < 5.0
						and _noise.get_noise_2d(s * 0.16, d * 0.9 + side * 11.0) < 0.12):
					continue
				var tone := rng.randf_range(0.12, 0.46) + _noise.get_noise_2d(s * 0.15, side * 5.0 + d * 0.5) * 0.4
				var size := rng.randf_range(0.8, 1.5)
				# Lay the rosette along the bank, not flat in it.
				var down := p.at(s, side, d - 0.5)
				var rise := atan2(at.y - down.y, 0.5)
				# Turned out from the bank and back to the rider: seen edge-on, flat
				# leaves turn into streaks.
				var face := (Vector3.UP - p.route.right(s) * side * minf(rise, 1.0) * 0.8 - p.route.forward(s) * 0.55).normalized()
				var t := Transform3D(Basis(Quaternion(Vector3.UP, face)) * Basis(Vector3.UP, rng.randf() * TAU), at)
				t = t.scaled_local(Vector3.ONE * size)
				var custom := Color(tone, rng.randf(), roof, 0)
				_lod(p, "herb0", t, 4, custom)
				_lod(p, "herb1", t, 5, custom)
			# Short tufts that break the straight edge of the lane.
			for i in roundi(3 * p.detail):
				_ground(p, "grass0", p.at(s + rng.randf(), side, rng.randf_range(1.45, 1.75)), rng.randf_range(0.3, 0.55),
					rng.randf_range(0.3, 0.6), roof, 45.0)
		s += 1.0


## True where the hedge breaks for a gate.
func _gap(p: Planting, s: float, side: float) -> bool:
	for e: Dictionary in p.route.data.places:
		var ahead: float = s - float(e.get("at", -1000.0))
		if e.kind in ["gate", "chapel"] and e.get("side", 1.0) == side and ahead > (-30.0 if e.kind == "chapel" else -14.0) and ahead < 6.0:
			return true
	return false


## Stones along the foot of the banks and roots down the deep ones.
func _banks(p: Planting, from: float, to: float) -> void:
	var rng := p.rng
	var s := from
	while s < minf(to, p.route.length):
		for side: float in [-1.0, 1.0]:
			var bank := p.land.bank(s, side)
			if bank > 0.9 and rng.randf() < (0.5 if bank > 2.0 else 0.12):
				var d := rng.randf_range(2.0, 3.3 if bank > 2.0 else 2.6)
				var size := rng.randf_range(0.12, 0.36 if bank > 2.0 else 0.24)
				p.put("stone", p.xform(p.at(s, side, d) + Vector3(0, size * 0.15, 0), Vector3.ONE * size, rng.randf() * TAU),
					48, 0.0, 90.0)
			if bank > 2.0 and rng.randf() < 0.07:
				var top := p.at(s, side, 3.9)
				top.y = p.at(s, side, 5.0).y
				var into := p.route.right(s) * side
				var t := Transform3D(Basis(into, Vector3.UP, into.cross(Vector3.UP)), top)
				p.put("roots", t.scaled_local(Vector3.ONE * rng.randf_range(0.85, 1.15)), 48, 0.0, 130.0)
		s += 1.0


## What the route file places by the metre.
func _set_pieces(p: Planting) -> void:
	for e: Dictionary in p.route.data.places:
		if not e.has("at") or not e.kind in ["gate", "fallen", "chapel", "bales"]:
			continue
		var s: float = e.at
		var side: float = e.get("side", 1.0)
		var right := p.route.right(s)
		var across := Basis(right, Vector3.UP, right.cross(Vector3.UP))
		match e.kind:
			"gate":
				var at := p.at(s, side, 3.3)
				p.put("gate", Transform3D(across * Basis(Vector3.UP, 0.0 if side > 0 else PI), at), 48, 0.0, 200.0)
			"fallen":
				var t := Transform3D(across, p.route.point(s))
				p.put("fallen", t, 48, 0.0, 420.0)
				# Ivy trailing from it.
				for i in 9:
					_mass(p, t * Vector3(p.rng.randf_range(-6.0, 6.0), p.rng.randf_range(4.2, 4.9), p.rng.randf_range(-0.6, 0.4)),
						p.rng.randf_range(0.35, 0.6), p.rng.randf_range(0.4, 0.8), 0.4)
			"chapel":
				var at := p.at(s, side, float(e.get("offset", 3.6)))
				# Turned towards the rider coming up, between two limes.
				var turn := (0.0 if side > 0 else PI) - side * 0.6
				p.put("chapel", Transform3D(across * Basis(Vector3.UP, turn).scaled(Vector3.ONE * 1.15), at), 48, 0.0, 400.0)
				for off: float in [6.0, 11.0]:
					var lime := p.at(s + off, side, float(e.get("offset", 3.6)) + 5.0)
					_tree(p, lime.x, lime.z, 0.75, 0.55, true)
			"bales":
				for i in 26:
					var at := p.at(s + p.rng.randf_range(-70.0, 70.0), side, p.rng.randf_range(24.0, 110.0))
					if p.clear_of_road(at, 20.0):
						p.put("bale", p.xform(at, Vector3.ONE, p.rng.randf() * TAU), 96, 0.0, 700.0)


## Grass, ferns and flowers from the wheel to the foot of the hedge.
func _verges(p: Planting, from: float, to: float) -> void:
	var rng := p.rng
	var s := from
	while s < minf(to, p.route.length):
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
				if not p.clear_of_road(at, 2.0) or (p.land.bank(s, side) > 2.0 and rng.randf() < 0.65):
					continue
				# The undergrowth changes every hundred metres or so.
				var zone := int(s / 115.0) % 3
				var pick := rng.randf()
				var tone := rng.randf_range(0.25, 0.7) + (0.12 if looks_out else 0.0)
				if not looks_out and pick < [0.85, 0.25, 0.1][zone]:
					_ground(p, "fern0", at, rng.randf_range(0.8, 1.6), tone, roof, 34.0)
					_lod(p, "fern1", p.xform(at, Vector3.ONE * rng.randf_range(0.9, 1.5), rng.randf() * TAU), 5,
						Color(tone, rng.randf(), roof, 0))
				else:
					_ground(p, "grass_tall", at, rng.randf_range(0.7, 1.3), tone + 0.08, roof)
			# Flowers in drifts at the lane's edge.
			for i in roundi(2 * p.detail):
				var zone := int(s / 115.0) % 3
				var glade := p.route.scenery(s) == "glade"
				if rng.randf() > (0.95 if glade or zone > 0 else (0.2 if drift < 0.0 else 0.6)):
					continue
				var d := rng.randf_range(1.7, 3.6)
				var choice: String = "flower_cream" if zone == 1 else "flower_lilac" if zone == 2 else "flower_yellow"
				if glade:
					choice = ["flower_cream", "flower_yellow", "flower_coral", "flower_lilac"][rng.randi() % 4]
					d = rng.randf_range(1.7, 7.0)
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
					_lod(p, "herb0", t, 4, custom)
					_lod(p, "herb1", t, 5, custom)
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


func _woods(p: Planting, from: float, to: float) -> void:
	var area := p.area(150.0)
	var rows := ceili(area.size.y / 8.0)
	var z := area.position.y + floori(rows * from) * 8.0
	var end := area.position.y + floori(rows * to) * 8.0
	while z < end:
		var x := area.position.x
		while x < area.end.x:
			var px := x + p.rng.randf_range(-3.0, 3.0)
			var pz := z + p.rng.randf_range(-3.0, 3.0)
			x += 8.0
			if p.land.woodness(px, pz) < 0.6:
				continue
			var d: float = p.route.nearest(px, pz, 120.0)[0]
			if d < 10.5 or p.land.water_distance(px, pz) < 10.0 or _by_chapel(p, px, pz):
				continue
			var tone := 0.3 + _noise.get_noise_2d(px * 0.02, pz * 0.02) * 0.6 + p.rng.randf_range(-0.1, 0.1)
			_tree(p, px, pz, p.rng.randf_range(0.75, 1.25), clampf(tone, 0.05, 0.9), d < 45.0)
		z += 8.0


## The clearing a wayside chapel stands in.
func _by_chapel(p: Planting, x: float, z: float) -> bool:
	for e: Dictionary in p.route.data.places:
		if e.kind == "chapel":
			var at := p.at(float(e.at) - 6.0, float(e.side), float(e.offset))
			if Vector2(x - at.x, z - at.z).length() < 16.0:
				return true
	return false


## Hedges and standing trees along the field boundaries of the valley.
func _hedgerows(p: Planting, from: float, to: float) -> void:
	var area := p.area(250.0)
	var rows := ceili(area.size.y / 4.0)
	var z := area.position.y + floori(rows * from) * 4.0
	var end := area.position.y + floori(rows * to) * 4.0
	while z < end:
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
	_shade_map(root, p, {"field_trunk": [0.3, 2.5, 3.0, 4.5], "trunk": [0.26, 5.0, 1.8, 7.0], "post": [0.08, 1.4, 0.0, 0.0]})
	_beams(root, p, Color("#e9f09a"), 0.14, 0.75)
	_air(root, p, [["motes", 220, Color("#fdf3c4")], ["falling", 24, Color("#c9d45e")]])
