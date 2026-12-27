extends Landscape
## The valley: a flat floor with a winding river, a west wall with the road cut
## into it, an east wall broken by spurs. The terrain here is what lies *behind*
## the road's own rock faces (cliffs.gd): near the road it stays below it, so
## that it never pokes through.

const FLOOR_HALF := 75.0
const COLUMN := 6.0  ## spacing of the wall's columns along the road, m
const WALL_MAX := 25.0
const DROP_MAX := 55.0

## Per column: height of the rock face, depth of the drop, how far back the
## face may reach; index 0 is the left side, 1 the right.
var wall: Array[PackedFloat32Array] = []
var drop: Array[PackedFloat32Array] = []
var reach: Array[PackedFloat32Array] = []
var marks := {}  ## name -> [from, to] in metres along the route
var zones: Array = []  ## [name, from, to] in metres: the stretches of the lap
var west_end := 0.0  ## where the road cut in the west wall ends

var _gx := PackedFloat32Array()  ## the road's mean x and height, by z
var _gy := PackedFloat32Array()
var _z0 := 0.0
var _samples := {}  ## cell -> road points, for the envelope
var _shoulders := {}  ## wide cell -> points of the graded road
var _river := PackedVector2Array()  ## (z, x), z descending
var _n := FastNoiseLite.new()
var _crag := FastNoiseLite.new()
const _BIN := 20.0
const _CELL := 40.0
const _WIDE := 190.0
const _X0 := -1500.0
const _X1 := 1500.0
const _Z0 := -6400.0
const _Z1 := 1300.0


func _init(r: Route) -> void:
	super(r, {"own_relief": true})
	_n.seed = 31
	_n.frequency = 1.0 / 300.0
	_n.fractal_octaves = 3
	_crag.seed = 8
	_crag.frequency = 1.0 / 90.0
	_crag.fractal_type = FastNoiseLite.FRACTAL_RIDGED
	_crag.fractal_octaves = 3
	origin = Vector2(_X0, _Z0)
	size = Vector2i(int((_X1 - _X0) / GRID) + 1, int((_Z1 - _Z0) / GRID) + 1)
	centre = Vector3(0, 0, -2000)
	_make_fields()
	_make_river()
	_make_marks()
	_make_guide()
	_make_samples()
	_make_walls()
	_make_shoulders()


## Road points by cell, each with the way to its view side: the land is cut
## down there. No direction where another leg of the road runs close by.
func _make_samples() -> void:
	for i in range(0, route.pos.size(), 2):
		var p := route.pos[i]
		var s := i * Route.STEP
		var g := graded(s)
		var out := route.right(s)
		var a := p + out * 40.0
		var b := p - out * 40.0
		if natural(a.x, a.z) > natural(b.x, b.z):
			out = -out
		for t in range(8, 80, 8):
			var q := p + out * t
			var n := route.nearest(q.x, q.z, 16.0)
			if n[0] < 16.0 and absf(n[1] - s) > 100.0:
				out = Vector3.ZERO
				break
		var key := Vector2i(floori(p.x / _CELL), floori(p.z / _CELL))
		if not _samples.has(key):
			_samples[key] = []
		_samples[key].append([p, out if g < 0.5 else Vector3.ZERO, g])


## 0 on the road cut in the west wall; 1 where the road lies on the ground,
## graded into it (the head, the whole east side, the way back).
func graded(s: float) -> float:
	s = fposmod(s, route.length)
	return maxf(smoothstep(west_end - 160.0, west_end + 20.0, s), 1.0 - smoothstep(10.0, 110.0, s))


func zone(s: float) -> String:
	s = fposmod(s, route.length)
	for z: Array in zones:
		if s >= z[1] and s < z[2]:
			return z[0]
	return zones[-1][0]


# --- the valley ------------------------------------------------------------

func _make_river() -> void:
	var pts: Array = route.data.water
	var line := PackedVector2Array()
	for p in pts:
		line.append(Vector2(p[0], p[1]))
	var fine := PackedVector2Array()
	for i in line.size() - 1:
		var a := line[maxi(i - 1, 0)]
		var b := line[i]
		var c := line[i + 1]
		var d := line[mini(i + 2, line.size() - 1)]
		for k in 16:
			fine.append(b.cubic_interpolate(c, a, d, k / 16.0))
	for p in fine:
		_river.append(Vector2(p.y, p.x))
		water.append(Vector3(p.x, floor_level(p.y) - 0.6, p.y))


## The valley floor rises gently towards the head.
func floor_level(z: float) -> float:
	return maxf(0.0, -z - 3600.0) * 0.02


func river_x(z: float) -> float:
	var lo := 0
	var hi := _river.size() - 1
	while hi - lo > 1:
		var m := (lo + hi) / 2
		if _river[m].x > z:
			lo = m
		else:
			hi = m
	var a := _river[lo]
	var b := _river[hi]
	return lerpf(a.y, b.y, clampf((z - a.x) / (b.x - a.x - 1e-6), 0.0, 1.0))


func _make_guide() -> void:
	_z0 = _Z0
	var count := int((_Z1 - _Z0) / _BIN) + 1
	var sx := PackedFloat32Array()
	var sy := PackedFloat32Array()
	var w := PackedFloat32Array()
	sx.resize(count)
	sy.resize(count)
	w.resize(count)
	# The valley's sides are laid out along the west road alone.
	for k in int(west_end / Route.STEP):
		var p := route.pos[k]
		var i := clampi(int((p.z - _z0) / _BIN), 0, count - 1)
		sx[i] += p.x
		sy[i] += p.y
		w[i] += 1.0
	var first := -1
	var last := -1
	for i in count:
		if w[i] > 0.0:
			sx[i] /= w[i]
			sy[i] /= w[i]
			if first < 0:
				first = i
			last = i
	for i in count:
		if w[i] == 0.0:
			var j := clampi(i, first, last)
			while w[j] == 0.0:
				j -= 1
			sx[i] = sx[j]
			sy[i] = sy[j]
	_gx.resize(count)
	_gy.resize(count)
	for i in count:
		var x := 0.0
		var y := 0.0
		var n := 0
		for j in range(maxi(i - 5, 0), mini(i + 6, count)):
			x += sx[j]
			y += sy[j]
			n += 1
		_gx[i] = x / n
		_gy[i] = y / n


## Where the road lies on the ground, the land beside it stays low for a good
## way before it climbs, so that the rider looks over meadows and not at the
## walls of a cutting.
func _make_shoulders() -> void:
	for i in range(0, route.pos.size(), 16):
		if graded(i * Route.STEP) < 0.6:
			continue
		var p := route.pos[i]
		var key := Vector2i(floori(p.x / _WIDE), floori(p.z / _WIDE))
		if not _shoulders.has(key):
			_shoulders[key] = PackedVector3Array()
		var list: PackedVector3Array = _shoulders[key]
		list.append(p)
		_shoulders[key] = list


func _eased(x: float, z: float, h: float) -> float:
	var cx := floori(x / _WIDE)
	var cz := floori(z / _WIDE)
	var best := _WIDE * _WIDE
	var y := 0.0
	for ix in range(cx - 1, cx + 2):
		for iz in range(cz - 1, cz + 2):
			for p: Vector3 in _shoulders.get(Vector2i(ix, iz), PackedVector3Array()):
				var d := (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z)
				if d < best:
					best = d
					y = p.y
	var near := sqrt(best)
	var cap := y + maxf(near - 16.0, 0.0) * 0.16
	if h <= cap:
		return h
	return lerpf(cap, h, smoothstep(45.0, _WIDE, near))


## The mountainside as it would be had nobody built a road.
func natural(x: float, z: float) -> float:
	var f := clampf((z - _z0) / _BIN, 0.0, _gx.size() - 1.001)
	var i := int(f)
	var gx := lerpf(_gx[i], _gx[i + 1], f - i)
	var gy := lerpf(_gy[i], _gy[i + 1], f - i)
	var rx := river_x(z)
	var base := floor_level(z)
	var noise := _n.get_noise_2d(x, z)
	var h: float
	if x < gx:
		var up := gx - x
		h = gy + up * 0.66 + (_crag.get_noise_2d(x, z) * 22.0 + noise * 50.0) * smoothstep(25.0, 140.0, up)
		var top := 430.0 + noise * 160.0
		if h > top:
			h = top + (h - top) * 0.15
	elif x < rx:
		# A glacier's valley: a cliff under the road, then easing to the floor.
		var width := maxf(rx - FLOOR_HALF - gx, 60.0)
		var t := clampf(1.0 - (x - gx) / width, 0.0, 1.0)
		var cliff := 0.45 * (gy - base)
		var below := gy - minf((x - gx) * 1.9, cliff)
		h = base + (below - base) * pow(t, 1.5) + noise * 40.0 * t * (1.0 - t)
	else:
		var e := x - rx - FLOOR_HALF - 25.0
		h = base
		if e > 0.0:
			h += e * (0.34 + noise * 0.12) + _crag.get_noise_2d(x * 0.6, z * 0.6) * 15.0 * smoothstep(40.0, 260.0, e)
			# Spurs reaching into the valley, one behind the other.
			for spur: Array in [[-700.0, 70.0], [-1900.0, 115.0], [-3100.0, 95.0], [-4300.0, 100.0], [900.0, 80.0]]:
				var q: float = (z - spur[0] + e * 0.25) / 210.0
				h += spur[1] * exp(-q * q) * smoothstep(0.0, 260.0, e)
			var top := 290.0 + noise * 110.0
			if h > top:
				h = top + (h - top) * 0.12
	return h


func base_height(x: float, z: float) -> float:
	return height(x, z)


## The natural land, kept under the road and clear of its rock faces.
func height(x: float, z: float) -> float:
	var h := _eased(x, z, natural(x, z))
	var cx := floori(x / _CELL)
	var cz := floori(z / _CELL)
	var bed := 0.0
	var bed_d2 := 1600.0
	var bed_g := 0.0
	for ix in range(cx - 1, cx + 2):
		for iz in range(cz - 1, cz + 2):
			var list: Variant = _samples.get(Vector2i(ix, iz))
			if list == null:
				continue
			for e: Array in list:
				var p: Vector3 = e[0]
				var out: Vector3 = e[1]
				var dx := x - p.x
				var dz := z - p.z
				var d2 := dx * dx + dz * dz
				if d2 > 1600.0:
					continue
				if d2 < bed_d2 and e[2] > 0.0:
					bed_d2 = d2
					bed = p.y - 0.5
					bed_g = e[2]
				var lid := p.y - 2.5 + maxf(0.0, sqrt(d2) - 12.0) * 2.4
				# The balcony: the ground drops at once beyond the verge.
				var lateral := dx * out.x + dz * out.z
				if lateral > 3.0 and absf(dx * out.z - dz * out.x) < 5.0:
					lid = minf(lid, p.y - 2.5 - minf((lateral - 3.0) * 4.0, 0.5 * (p.y - floor_level(z))))
				if lid < h:
					h = lid
	if bed_g > 0.0:
		# Cut and fill: the ground comes up to meet a graded road.
		h = lerpf(h, minf(bed, h + 40.0), bed_g * (1.0 - smoothstep(7.0, 38.0, sqrt(bed_d2))))
	var r := absf(x - river_x(z))
	if r < 22.0:
		h = minf(h, floor_level(z) - 2.2 * (1.0 - smoothstep(9.0, 22.0, r)) + smoothstep(9.0, 22.0, r) * 0.4)
	return h


## True over the river, where the road is a bridge and nothing grows.
func over_water(p: Vector3) -> bool:
	return absf(p.x - river_x(p.z)) < 25.0


func water_distance(x: float, z: float) -> float:
	return absf(x - river_x(z))


# --- the road's two sides --------------------------------------------------

func _mark_s(index: int) -> float:
	var p: Array = route.data.points[index]
	var best := 1e18
	var s := 0.0
	for i in route.pos.size():
		var d := Vector2(route.pos[i].x - p[0], route.pos[i].z - p[1]).length_squared()
		if d < best:
			best = d
			s = i * Route.STEP
	return s


func _make_marks() -> void:
	var m: Dictionary = route.data.marks
	var w := _mark_s(int(m.waterfall))
	marks["waterfall"] = [w - 16.0, w + 16.0]
	marks["gallery"] = [_mark_s(int(m.gallery[0])) - 7.0, _mark_s(int(m.gallery[1])) + 42.0]
	var t := _mark_s(int(m.tunnel[0]))
	marks["tunnel"] = [t + 20.0, t + 130.0]
	var c := _mark_s(int(m.chapel))
	marks["chapel"] = [c - 16.0, c + 16.0]
	var v := _mark_s(int(m.viewpoint))
	marks["viewpoint"] = [v - 14.0, v + 14.0]
	west_end = _mark_s(int(m.west_end))
	var z: Array = route.data.zones
	for i in z.size():
		var from := 0.0 if i == 0 else _mark_s(int(z[i][1]))
		zones.append([z[i][0], from, route.length if i == z.size() - 1 else _mark_s(int(z[i + 1][1]))])


func in_mark(name: String, s: float, margin := 0.0) -> bool:
	return s > marks[name][0] - margin and s < marks[name][1] + margin


## The extra width of level ground beside the road, for the chapel and the seat.
func terrace(s: float, side: float) -> float:
	if side != open_side(s):
		return 0.0
	var out := 0.0
	for e: Array in [["chapel", 13.0], ["viewpoint", 6.0]]:
		var span: Array = marks[e[0]]
		out += e[1] * smoothstep(span[0] - 14.0, span[0], s) * (1.0 - smoothstep(span[1], span[1] + 14.0, s))
	return out


func _make_walls() -> void:
	var count := int(route.length / COLUMN) + 2
	for k in 2:
		var side := -1.0 if k == 0 else 1.0
		var up := PackedFloat32Array()
		var down := PackedFloat32Array()
		var far := PackedFloat32Array()
		up.resize(count)
		down.resize(count)
		far.resize(count)
		for i in count:
			var s := minf(i * COLUMN, route.length - 1.0)
			var p := route.point(s)
			var out := route.right(s) * side
			var a := p + out * 26.0
			var b := p + out * 18.0
			var h := clampf(natural(a.x, a.z) - p.y, 0.0, WALL_MAX)
			var d := clampf(p.y - height(b.x, b.z), 0.0, DROP_MAX)
			var room := 34.0
			# Another leg of the road nearby limits both.
			var t := 6.0
			while t <= 34.0:
				var q := p + out * t
				var n := route.nearest(q.x, q.z, 8.0)
				if n[0] < 8.0 and absf(n[1] - s) > 70.0:
					var other := route.point(n[1]).y - p.y
					if other >= 0.0:
						h = minf(h, other * 0.75)
						d = 0.0
					else:
						h = 0.0
						d = minf(d, -other)
					room = maxf(t - 5.0, 4.0)
					break
				t += 4.0
			up[i] = h * (1.0 - graded(s))
			down[i] = d * (1.0 - graded(s))
			far[i] = room
		wall.append(_smooth(up, 3))
		drop.append(_smooth(down, 2))
		reach.append(_smooth(far, 1))


static func _smooth(src: PackedFloat32Array, span: int) -> PackedFloat32Array:
	var out := src.duplicate()
	for i in src.size():
		var sum := 0.0
		var n := 0
		for j in range(maxi(i - span, 0), mini(i + span + 1, src.size())):
			sum += src[j]
			n += 1
		out[i] = sum / n
	return out


func _column(list: PackedFloat32Array, s: float) -> float:
	var f := clampf(s / COLUMN, 0.0, list.size() - 1.001)
	var i := int(f)
	return lerpf(list[i], list[i + 1], f - i)


func wall_at(s: float, side: float) -> float:
	return _column(wall[0 if side < 0.0 else 1], s)


func drop_at(s: float, side: float) -> float:
	return _column(drop[0 if side < 0.0 else 1], s)


## The side that looks out over the drop: +1 right, -1 left.
func open_side(s: float) -> float:
	# The way home runs south with the valley, and so the view, on its right.
	if graded(s) > 0.5:
		return 1.0
	return 1.0 if drop_at(s, 1.0) - wall_at(s, 1.0) >= drop_at(s, -1.0) - wall_at(s, -1.0) else -1.0


## open_side averaged along the road, for the camera.
func lean_side(s: float) -> float:
	var v := 0.0
	for k in range(-4, 5):
		v += open_side(s + k * 12.0)
	return v / 9.0


## Not a canopy here: the shade band a buttress throws across the road, coded
## as 0.5 + side * amount / 2 for the road shader.
func canopy(s: float) -> float:
	if in_mark("tunnel", s):
		return 1.0
	var wall_side := -open_side(s)
	var band := smoothstep(0.25, 0.4, _crag.get_noise_2d(s * 1.9, 40.0) * 0.5 + 0.5 * sin(s * 0.11))
	if zone(s) == "forest":
		# Trees throw their shade over the climb.
		return 0.5 - 0.5 * smoothstep(0.1, 0.5, sin(s * 0.19) + 0.6 * sin(s * 0.071)) * 0.8
	if in_mark("gallery", s):
		# Light falls in between the pillars, in bars.
		return 0.5 + 0.5 * wall_side * (0.25 if fposmod(s - marks.gallery[0], 7.0) < 3.0 else 1.0)
	var h := wall_at(s, wall_side)
	return 0.5 + 0.5 * wall_side * band * smoothstep(5.0, 12.0, h)


func woodness(x: float, z: float) -> float:
	var v := _n.get_noise_2d(x * 2.6 + 900.0, z * 2.6) + 0.45 * _crag.get_noise_2d(x * 0.7, z * 0.7)
	return smoothstep(0.02, 0.12, v)
