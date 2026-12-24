extends RefCounted
## The inner canyon: everything beyond the White Rim's foot, down to the river
## and up the far side. Height is a function of the distance to the river's
## middle (route.json "geo"), so the terraces follow every bend as contour
## lines do; the ground the gooseneck holds has steps of its own, and below the
## road's side a ceiling keeps the fall under the White Rim.
##
## A higher quality level may refine it through CELLS_X, CELLS_Z (finer cells),
## FAR and NECK (more steps) and river() (more bands); nothing else reads them.

const HALF_WIDTH := 85.0  ## m of water each side of the river's middle
const BED := -281.0
const WATER := -277.0
## [m out from the water, height]: pairs of close points are cliffs.
const FAR := [[0.0, -278.0], [22.0, -276.0], [34.0, -262.0], [80.0, -250.0], [94.0, -214.0], [170.0, -198.0],
	[184.0, -152.0], [256.0, -134.0], [270.0, -94.0], [356.0, -74.0], [372.0, -14.0], [388.0, -2.0], [430.0, -1.5]]
## The ground the loop holds stays low enough for the far water to show past it.
const NECK := [[0.0, -278.0], [18.0, -274.0], [32.0, -246.0], [62.0, -234.0], [74.0, -204.0], [104.0, -194.0],
	[116.0, -163.0], [130.0, -148.0], [180.0, -146.0]]
## The road's side of the river: low steps that follow the bends, so that the
## floor under the overlook is drawn by contour lines and hides no water.
## The treads start every 23 m of height; canyon.gdshaderinc tints them so.
const NEAR := [[0.0, -278.0], [22.0, -276.0], [34.0, -262.0], [80.0, -252.0], [92.0, -239.0], [170.0, -229.0],
	[182.0, -216.0], [290.0, -206.0], [302.0, -193.0], [450.0, -183.0], [462.0, -170.0], [640.0, -160.0]]
## [m south of the White Rim's edge, the highest the ground may stand].
const CEILING := [[0.0, -62.0], [28.0, -88.0], [42.0, -114.0], [130.0, -126.0], [146.0, -154.0], [420.0, -168.0],
	[436.0, -190.0], [900.0, -208.0], [1300.0, -204.0], [1800.0, 40.0]]
## Columns of the mesh: [from x, to x, cell]; rows: [from z, to z, cell].
const CELLS_X := [[-7000.0, -1800.0, 80.0], [-1800.0, 400.0, 36.0], [400.0, 1000.0, 22.0], [1000.0, 3400.0, 13.0],
	[3400.0, 4400.0, 32.0], [4400.0, 9000.0, 80.0]]
const CELLS_Z := [[950.0, 1250.0, 20.0], [1250.0, 3300.0, 14.0], [3300.0, 4500.0, 24.0], [4500.0, 5500.0, 70.0]]
const BUCKET := 300.0
const REACH := 2  ## buckets searched each way: beyond that the profile is level

var water := PackedVector2Array()
var neck := PackedVector2Array()
var edge: Callable  ## x -> the White Rim's edge, z
var xs := PackedFloat32Array()
var zs := PackedFloat32Array()
var _buckets := {}  ## Vector2i -> PackedInt32Array of segments


func _init(geo: Dictionary, p_edge: Callable) -> void:
	edge = p_edge
	for p: Array in geo.river:
		water.append(Vector2(p[0], p[1]))
	for p: Array in geo.neck:
		neck.append(Vector2(p[0], p[1]))
	for i in water.size() - 1:
		var a := Vector2i((water[i] / BUCKET).floor())
		var b := Vector2i((water[i + 1] / BUCKET).floor())
		for key: Vector2i in ([a] if a == b else [a, b]):
			if not _buckets.has(key):
				_buckets[key] = PackedInt32Array()
			_buckets[key].append(i)
	xs = _spread(CELLS_X)
	zs = _spread(CELLS_Z)


static func _spread(runs: Array) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	for run: Array in runs:
		var n := ceili((run[1] - run[0]) / run[2])
		for i in n:
			out.append(lerpf(run[0], run[1], float(i) / n))
	out.append(runs[-1][1])
	return out


## The nearest point of the river's middle; far away if none is within reach.
func nearest(p: Vector2) -> Vector2:
	var at := Vector2i((p / BUCKET).floor())
	var best := Vector2(1e6, 1e6)
	var best_d := 1e12
	for dz in range(-REACH, REACH + 1):
		for dx in range(-REACH, REACH + 1):
			for i: int in _buckets.get(at + Vector2i(dx, dz), PackedInt32Array()):
				var q := Geometry2D.get_closest_point_to_segment(p, water[i], water[i + 1])
				var d := p.distance_squared_to(q)
				if d < best_d:
					best_d = d
					best = q
	return best


static func _profile(table: Array, t: float) -> float:
	if t <= table[0][0]:
		return table[0][1]
	for i in range(1, table.size()):
		if t <= table[i][0]:
			return lerpf(table[i - 1][1], table[i][1], (t - table[i - 1][0]) / (table[i][0] - table[i - 1][0]))
	return table[-1][1]


func height(x: float, z: float) -> float:
	var p := Vector2(x, z)
	var q := nearest(p)
	var d := p.distance_to(q) - HALF_WIDTH
	if d <= 0.0:
		return BED
	if Geometry2D.is_point_in_polygon(p, neck):
		return _profile(NECK, d)
	var table: Array = NEAR if _ours(p, q) else FAR
	return minf(_profile(table, d), _profile(CEILING, z - float(edge.call(x))))


## Whether `p`, whose nearest point of the river is `q`, lies on the road's side
## (the river runs west to east: its left).
func _ours(p: Vector2, q: Vector2) -> bool:
	if q.x > 1e5:
		return p.y < 3200.0
	var i := _segment(q)
	var way := (water[mini(i + 1, water.size() - 1)] - water[maxi(i, 0)])
	return way.cross(p - q) < 0.0


func _segment(q: Vector2) -> int:
	var at := Vector2i((q / BUCKET).floor())
	var best := 0
	var best_d := 1e12
	for dz in range(-1, 2):
		for dx in range(-1, 2):
			for i: int in _buckets.get(at + Vector2i(dx, dz), PackedInt32Array()):
				var d := q.distance_squared_to(Geometry2D.get_closest_point_to_segment(q, water[i], water[i + 1]))
				if d < best_d:
					best_d = d
					best = i
	return best


## A vertex of the mesh: moved onto the lip or the foot of a cliff if one
## passes close by, so that edges are crisp and follow the river.
func _vertex(x: float, z: float, cell: float) -> Vector3:
	var p := Vector2(x, z)
	var q := nearest(p)
	var d := p.distance_to(q) - HALF_WIDTH
	var table: Array = NECK if Geometry2D.is_point_in_polygon(p, neck) else (NEAR if _ours(p, q) else FAR)
	if d > -cell and d < table[-1][0] + cell:
		var best := cell * 0.55
		var knot := NAN
		for e: Array in table:
			if absf(d - e[0]) < best:
				best = absf(d - e[0])
				knot = e[0]
		if not is_nan(knot):
			p = q + (p - q).normalized() * (knot + HALF_WIDTH + (0.05 if knot > 0.0 else -0.05))
	return Vector3(p.x, height(p.x, p.y), p.y)


## The columns `from` to `to` of the grid: terrain.gd's job.
func piece(from: int, to: int) -> Array:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	var rows := zs.size()
	var hidden := PackedByteArray()
	for i in range(from, to + 1):
		var cell_x := xs[mini(i + 1, xs.size() - 1)] - xs[maxi(i - 1, 0)]
		var lip := float(edge.call(xs[i]))
		for j in rows:
			var cell := minf(cell_x * 0.5, zs[mini(j + 1, rows - 1)] - zs[maxi(j - 1, 0)])
			var under := zs[j] < lip - 30.0
			var at := Vector3(xs[i], -90.0, zs[j]) if under else _vertex(xs[i], zs[j], cell)
			hidden.append(1 if under else 0)
			v.append(at)
			nor.append(Vector3.UP)
			# The caps are the White Rim's pale rock, the far plateau its dirt.
			var kind := 0.0
			if at.y > -15.0:
				kind = 1.0 if at.y > -1.8 and at.y < -1.2 else 0.5
			col.append(Color(kind, 0.0, 0.0, 1.0))
	for i in to - from:
		for j in rows - 1:
			var a := i * rows + j
			var b := a + rows
			if hidden[a] and hidden[b] and hidden[a + 1] and hidden[b + 1]:
				continue
			# Split along the more level diagonal: cliffs stay in one face.
			if absf(v[a].y - v[b + 1].y) <= absf(v[b].y - v[a + 1].y):
				idx.append_array([a, b, b + 1, a, b + 1, a + 1])
			else:
				idx.append_array([a, b, a + 1, b, b + 1, a + 1])
	return [v, nor, col, idx, false]


## The water: three flat tones, sand inside the bends and a thin broken green
## along the banks.
func river(kit: MeshKit) -> void:
	var n := water.size()
	var side := PackedVector2Array()  # to the left of the way down
	var bend := PackedFloat32Array()  # radians over 150 m, to the left
	for i in n:
		var t := (water[mini(i + 1, n - 1)] - water[maxi(i - 1, 0)]).normalized()
		side.append(Vector2(-t.y, t.x))
		var before := (water[i] - water[maxi(i - 3, 0)]).normalized()
		var after := (water[mini(i + 3, n - 1)] - water[i]).normalized()
		bend.append(before.angle_to(after) if i > 2 and i < n - 3 else 0.0)
	var noise := func(i: int, seed_: int) -> float:
		var f := i / 6.0
		var k := floori(f)
		var a := float(hash(Vector2i(k, seed_)) % 1000) / 1000.0
		var b := float(hash(Vector2i(k + 1, seed_)) % 1000) / 1000.0
		return lerpf(a, b, f - k)
	for i in n - 1:
		if water[i].x < -7000.0 or water[i].x > 9000.0:
			continue
		var band := func(one: Array, two: Array, y: float, colour: Color) -> void:
			var a: Vector2 = water[i] + side[i] * one[0]
			var b: Vector2 = water[i + 1] + side[i + 1] * two[0]
			var c: Vector2 = water[i + 1] + side[i + 1] * two[1]
			var d: Vector2 = water[i] + side[i] * one[1]
			kit.quad("r", Vector3(a.x, y, a.y), Vector3(b.x, y, b.y), Vector3(c.x, y, c.y), Vector3(d.x, y, d.y), colour)
		band.call([-HALF_WIDTH - 2.0, HALF_WIDTH + 2.0], [-HALF_WIDTH - 2.0, HALF_WIDTH + 2.0], WATER, Color("#5b5d47"))
		# The sky on the water: long broad pools of it that swell and close, not
		# a line down the middle.
		var sheen := func(k: int) -> Array:
			var mid: float = (noise.call(k, 1) - 0.5) * 90.0
			var half: float = maxf(noise.call(int(k * 0.6), 2) - 0.28, 0.0) * 140.0
			return [clampf(mid - half, -HALF_WIDTH, HALF_WIDTH), clampf(mid + half, -HALF_WIDTH, HALF_WIDTH)]
		var here: Array = sheen.call(i)
		var there: Array = sheen.call(i + 1)
		if here[1] > here[0] or there[1] > there[0]:
			band.call(here, there, WATER + 0.1, Color("#9daaa7"))
		# The outer wall's shade; on the inside shallows, then a bar of sand.
		var turn := func(k: int) -> Array:
			var amount := clampf(absf(bend[k]) * 1.6, 0.0, 1.0)
			return [signf(bend[k]), amount]
		var one: Array = turn.call(i)
		var two: Array = turn.call(i + 1)
		band.call([-one[0] * (HALF_WIDTH - 30.0 * one[1]), -one[0] * HALF_WIDTH],
			[-two[0] * (HALF_WIDTH - 30.0 * two[1]), -two[0] * HALF_WIDTH], WATER + 0.2, Color("#434735"))
		var inside := func(t: Array, width: float) -> Array:
			return [t[0] * (HALF_WIDTH - width * maxf(t[1] - 0.15, 0.0)), t[0] * (HALF_WIDTH + 2.0)]
		if one[1] > 0.15 or two[1] > 0.15:
			band.call(inside.call(one, 70.0), inside.call(two, 70.0), WATER + 0.3, Color("#7d7854"))
			var bar_a: float = 32.0 + noise.call(i, 3) * 40.0
			var bar_b: float = 32.0 + noise.call(i + 1, 3) * 40.0
			band.call(inside.call(one, bar_a), inside.call(two, bar_b), WATER + 0.4, Color("#c4a578"))
		# A soft edge: wet mud, then a thin dark line of tamarisk and willow.
		for s: float in [-1.0, 1.0]:
			var mud := func(k: int) -> float:
				return HALF_WIDTH - 3.0 - float(noise.call(k, 11 + int(s))) * 9.0
			band.call([s * mud.call(i), s * HALF_WIDTH], [s * mud.call(i + 1), s * HALF_WIDTH], WATER + 0.5, Color("#77684b"))
			var wide := func(k: int) -> float:
				var w: float = noise.call(k, 5 + int(s))
				return 3.0 + maxf(w - 0.35, 0.0) * 20.0
			band.call([s * (HALF_WIDTH - 2.0), s * (HALF_WIDTH + wide.call(i))],
				[s * (HALF_WIDTH - 2.0), s * (HALF_WIDTH + wide.call(i + 1))], WATER + 2.6,
				Color("#3c4a2c") if noise.call(i, 9) > 0.45 else Color("#4f5c36"))
