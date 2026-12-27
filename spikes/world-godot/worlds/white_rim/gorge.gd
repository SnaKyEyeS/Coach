extends RefCounted
## The inner canyon: everything beyond the White Rim's foot, down to the river
## and up the far side. Height is a function of the distance to the river's
## middle (geo.json), so the terraces follow every bend as contour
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
const CELLS_X := [[-7000.0, -1800.0, 80.0], [-1800.0, 400.0, 36.0], [400.0, 700.0, 22.0], [700.0, 4400.0, 13.0],
	[4400.0, 9000.0, 80.0]]
const CELLS_Z := [[950.0, 1100.0, 20.0], [1100.0, 3400.0, 14.0], [3400.0, 4500.0, 24.0], [4500.0, 5500.0, 70.0]]
const OVERLOOK := Vector2(1350, 1450)
## The river road: its shelf is a mesh of its own (shelf.gd).
const TRACK := 4.5  ## m each side that count as the road's floor
const CLEAR := 17.0  ## m each side the grid is sunk out of the shelf's way
const SUNK := 14.0
const HIDDEN := 29.0  ## m: short of shelf.gd's reach, where a wall covers the grid
const ROAD_BUCKET := 100.0
const BUCKET := 300.0
const REACH := 2  ## buckets searched each way: beyond that the profile is level

## Where the grid is sunk far out, on one side of the road: [the road's point,
## the way out, how far].
var opened: Array = []
## Road points about which the grid is left as it first was (wall.gd KEPT).
var kept := PackedVector2Array()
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


## [m to the river road's middle, its height there]: far if it is not near.
func near_road(p: Vector2) -> Vector2:
	var best := 1e12
	var y := 0.0
	for i: int in _road_buckets.get(Vector2i((p / ROAD_BUCKET).floor()), PackedInt32Array()):
		var a := Vector2(_road[i].x, _road[i].z)
		var b := Vector2(_road[i + 1].x, _road[i + 1].z)
		var t := clampf((p - a).dot(b - a) / maxf(a.distance_squared_to(b), 0.01), 0.0, 1.0)
		var d := p.distance_squared_to(a.lerp(b, t))
		if d < best:
			best = d
			y = lerpf(_road[i].y, _road[i + 1].y, t)
	return Vector2(sqrt(best), y)


func _road_height(p: Vector2) -> float:
	return near_road(p).y


func _is_kept(p: Vector2) -> bool:
	for q: Vector2 in kept:
		if p.distance_squared_to(q) < 3600.0:
			return true
	return false


## What a thing stands on.
func height(x: float, z: float) -> float:
	var road := near_road(Vector2(x, z))
	return road.y - 0.3 if road.x < TRACK else _natural(x, z)


## Where the mesh itself lies: its cells are 13 m, far coarser than the
## ground's own unevenness by the water.
func drawn(x: float, z: float) -> float:
	var i := clampi(xs.bsearch(x) - 1, 0, xs.size() - 2)
	var j := clampi(zs.bsearch(z) - 1, 0, zs.size() - 2)
	var cell := minf(xs[i + 1] - xs[i], zs[j + 1] - zs[j])
	var u := clampf((x - xs[i]) / (xs[i + 1] - xs[i]), 0.0, 1.0)
	var w := clampf((z - zs[j]) / (zs[j + 1] - zs[j]), 0.0, 1.0)
	return lerpf(lerpf(_vertex(xs[i], zs[j], cell).y, _vertex(xs[i + 1], zs[j], cell).y, u),
			lerpf(_vertex(xs[i], zs[j + 1], cell).y, _vertex(xs[i + 1], zs[j + 1], cell).y, u), w)


## What the grid draws: under the shelf it keeps out of the way.
func ground(x: float, z: float) -> float:
	var road := near_road(Vector2(x, z))
	var natural := _natural(x, z)
	# By the water the sunk strip would fill with it: just under the floor there.
	var deep := 1.5 if road.y < -262.0 else SUNK
	# And where it stands high, out to where the cliff over the shelf hides it.
	if road.x < CLEAR or (road.x < HIDDEN and natural > road.y + 3.0 and not _is_kept(Vector2(x, z))):
		return minf(natural, road.y - deep)
	for o: Array in opened:
		var to: Vector2 = Vector2(x, z) - o[0]
		var out: float = to.dot(o[1])
		if out > 0.0 and out < o[2] and absf(to.cross(o[1])) < 11.0:
			return minf(natural, _road_height(o[0]) - deep)
	return natural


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
	var y := minf(_profile(table, _ragged(p, d)), _profile(CEILING, _ragged(p, z - lip)))
	# The shore is uneven, so that the water finds its own line along it.
	if d < 40.0 and y < -272.0:
		y += (_noise(p / 13.0, 61) - 0.4) * 4.6 + (_noise(p / 37.0, 63) - 0.45) * 3.6
	# Behind the river road on a neck, sand lies: no slot down beside the road.
	if y < -275.0 and d > 16.0:
		var road := near_road(p)
		if road.x < 45.0 and road.y < -262.0:
			y = maxf(y, road.y - 4.2 - _noise(p / 11.0, 67))
	return y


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
	if d > -cell and d < table[-1][0] + cell and near_road(p).x > CLEAR + cell:
		var best := cell * 0.55
		var knot := NAN
		for e: Array in table:
			if absf(d - e[0]) < best:
				best = absf(d - e[0])
				knot = e[0]
		if not is_nan(knot):
			p = q + (p - q).normalized() * (knot + HALF_WIDTH + (0.05 if knot > 0.0 else -0.05))
	var y := ground(p.x, p.y)
	# By the river road the cliffs are seen from close under: their edges go in
	# and out and up and down, or they are ruled.
	var road := near_road(p).x
	# Cliffs only: on the flats what stands on the ground would be buried.
	if road > CLEAR + cell and road < 140.0 and d > 12.0 and y > -258.0 and not _is_kept(p):
		var jag := Vector2(_noise(p / 11.0, 71), _noise(p / 11.0, 73)) - Vector2(0.5, 0.5)
		p += jag * cell * 0.45
		y = ground(p.x, p.y) + (_noise(p / 9.0, 75) - 0.5) * 5.0
	return Vector3(p.x, y, p.y)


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
			# COLOR.a a shade under 1: beside the river, where low ground is wet.
			var wet := 0.95 if at.y < -270.0 and nearest(Vector2(at.x, at.z)).distance_to(Vector2(at.x, at.z)) < HALF_WIDTH + 10.0 else 1.0
			col.append(Color(kind, shade, 0.0, wet))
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


## The water: one sheet, its points carrying what the shader paints it from: in
## UV the metres down the river and to the left of its middle, in COLOR how it
## bends (to the left above a half) and the way to its left.
func river() -> Array:
	var n := water.size()
	var v := PackedVector3Array()
	var col := PackedColorArray()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var across := [-HALF_WIDTH - 2.0, -30.0, 0.0, 30.0, HALF_WIDTH + 2.0]
	var along := 0.0
	var rows := 0
	for i in n:
		if i > 0:
			along += water[i].distance_to(water[i - 1])
		if water[i].x < -7000.0 or water[i].x > 9000.0:
			continue
		var t := (water[mini(i + 1, n - 1)] - water[maxi(i - 1, 0)]).normalized()
		var side := Vector2(-t.y, t.x)
		var bend := 0.0
		if i > 2 and i < n - 3:
			bend = (water[i] - water[i - 3]).angle_to(water[i + 3] - water[i])
		# Positive angles turn from the river's way towards its `side`.
		var colour := Color(clampf(0.5 + bend * 0.6, 0.0, 1.0), side.x * 0.5 + 0.5, side.y * 0.5 + 0.5)
		for o: float in across:
			var p: Vector2 = water[i] + side * o
			v.append(Vector3(p.x, WATER, p.y))
			col.append(colour)
			uv.append(Vector2(along, o))
		if rows > 0:
			var k := (rows - 1) * across.size()
			for j in across.size() - 1:
				idx.append_array([k + j, k + j + across.size(), k + j + across.size() + 1,
						k + j, k + j + across.size() + 1, k + j + 1])
		rows += 1
	var nor := PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	return [v, nor, col, uv, idx]
