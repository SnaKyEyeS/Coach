class_name Landscape
extends RefCounted
## The shape of the land and what grows where. One height function serves the
## meshes and the placement of everything, so nothing floats.

const HALF_ROAD := 1.6
const CORRIDOR := 13.0
const GRID := 16.0
const FIELD := 105.0

var route: Route
var origin: Vector2
var size: Vector2i
var centre := Vector3.ZERO
var water := PackedVector3Array()  ## stream centre line, y = water level
var rules: Dictionary  ## the world's landform rules, see World.land_rules()

var _base := PackedFloat32Array()
var _noise := FastNoiseLite.new()
var _wood_noise := FastNoiseLite.new()
var field_image: Image
## A `snapshot` for the next Landscape to take instead of computing its own.
static var pending := {}
var restored := false  ## built from a cached snapshot

var _wet := {}  ## cells near enough to the stream for it to matter


func _init(r: Route, p_rules: Dictionary) -> void:
	var cached: Dictionary = pending if takes_snapshot() else {}
	pending = {}
	restored = not cached.is_empty()
	route = r
	rules = p_rules
	_noise.seed = 7
	_noise.frequency = 1.0 / 260.0
	_noise.fractal_octaves = 4
	_wood_noise.seed = 21
	_wood_noise.frequency = 1.0 / 170.0
	# A subclass with its own relief (World.make_land) builds it itself.
	if rules.get("own_relief", false):
		return
	_make_fields()
	var lo := Vector2(1e9, 1e9)
	var hi := Vector2(-1e9, -1e9)
	for p in r.pos:
		lo = lo.min(Vector2(p.x, p.z))
		hi = hi.max(Vector2(p.x, p.z))
	var mid := (lo + hi) * 0.5
	centre = Vector3(mid.x, 0.0, mid.y)
	origin = lo - Vector2(900, 900)
	size = Vector2i(((hi - lo + Vector2(1800, 1800)) / GRID).ceil()) + Vector2i.ONE
	if cached.is_empty():
		_make_base()
		_make_water()
		if rules.valley_slope > 0.0:
			_deepen_valley()
		_drop_views()
	else:
		_base = cached.base
		water = cached.water
	for w in water:
		for i in range(-1, 2):
			for j in range(-1, 2):
				_wet[Vector2i(floori(w.x / GRID) + i, floori(w.z / GRID) + j)] = true


## Whether a cached `snapshot` may be handed to this land. A subclass that
## changes the land after `super()` returns true here and returns at once when
## `restored` is set, since the snapshot already holds its changes.
func takes_snapshot() -> bool:
	return (get_script() as Script).resource_path.ends_with("core/landscape.gd")


func snapshot() -> Dictionary:
	return {"base": _base, "water": water}


## Grid nodes within `reach` metres of the road, roughly: 1 where near.
func _near_mask(reach: float) -> PackedByteArray:
	var mask := PackedByteArray()
	mask.resize(size.x * size.y)
	var r := ceili((reach + 40.0) / GRID)
	for i in range(0, route.pos.size(), 20):
		var ci := roundi((route.pos[i].x - origin.x) / GRID)
		var cj := roundi((route.pos[i].z - origin.y) / GRID)
		for j in range(maxi(cj - r, 0), mini(cj + r + 1, size.y)):
			for k in range(maxi(ci - r, 0), mini(ci + r + 1, size.x)):
				if (k - ci) * (k - ci) + (j - cj) * (j - cj) <= r * r:
					mask[j * size.x + k] = 1
	return mask


func _make_base() -> void:
	var samples := PackedVector3Array()
	for i in range(0, route.pos.size(), 20):
		samples.append(route.pos[i])
	_base.resize(size.x * size.y)
	for j in size.y:
		for i in size.x:
			var x := origin.x + i * GRID
			var z := origin.y + j * GRID
			var sum := 0.0
			var weight := 0.0
			var near := 1e9
			for p in samples:
				var d := (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)
				near = minf(near, d)
				var w := 1.0 / ((d + 900.0) * (d + 900.0))
				sum += p.y * w
				weight += w
			near = sqrt(near)
			var relief := smoothstep(30.0, 260.0, near)
			var h: float = sum / weight + _noise.get_noise_2d(x, z) * rules.relief * relief
			# Far from the road the land rises into the surrounding hills.
			h += smoothstep(420.0, 900.0, near) * rules.rise * (0.5 + _noise.get_noise_2d(z, x))
			_base[j * size.x + i] = h


func _make_water() -> void:
	var pts: Array = route.data.get("water", [])
	if pts.size() < 2:
		return
	var line := PackedVector2Array()
	for i in pts.size() - 1:
		var p0 := Vector2(pts[maxi(i - 1, 0)][0], pts[maxi(i - 1, 0)][1])
		var p1 := Vector2(pts[i][0], pts[i][1])
		var p2 := Vector2(pts[i + 1][0], pts[i + 1][1])
		var p3 := Vector2(pts[mini(i + 2, pts.size() - 1)][0], pts[mini(i + 2, pts.size() - 1)][1])
		for k in 24:
			line.append(p1.cubic_interpolate(p2, p0, p3, k / 24.0))
	# The stream lies below the lowest ground around it, the road included.
	var level := PackedFloat32Array()
	for p in line:
		var h := base_height(p.x, p.y)
		var n := route.nearest(p.x, p.y, 80.0)
		if n[0] < 80.0:
			h = minf(h, route.point(n[1]).y)
		level.append(h - 1.1)
	for i in line.size():
		var sum := 0.0
		var count := 0
		for j in range(maxi(i - 20, 0), mini(i + 21, line.size())):
			sum += level[j]
			count += 1
		water.append(Vector3(line[i].x, sum / count, line[i].y))
	# Carve the bed into the base grid.
	for w in water:
		var ci := roundi((w.x - origin.x) / GRID)
		var cj := roundi((w.z - origin.y) / GRID)
		for j in range(cj - 3, cj + 4):
			for i in range(ci - 3, ci + 4):
				if i < 0 or j < 0 or i >= size.x or j >= size.y:
					continue
				var d := Vector2(origin.x + i * GRID - w.x, origin.y + j * GRID - w.z).length()
				var t := smoothstep(12.0, 44.0, d)
				var k := j * size.x + i
				_base[k] = minf(_base[k], lerpf(w.y - 1.4, _base[k], t))


## Which side of the road a stretch looks out to: +1 right, -1 left, 0 none.
func open_side(s: float) -> float:
	for e: Dictionary in route.data.get("scenery", []):
		if s >= e.from and s < e.to:
			if not rules.falls.has(e.kind):
				return 0.0
			if e.has("view"):
				return e.view
			var mid: float = (e.from + e.to) * 0.5
			var a := route.point(mid) + route.right(mid) * 90.0
			var b := route.point(mid) - route.right(mid) * 90.0
			return 1.0 if base_height(a.x, a.z) < base_height(b.x, b.z) else -1.0
	return 0.0


## Where the route looks out, the land falls away on that side.
func _drop_views() -> void:
	if rules.falls.is_empty():
		return
	var lower := PackedFloat32Array(_base)
	var mask := _near_mask(200.0)
	for j in size.y:
		for i in size.x:
			if mask[j * size.x + i] == 0:
				continue
			var x := origin.x + i * GRID
			var z := origin.y + j * GRID
			var n := route.nearest(x, z, 200.0)
			var d: float = n[0]
			if d > 200.0 or d < 9.0:
				continue
			# Averaged along the road, so that the edges of the drop are soft.
			var drop := 0.0
			for k in range(-2, 3):
				var s: float = clampf(n[1] + k * 22.0, 0.0, route.length - 1.0)
				if open_side(s) == n[2]:
					drop += rules.falls.get(route.scenery(s), 0.0)
			drop /= 5.0
			if drop <= 0.0:
				continue
			var floor_y := route.point(n[1]).y - drop * smoothstep(9.0, 80.0, d)
			var t := 1.0 - smoothstep(120.0, 200.0, d)
			var k2 := j * size.x + i
			lower[k2] = minf(_base[k2], lerpf(_base[k2], floor_y, t))
	_base = lower


## Away from the road the land falls towards the stream, so that the high
## ground looks down on a valley.
func _deepen_valley() -> void:
	if water.is_empty():
		return
	var samples := PackedVector3Array()
	for i in range(0, route.pos.size(), 20):
		samples.append(route.pos[i])
	for j in size.y:
		for i in size.x:
			var x := origin.x + i * GRID
			var z := origin.y + j * GRID
			var near := 1e9
			for p in samples:
				near = minf(near, (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z))
			var away := smoothstep(16.0, 130.0, sqrt(near))
			var best := 1e9
			var level := 0.0
			for w in range(0, water.size(), 4):
				var d := (x - water[w].x) * (x - water[w].x) + (z - water[w].z) * (z - water[w].z)
				if d < best:
					best = d
					level = water[w].y
			var cap: float = level + 3.0 + sqrt(best) * rules.valley_slope + _noise.get_noise_2d(z, x) * 9.0 * away
			var k := j * size.x + i
			if _base[k] > cap:
				_base[k] = lerpf(_base[k], cap, away)


func base_height(x: float, z: float) -> float:
	var fx := clampf((x - origin.x) / GRID, 0.0, size.x - 1.001)
	var fz := clampf((z - origin.y) / GRID, 0.0, size.y - 1.001)
	var i := int(fx)
	var j := int(fz)
	fx -= i
	fz -= j
	var k := j * size.x + i
	return lerpf(
		lerpf(_base[k], _base[k + 1], fx),
		lerpf(_base[k + size.x], _base[k + size.x + 1], fx), fz)


## How high the bank stands beside the road at `s`; none on a side that looks out.
func bank(s: float, side: float) -> float:
	var h := 0.0
	# Over 72 m, so that a bank rises and sinks instead of starting.
	for k in range(-4, 5):
		var at := clampf(s + k * 9.0, 0.0, route.length - 1.0)
		if open_side(at) != side:
			h += rules.banks.get(route.scenery(at), rules.bank)
	h /= 9.0
	return h * (1.0 + 0.35 * _noise.get_noise_2d(s * 6.0, side * 300.0))


## Ground height in the corridor beside the road.
func profile(d: float, s: float, side: float) -> float:
	var y := route.point(s).y
	if d <= HALF_ROAD + 0.1:
		return y - 0.03
	var h := bank(s, side)
	y += -0.03 + h * smoothstep(HALF_ROAD + 0.55, HALF_ROAD + 2.3 + h * 0.7, d)
	y -= 0.10 * smoothstep(HALF_ROAD + 0.1, HALF_ROAD + 0.5, d) * (1.0 - smoothstep(HALF_ROAD + 0.6, HALF_ROAD + 1.0, d))
	return y


## Lowers the roadside into the stream bed where the two come close.
func into_stream(y: float, x: float, z: float, d: float) -> float:
	if not _wet.has(Vector2i(floori(x / GRID), floori(z / GRID))):
		return y
	var best := 1e9
	var level := 0.0
	for i in water.size():
		var q := (x - water[i].x) * (x - water[i].x) + (z - water[i].z) * (z - water[i].z)
		if q < best:
			best = q
			level = water[i].y
	var t := (1.0 - smoothstep(6.0, 10.0, sqrt(best))) * smoothstep(2.6, 4.5, d)
	return lerpf(y, minf(y, level - 0.6), t)


func height(x: float, z: float) -> float:
	var n := route.nearest(x, z, CORRIDOR)
	var d: float = n[0]
	var b := base_height(x, z)
	if d >= CORRIDOR:
		return b
	return into_stream(lerpf(profile(d, n[1], n[2]), b, smoothstep(6.5, CORRIDOR, d)), x, z, d)


func water_distance(x: float, z: float) -> float:
	var best := 1e9
	for i in range(0, water.size(), 2):
		var d := (x - water[i].x) * (x - water[i].x) + (z - water[i].z) * (z - water[i].z)
		best = minf(best, d)
	return sqrt(best)


## 0 open ground, 1 woodland.
func woodness(x: float, z: float) -> float:
	var n := route.nearest(x, z, 96.0)
	var d: float = n[0]
	var w := 0.0
	if d < 90.0:
		var kind := route.scenery(n[1])
		if open_side(n[1]) == n[2]:
			# The view must stay clear.
			if d < 90.0:
				return 0.0
		elif rules.woods.has(kind):
			var reach: Array = rules.woods[kind]
			w = 1.0 - smoothstep(reach[0], reach[1], d + _wood_noise.get_noise_2d(x * 3.0, z * 3.0) * 25.0)
	var far := smoothstep(rules.far_wood, rules.far_wood + 0.12, _wood_noise.get_noise_2d(x, z))
	if d < 40.0:
		far = 0.0
	return maxf(w, far)


## How closed the canopy is over the road at `s`, 0 to 1.
func canopy(s: float) -> float:
	return route.weighted(s, rules.canopy, 0.0)


func _make_fields() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 99
	field_image = Image.create(64, 64, false, Image.FORMAT_RGBA8)
	for j in 64:
		for i in 64:
			field_image.set_pixel(i, j, Color(rng.randf(), rng.randf(), rng.randf(), rng.randf()))


## The field at a point: [cell id, distance to its boundary, neighbour id, type 0..1].
## The terrain shader computes the same from the same image.
func field(x: float, z: float) -> Array:
	var p := Vector2(x, z) / FIELD
	var c := Vector2i(p.floor())
	var f1 := 1e9
	var f2 := 1e9
	var id1 := Vector2i.ZERO
	var id2 := Vector2i.ZERO
	var p1 := Vector2.ZERO
	var p2 := Vector2.ZERO
	for dj in range(-1, 2):
		for di in range(-1, 2):
			var n := c + Vector2i(di, dj)
			var t := field_image.get_pixel(posmod(n.x, 64), posmod(n.y, 64))
			var q := Vector2(n) + Vector2(0.15 + 0.7 * t.r, 0.15 + 0.7 * t.g)
			var d := p.distance_squared_to(q)
			if d < f1:
				f2 = f1
				id2 = id1
				p2 = p1
				f1 = d
				id1 = n
				p1 = q
			elif d < f2:
				f2 = d
				id2 = n
				p2 = q
	var edge := (f2 - f1) / (2.0 * p1.distance_to(p2)) * FIELD
	var kind := field_image.get_pixel(posmod(id1.x, 64), posmod(id1.y, 64)).b
	return [id1, edge, id2, kind]
