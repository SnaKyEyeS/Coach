extends RefCounted
## Far mountains with a snow line and a glacier: shared geometry, no look of
## its own. A massif is a summit with ridges and gullies running down to its
## foot; the snow reaches down in tongues. `build` asks the world for the
## material of each surface: "rock", "snow", "ice".
##
## spec: {pos: Vector3 (centre of the foot), height, radius, seed, ridges (6..10),
## snow: 0..1 of the height down from the summit where snow ends, glacier:
## bearing in radians (compass, 0 = north) of the gully it fills, or absent}
##
## Optional, and leaving a massif unchanged when absent:
##   fall: the flanks' profile; above 1 hollower under a sharper summit, below 1
##       a rounder dome
##   glacier_form: "tongue" for ice lying on the mountain between the two ridges
##       of its gully (surfaces "ice" and "moraine") instead of the ribbon
##   scree: fans of broken stone at the foot of the gullies (surface "scree")
##   forest: fraction of the way down where a fir-toothed wood begins (surface
##       "forest")
## The overlays carry UV.x = -5 (ice: -1..1) so that a material can draw them a
## little towards the eye, clear of the flank under them.

const RINGS := [0.0, 0.16, 0.34, 0.52, 0.74, 1.0]  ## fractions from summit to foot


static func build(parent: Node3D, spec: Dictionary, material: Callable) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = spec.seed
	var ridges: int = spec.get("ridges", 8)
	var spokes := ridges * 2
	var h: float = spec.height
	var radius: float = spec.radius
	var snow: float = spec.get("snow", 0.45)
	var apex := Vector3(rng.randf_range(-0.2, 0.2) * radius, h, rng.randf_range(-0.15, 0.15) * radius)

	# Points down every spoke; even spokes are ridges, odd ones gullies.
	var lines: Array = []
	var lengths := PackedFloat32Array()
	for i in spokes:
		var a := TAU * (i + rng.randf_range(-0.4, 0.4)) / spokes
		var out := Vector3(sin(a), 0, -cos(a))
		var ridge := i % 2 == 0
		var reach := radius * (rng.randf_range(0.75, 1.55) if ridge else rng.randf_range(0.5, 0.82))
		# Some ridges carry a shoulder, others fall away.
		var shoulder := rng.randf_range(-0.05, 0.2) if ridge else rng.randf_range(-0.06, 0.03)
		var line: Array[Vector3] = []
		for k in RINGS.size():
			var t: float = RINGS[k]
			var p := apex.lerp(out * reach, t)
			# Concave flanks, steep under the summit.
			var fall := pow(t, (0.82 if ridge else 0.66) / float(spec.get("fall", 1.0)))
			p.y = h * (1.0 - fall)
			if k > 0 and k < RINGS.size() - 1:
				p.y += (shoulder * sin(PI * t) + rng.randf_range(-0.03, 0.03)) * h
				p += Vector3(-out.z, 0, out.x) * rng.randf_range(-0.05, 0.05) * radius * t
			line.append(p)
		lines.append(line)
		# Where the snow ends on this spoke: tongues in the gullies, the rock
		# ribs showing between them.
		lengths.append(clampf(snow * (rng.randf_range(0.6, 0.85) if ridge else rng.randf_range(1.1, 1.5)), 0.08, 0.95))

	var kit := MeshKit.new()
	for i in spokes:
		var j := (i + 1) % spokes
		var a: Array = lines[i]
		var b: Array = lines[j]
		for k in RINGS.size() - 1:
			_band(kit, a, b, k, lengths[i], lengths[j])
	if spec.has("glacier"):
		if spec.get("glacier_form", "") == "tongue":
			_tongue(kit, lines, spec.glacier)
		else:
			_glacier(kit, lines, spec.glacier, h, radius)
	if spec.get("scree", false):
		_scree(kit, lines, rng)
	if spec.has("forest"):
		_forest(kit, lines, spec.forest, rng)
	var mi := MeshInstance3D.new()
	mi.mesh = kit.build(material)
	mi.position = spec.pos
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


## The part of a spoke at height fraction `fall` of the way down (in ring terms).
static func _at(line: Array, t: float) -> Vector3:
	for k in RINGS.size() - 1:
		if t <= RINGS[k + 1]:
			return (line[k] as Vector3).lerp(line[k + 1], (t - RINGS[k]) / (RINGS[k + 1] - RINGS[k]))
	return line[-1]


## One band between two spokes, split along the snow's edge.
static func _band(kit: MeshKit, a: Array, b: Array, k: int, snow_a: float, snow_b: float) -> void:
	var t0: float = RINGS[k]
	var t1: float = RINGS[k + 1]
	var ma := clampf(snow_a, t0, t1)
	var mb := clampf(snow_b, t0, t1)
	var pa := _at(a, ma)
	var pb := _at(b, mb)
	_quad(kit, "snow", a[k], b[k], pb, pa)
	_quad(kit, "rock", pa, pb, b[k + 1], a[k + 1])


static func _quad(kit: MeshKit, mat: String, a: Vector3, b: Vector3, c: Vector3, d: Vector3) -> void:
	_tri(kit, mat, a, b, c)
	_tri(kit, mat, a, c, d)


static func _tri(kit: MeshKit, mat: String, a: Vector3, b: Vector3, c: Vector3,
		ua := Vector2(-10, 0), ub := Vector2(-10, 0), uc := Vector2(-10, 0)) -> void:
	var n := (c - a).cross(b - a)
	if n.length_squared() < 1e-4:
		return
	n = n.normalized()
	# A mountain's faces look upwards, and only that side is drawn (materials
	# should cull back faces: at kilometres the far flank fights through).
	if n.y < 0.0:
		n = -n
		var t := b
		b = c
		c = t
		var u := ub
		ub = uc
		uc = u
	var i := kit.vertex(mat, a, n, Color.WHITE, ua)
	kit.vertex(mat, b, n, Color.WHITE, ub)
	kit.vertex(mat, c, n, Color.WHITE, uc)
	kit.index(mat, i, i + 1, i + 2)


## A tongue of ice down the gully nearest `bearing`, laid a little proud of it.
static func _glacier(kit: MeshKit, lines: Array, bearing: float, h: float, radius: float) -> void:
	var best := 1
	var off := 10.0
	for i in range(1, lines.size(), 2):
		var p: Vector3 = lines[i][-1]
		var d := absf(angle_difference(atan2(p.x, -p.z), bearing))
		if d < off:
			off = d
			best = i
	var gully: Array = lines[best]
	var out := (gully[-1] as Vector3)
	out.y = 0.0
	out = out.normalized()
	var across := Vector3(-out.z, 0, out.x)
	var steps := 16
	var along := 0.0
	var prev: Array = []
	for s in steps + 1:
		var t := 0.1 + 0.72 * s / steps
		var c := _at(gully, t) + out * radius * 0.07 + Vector3(0, h * 0.012, 0)
		var w := radius * (0.035 + 0.1 * sin(PI * pow(float(s) / steps, 0.8))) * (1.0 + 0.18 * sin(s * 2.1))
		var bend := across * radius * 0.04 * sin(s * 0.7)
		var row := [c + bend - across * w, c + bend + out * radius * 0.03 + Vector3(0, h * 0.012, 0), c + bend + across * w]
		if s > 0:
			var next := along + (row[1] as Vector3).distance_to(prev[1])
			for e in 2:
				var u0 := e - 1.0
				_tri(kit, "ice", prev[e], prev[e + 1], row[e + 1], Vector2(u0, along), Vector2(u0 + 1.0, along), Vector2(u0 + 1.0, next))
				_tri(kit, "ice", prev[e], row[e + 1], row[e], Vector2(u0, along), Vector2(u0 + 1.0, next), Vector2(u0, next))
			along = next
		prev = row


## The odd spoke (a gully) whose foot lies nearest the compass `bearing`.
static func _gully(lines: Array, bearing: float) -> int:
	var best := 1
	var off := 10.0
	for i in range(1, lines.size(), 2):
		var p: Vector3 = lines[i][-1]
		var d := absf(angle_difference(atan2(p.x, -p.z), bearing))
		if d < off:
			off = d
			best = i
	return best


## A point on the flank, `u` spokes round from gully `g` (1 is the ridge beside
## it, 2 the next gully), at `t` of the way down.
static func _on(lines: Array, g: int, u: float, t: float) -> Vector3:
	var step := 1 if u > 0.0 else -1
	var near := posmod(g + step * int(absf(u)), lines.size())
	var far := posmod(near + step, lines.size())
	return _at(lines[near], t).lerp(_at(lines[far], t), fposmod(absf(u), 1.0))


## A glacier: wide in its basin under the summit, narrowing down the gully,
## ending in a rounded snout; darker moraine along its sides.
static func _tongue(kit: MeshKit, lines: Array, bearing: float) -> void:
	var g := _gully(lines, bearing)
	var top := 0.16
	var foot := 0.76
	var steps := 22
	var cols := 12
	var rows: Array = []
	var along: Array[float] = []
	var run := 0.0
	for s in steps + 1:
		var f := float(s) / steps
		var t := lerpf(top, foot, f)
		# Half width in spokes: a basin over two gullies, then a tongue in one.
		var w := lerpf(2.7, 0.55, smoothstep(0.0, 0.6, f)) + 0.2 * sin(PI * clampf((f - 0.65) / 0.35, 0.0, 1.0))
		# A ragged edge along the sides.
		w *= 1.0 + 0.09 * sin(f * 23.0) + 0.05 * sin(f * 57.0)
		w *= sqrt(maxf(1.0 - pow(maxf(f - 0.78, 0.0) / 0.22, 2.0), 0.02))
		var row: Array[Vector3] = []
		for c in cols + 1:
			row.append(_on(lines, g, lerpf(-w, w, float(c) / cols), t))
		if s > 0:
			run += row[cols / 2].distance_to(rows[-1][cols / 2])
		rows.append(row)
		along.append(run)
	for s in steps:
		var a: Array = rows[s]
		var b: Array = rows[s + 1]
		for c in cols:
			var u0 := lerpf(-1.0, 1.0, float(c) / cols)
			var u1 := lerpf(-1.0, 1.0, float(c + 1) / cols)
			var mat := "moraine" if (c == 0 or c == cols - 1) and s > steps / 3 else "ice"
			_tri(kit, mat, a[c], a[c + 1], b[c + 1], Vector2(u0, along[s]), Vector2(u1, along[s]), Vector2(u1, along[s + 1]))
			_tri(kit, mat, a[c], b[c + 1], b[c], Vector2(u0, along[s]), Vector2(u1, along[s + 1]), Vector2(u0, along[s + 1]))


static func _scree(kit: MeshKit, lines: Array, rng: RandomNumberGenerator) -> void:
	var flag := Vector2(-5, 0)
	for i in range(1, lines.size(), 2):
		if rng.randf() < 0.3:
			continue
		var head := rng.randf_range(0.5, 0.66)
		var foot := rng.randf_range(0.82, 0.95)
		var wide := rng.randf_range(0.35, 0.7)
		var prev: Array[Vector3] = [_on(lines, i, -0.05, head), _on(lines, i, 0.05, head)]
		for k in range(1, 4):
			var t := lerpf(head, foot, k / 3.0)
			var w := wide * k / 3.0
			var row: Array[Vector3] = [_on(lines, i, -w, t), _on(lines, i, w, t)]
			var mid := _at(lines[i], t)
			_tri(kit, "scree", prev[0], _at(lines[i], lerpf(head, foot, (k - 1) / 3.0)), mid, flag, flag, flag)
			_tri(kit, "scree", prev[0], mid, row[0], flag, flag, flag)
			_tri(kit, "scree", _at(lines[i], lerpf(head, foot, (k - 1) / 3.0)), prev[1], mid, flag, flag, flag)
			_tri(kit, "scree", prev[1], row[1], mid, flag, flag, flag)
			prev = row


static func _forest(kit: MeshKit, lines: Array, from: float, rng: RandomNumberGenerator) -> void:
	var flag := Vector2(-5, 0)
	var teeth := 6
	for i in lines.size():
		var j := (i + 1) % lines.size()
		var a: Array = lines[i]
		var b: Array = lines[j]
		# The wood climbs higher in the gullies than on the ribs.
		var ta := from + (0.06 if i % 2 == 0 else -0.05)
		var tb := from + (0.06 if j % 2 == 0 else -0.05)
		for k in teeth:
			var u0 := float(k) / teeth
			var u1 := float(k + 1) / teeth
			var um := (u0 + u1) * 0.5
			var at := func(u: float, t: float) -> Vector3: return _at(a, t).lerp(_at(b, t), u)
			var h0 := lerpf(ta, tb, u0) + rng.randf_range(0.0, 0.02)
			var h1 := lerpf(ta, tb, u1) + rng.randf_range(0.0, 0.02)
			var peak := lerpf(ta, tb, um) - rng.randf_range(0.02, 0.06)
			var low := 0.999
			_tri(kit, "forest", at.call(u0, h0), at.call(um, peak), at.call(u1, h1), flag, flag, flag)
			# Down to the foot, following the flank's own bends.
			var y0 := h0
			var y1 := h1
			for r: float in [0.74, low]:
				var n0 := maxf(y0, r)
				var n1 := maxf(y1, r)
				_tri(kit, "forest", at.call(u0, y0), at.call(u1, y1), at.call(u1, n1), flag, flag, flag)
				_tri(kit, "forest", at.call(u0, y0), at.call(u1, n1), at.call(u0, n0), flag, flag, flag)
				y0 = n0
				y1 = n1
