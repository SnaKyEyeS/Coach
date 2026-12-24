extends RefCounted
## The inner canyon: everything beyond the White Rim's foot, down to the river
## and up the far side. Height is a function of the distance to the river's
## middle (route.json "geo"), so the terraces follow every bend as contour
## lines do; the ground the gooseneck holds has steps of its own, and below the
## road's side a ceiling keeps the fall under the White Rim.
##
## A higher quality level may refine it through CELLS_X, CELLS_Z (finer cells),
## FAR and NECK (more steps) and river() (more bands); nothing else reads them.

const HALF_WIDTH := 50.0  ## m of water each side of the river's middle
const BED := -281.0
const WATER := -277.0
## [m out from the water, height]: pairs of close points are cliffs.
const FAR := [[0.0, -278.0], [14.0, -276.0], [22.0, -256.0], [80.0, -246.0], [94.0, -205.0], [200.0, -192.0],
	[206.0, -182.0], [290.0, -170.0], [306.0, -100.0], [380.0, -84.0], [392.0, -14.0], [408.0, -2.0], [450.0, -1.5]]
## The long table the loop holds: two cliffs and a pale cap.
const NECK := [[0.0, -278.0], [10.0, -272.0], [20.0, -234.0], [38.0, -226.0], [46.0, -182.0], [62.0, -172.0],
	[70.0, -147.0], [400.0, -146.0]]
## The road's side of the river: per rank one tall cliff and thin ledges.
const NEAR := [[0.0, -278.0], [16.0, -276.0], [26.0, -250.0], [70.0, -246.0], [74.0, -236.0], [150.0, -228.0],
	[162.0, -196.0], [300.0, -188.0], [306.0, -180.0], [420.0, -176.0], [434.0, -155.0], [640.0, -153.0]]
## [m south of the White Rim's edge, the highest the ground may stand]: the
## near wall falls in clear cliffs and benches.
const CEILING := [[0.0, -68.0], [18.0, -70.0], [22.0, -108.0], [92.0, -114.0], [98.0, -150.0], [230.0, -160.0],
	[238.0, -202.0], [700.0, -214.0], [1300.0, -208.0], [1800.0, 40.0]]
## Columns of the mesh: [from x, to x, cell]; rows: [from z, to z, cell].
const CELLS_X := [[-7000.0, -1800.0, 80.0], [-1800.0, 400.0, 36.0], [400.0, 700.0, 20.0], [700.0, 4400.0, 9.0],
	[4400.0, 9000.0, 80.0]]
const CELLS_Z := [[950.0, 1100.0, 20.0], [1100.0, 3400.0, 9.0], [3400.0, 4500.0, 24.0], [4500.0, 5500.0, 70.0]]
const OVERLOOK := Vector2(1350, 1450)
## The ground under and beside the river road.
const FLOOR := 12.0  ## m level each side of its middle: wider than a cell's diagonal less the track
const FILL := 1.6  ## m down per m out, the debris under it
const CUT_FACE := 2.4  ## m up per m out, the rock cut over it
const ROAD_BUCKET := 100.0
const BUCKET := 300.0
const REACH := 2  ## buckets searched each way: beyond that the profile is level

var water := PackedVector2Array()
var neck := PackedVector2Array()
var edge: Callable  ## x -> the White Rim's edge, z
var xs := PackedFloat32Array()
var zs := PackedFloat32Array()
var _buckets := {}  ## Vector2i -> PackedInt32Array of segments
var _road := PackedVector3Array()  ## x, height, z
var _road_buckets := {}  ## Vector2i -> PackedInt32Array of segments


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
	for k in range(0, geo.river_road.size(), 2):
		var p: Array = geo.river_road[k]
		_road.append(Vector3(p[0], p[2], p[1]))
	for i in _road.size() - 1:
		var at := Vector2i((Vector2(_road[i].x, _road[i].z) / ROAD_BUCKET).floor())
		for dz in range(-1, 2):
			for dx in range(-1, 2):
				var key := at + Vector2i(dx, dz)
				if not _road_buckets.has(key):
					_road_buckets[key] = PackedInt32Array()
				_road_buckets[key].append(i)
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


## The ground at (x, z), `natural` there, shaped to carry the river road:
## [height, mark] with mark 1 on the road's floor, -0.75 on rock cut over it,
## -0.3 on debris under it, 0 untouched.
func shaped(x: float, z: float, natural: float) -> Vector2:
	var p := Vector2(x, z)
	var best := 1e12
	var y := 0.0
	for i: int in _road_buckets.get(Vector2i((p / ROAD_BUCKET).floor()), PackedInt32Array()):
		var a := Vector2(_road[i].x, _road[i].z)
		var b := Vector2(_road[i + 1].x, _road[i + 1].z)
		var t := clampf((p - a).dot(b - a) / maxf(a.distance_squared_to(b), 0.01), 0.0, 1.0)
		var d := p.distance_squared_to(a.lerp(b, t))
		if d < best:
			best = d
			y = lerpf(_road[i].y, _road[i + 1].y, t) - 0.3
	var out := sqrt(best) - FLOOR
	if out <= 0.0:
		return Vector2(y, 1.0)
	if natural < y:
		# Debris just under the road; further down it is the rock's own face.
		var fill := y - out * FILL
		if fill <= natural:
			return Vector2(natural, 0.0)
		return Vector2(fill, -0.3 if out * FILL < 12.0 else 0.0)
	var face := y + out * CUT_FACE
	return Vector2(face, -0.75) if face < natural else Vector2(natural, 0.0)


func height(x: float, z: float) -> float:
	return shaped(x, z, _natural(x, z)).x


func _natural(x: float, z: float) -> float:
	var p := Vector2(x, z)
	var q := nearest(p)
	var d := p.distance_to(q) - HALF_WIDTH
	if d <= 0.0:
		return BED
	if Geometry2D.is_point_in_polygon(p, neck):
		return _profile(NECK, _ragged(p, d))
	var table: Array = NEAR if _ours(p, q) else FAR
	var lip := float(edge.call(x))
	return minf(_profile(table, _ragged(p, d)), _profile(CEILING, _ragged(p, z - lip)))


## Value noise over the map, 0 to 1.
static func _noise(p: Vector2, seed_: int) -> float:
	var c := Vector2i(p.floor())
	var f := p - p.floor()
	f = f * f * (Vector2(3, 3) - 2.0 * f)
	var at := func(dx: int, dy: int) -> float:
		return float(hash(Vector3i(c.x + dx, c.y + dy, seed_)) % 1000) / 1000.0
	return lerpf(lerpf(at.call(0, 0), at.call(1, 0), f.x), lerpf(at.call(0, 1), at.call(1, 1), f.x), f.y)


## `d`, the distance a profile is read at, made unequal: steps wander, and a
## gully cuts back into them here and there. The first metres are left alone.
func _ragged(p: Vector2, d: float) -> float:
	var free := smoothstep(14.0, 60.0, d)
	var out := d + (_noise(p / 210.0, 3) - 0.5) * 80.0 * free + (_noise(p / 60.0, 5) - 0.5) * 22.0 * free
	return out - smoothstep(0.66, 0.86, _noise(p / 85.0, 9)) * 75.0 * free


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
	if d > -cell and d < table[-1][0] + cell and shaped(x, z, 1e6).y == 0.0 and shaped(x, z, -1e6).y == 0.0:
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
			# COLOR.g here: in the shadow of the near wall.
			var shade := 1.0 if at.y < -62.0 and at.z - lip < 62.0 + _noise(Vector2(at.x, 0) / 70.0, 7) * 60.0 else 0.0
			# A shaped vertex carries the road's marks instead (see the shader).
			var mark := 0.0
			if not under:
				# Read off the height itself: on the floor, or the face or
				# debris it was shaped to.
				var road := shaped(at.x, at.z, 1e6)
				var low := shaped(at.x, at.z, -1e6)
				if road.y > 0.0:
					mark = 1.0
				elif absf(road.x - at.y) < 0.05:
					mark = road.y
				elif absf(low.x - at.y) < 0.05:
					mark = low.y
			if mark > 0.0:
				col.append(Color(1.0, 1.0, 0.0, 1.0))
			else:
				col.append(Color(kind, shade if mark == 0.0 else 0.0, -mark, 1.0))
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
		band.call([-HALF_WIDTH - 2.0, HALF_WIDTH + 2.0], [-HALF_WIDTH - 2.0, HALF_WIDTH + 2.0], WATER, Color("#6f8a7a"))
		# Which side lies away from the overlook.
		var away := signf(side[i].dot(water[i] - OVERLOOK))
		if away == 0.0:
			away = 1.0
		# The sky lies on the far half of each reach, the near bank shades it.
		var sheen := func(k: int) -> Array:
			var inner: float = HALF_WIDTH * (0.05 + float(noise.call(k, 2)) * 0.45)
			return [away * inner, away * (HALF_WIDTH - 4.0)]
		band.call(sheen.call(i), sheen.call(i + 1), WATER + 0.1, Color("#b9c9c4"))
		var dark := func(k: int) -> Array:
			var wide: float = 8.0 + float(noise.call(k, 4)) * 18.0
			return [-away * (HALF_WIDTH - wide), -away * HALF_WIDTH]
		band.call(dark.call(i), dark.call(i + 1), WATER + 0.2, Color("#3f4a45"))
		# Tan sand in a crescent on the inside of the bend.
		var turn := func(k: int) -> Array:
			var amount := clampf(absf(bend[k]) * 1.6, 0.0, 1.0)
			return [signf(bend[k]), amount]
		var one: Array = turn.call(i)
		var two: Array = turn.call(i + 1)
		if one[1] > 0.15 or two[1] > 0.15:
			var bar := func(t: Array) -> Array:
				return [t[0] * (HALF_WIDTH - 52.0 * clampf(t[1] - 0.15, 0.0, 0.75)), t[0] * (HALF_WIDTH + 3.0)]
			band.call(bar.call(one), bar.call(two), WATER + 0.4, Color("#c9a97c"))
		# A soft edge: wet mud, then a thin dark line of tamarisk and willow.
		for s: float in [-1.0, 1.0]:
			var mud := func(k: int) -> float:
				return HALF_WIDTH - 3.0 - float(noise.call(k, 11 + int(s))) * 9.0
			band.call([s * mud.call(i), s * HALF_WIDTH], [s * mud.call(i + 1), s * HALF_WIDTH], WATER + 0.5, Color("#8a7453"))
			var wide := func(k: int) -> float:
				var w: float = noise.call(k, 5 + int(s))
				return maxf(w - 0.4, 0.0) * 14.0
			band.call([s * (HALF_WIDTH - 2.0), s * (HALF_WIDTH + wide.call(i))],
				[s * (HALF_WIDTH - 2.0), s * (HALF_WIDTH + wide.call(i + 1))], WATER + 0.7,
				Color("#3c4a2c") if noise.call(i, 9) > 0.45 else Color("#4f5c36"))
