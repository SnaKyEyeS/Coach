extends Landscape
## The canyon, as cross-sections: at any x the land is one line running south
## (z growing) from the mesa, down the wall, over the White Rim bench, off its
## edge to the basin, the river and the far wall. The road's shelves are cut
## into that line where the road passes. The mesh (terrain.gd) joins the lines
## of neighbouring x; `height` reads one.
##
## A line is a list of parts; consecutive parts are joined by one face (the
## floor of a road shelf, or nothing). The last two are the bench and the
## White Rim's face, and the far wall; what lies between those two is gorge.gd.
## Points are Vector4(z, y, ground, track).

const Gorge := preload("gorge.gd")
const Wall := preload("wall.gd")

const TOP := 340.0
const SLOTS := 7  ## road legs stacked at one x, at most
const SHELF_IN := 7.6  ## m of shelf behind the road's centre: wall.gd stands in it
const SHELF_OUT := 3.4  ## and in front of it
const TAPER := 14.0  ## m over which a shelf ends beyond a hairpin
const ROAD_HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
## The White Rim's lip stands at least LIP_ROOM beyond the bench road's edge,
## where the road passes it by no more than LIP_OUT: the lip's own rock carries it.
const LIP_ROOM := 0.4
const LIP_OUT := 3.0
## The heights of a cut face's points over its shelf, in pairs a hand apart.
const CUT := [12.5, 8.55, 8.4, 5.35, 5.2, 2.75, 2.6, 0.4]
## The lines' points on the mesa, m from the rim.
const MESA := [-5200.0, -2400.0, -1100.0, -600.0, -350.0, -230.0, -150.0, -90.0, -45.0, -18.0, -5.0, -3.6]

var geo: Dictionary
var profile_y := PackedFloat32Array()  ## the layers, top down
var profile_d := PackedFloat32Array()
var levels := PackedFloat32Array()  ## heights the wall is cut at, top down
var legs: Array = []  ## [slot][n] -> {"x0", "x1", "bins": {int: [z0, z1, y]}}
var bench := {}  ## int bin of x -> [y, z] of the White Rim road
var bench_outer := {}  ## int 4 m bin of x -> the farthest z of that road's edges
var gorge: Gorge
## The cliffs and what lies at their feet, [pieces, spots], made once for both
## the mesh and the planting (shelf.gd `cliffs`), which run on other threads.
var cliffs_made: Array = []
var cliffs_lock := Mutex.new()
var _cove: Array  ## [x0, x1, foot height, run, bay]
var _lines := {}


func _init(r: Route, p_rules: Dictionary) -> void:
	super(r, p_rules)
	geo = JSON.parse_string(FileAccess.get_file_as_string(World.root().path_join("worlds/white_rim/geo.json")))
	_cove = geo.cove
	gorge = Gorge.new(geo, edge_z)
	for p: Array in geo.profile:
		profile_y.append(p[0])
		profile_d.append(p[1])
	var y := TOP
	while y > 1.0:
		var near := false
		for k in profile_y:
			near = near or absf(y - k) < 3.0
		if not near:
			levels.append(y)
		y -= 8.0
	levels.append_array(profile_y)
	levels.sort()
	levels.reverse()
	for k in SLOTS:
		legs.append([])
	# Where a cliff by the river road stands back, the gorge's grid stands back
	# with it, or it would fill the opening.
	var s := float(geo.river_s[0]) + 40.0
	while s < float(geo.river_s[1]) - 40.0:
		for side: float in [-1.0, 1.0]:
			var back := Wall.set_back(s, side)
			if back > 3.0:
				var p := r.point(s)
				var way := r.right(s) * side
				gorge.opened.append([Vector2(p.x, p.z), Vector2(way.x, way.z).normalized(), 36.0 + back])
		s += 8.0
	var k := float(Wall.KEPT[0])
	while k <= float(Wall.KEPT[1]):
		var p := r.point(k)
		gorge.kept.append(Vector2(p.x, p.z))
		k += 20.0
	_read_legs(geo.drop_s, false)
	_read_legs(geo.climb_s, true)
	_read_bench(geo.drop_s[1] - 80.0, geo.climb_s[0] + 72.0)
	origin = Vector2(-3200, -900)
	size = Vector2i(Vector2(7000, 3600) / GRID)
	centre = Vector3(0, 0, 900)


## Cuts the stretch `span` of the road into legs, at the hairpins' apexes.
func _read_legs(span: Array, climbing: bool) -> void:
	var runs: Array = []
	var run := PackedVector3Array()
	var way := 0.0
	var s: float = span[0]
	while s <= span[1]:
		var p := route.point(s)
		if not run.is_empty():
			var dx := p.x - run[-1].x
			if absf(dx) > 0.02:
				if way != 0.0 and signf(dx) != way and run.size() > 30:
					runs.append(run)
					run = PackedVector3Array([run[-1]])
				way = signf(dx)
		run.append(p)
		s += 1.0
	runs.append(run)
	if climbing:
		runs.reverse()  # slot 0 is the highest
	for k in mini(runs.size(), SLOTS):
		var bins := {}
		var x0 := 1e9
		var x1 := -1e9
		for p: Vector3 in runs[k]:
			x0 = minf(x0, p.x)
			x1 = maxf(x1, p.x)
			var b := floori(p.x / 4.0)
			if not bins.has(b):
				bins[b] = [p.z, p.z, p.y, p.y]
			else:
				var e: Array = bins[b]
				e[0] = minf(e[0], p.z)
				e[1] = maxf(e[1], p.z)
				e[2] = minf(e[2], p.y)
				e[3] = maxf(e[3], p.y)
		for b: int in bins:
			var e: Array = bins[b]
			# The floor lies by the lowest of the road it carries, never over it.
			bins[b] = [e[0], e[1], minf(e[2] + 0.12, (e[2] + e[3]) * 0.5)]
		legs[k].append({"x0": x0, "x1": x1, "bins": bins})


func _read_bench(from: float, to: float) -> void:
	var s := from
	var sums := {}
	while s < to:
		var p := route.point(s)
		# The river road is the gorge's to carry.
		if s >= geo.river_s[0] and s < geo.river_s[1]:
			s += 2.0
			continue
		var b := floori(p.x / 8.0)
		if not sums.has(b):
			sums[b] = [0.0, 0.0, 0]
		sums[b][0] += p.y
		sums[b][1] += p.z
		sums[b][2] += 1
		for side: float in [-ROAD_HALF, ROAD_HALF]:
			var q := p + route.right(s) * side
			var bin := floori(q.x / 4.0)
			bench_outer[bin] = maxf(bench_outer.get(bin, -1e9), q.z)
		s += 2.0
	for b: int in sums:
		bench[b] = [sums[b][0] / sums[b][2], sums[b][1] / sums[b][2]]


func _table(name: String, x: float) -> float:
	var list: Array = geo[name]
	var f := clampf((x - float(geo.x0)) / float(geo.dx), 0.0, list.size() - 1.001)
	var i := int(f)
	return lerpf(list[i], list[i + 1], f - i)


func rim_z(x: float) -> float:
	return _table("rim", x)


func edge_z(x: float) -> float:
	return _table("edge", x)


## The bench road at x: [height, z]; z is NAN where there is none.
func bench_road(x: float) -> Array:
	var f := x / 8.0 - 0.5
	var i := floori(f)
	var a: Variant = bench.get(i)
	var b: Variant = bench.get(i + 1)
	if a == null and b == null:
		return [0.0, NAN]
	if a == null:
		return b
	if b == null:
		return a
	return [lerpf(a[0], b[0], f - i), lerpf(a[1], b[1], f - i)]


## How far out of the rim the wall stands at height y.
func depth(y: float) -> float:
	for i in range(1, profile_y.size()):
		if y >= profile_y[i]:
			var t := clampf((profile_y[i - 1] - y) / (profile_y[i - 1] - profile_y[i]), 0.0, 1.0)
			return lerpf(profile_d[i - 1], profile_d[i], t)
	return profile_d[-1]


static func hash2(a: int, b: int) -> float:
	var h := (a * 73856093) ^ (b * 19349663)
	h = (h ^ (h >> 13)) * 1274126177
	return float((h ^ (h >> 16)) & 0xffff) / 65535.0


## How far the wall at x has given way to the cove's slope, 0 to 1.
func cove_w(x: float) -> float:
	return smoothstep(_cove[0] - 70.0, _cove[0] + 10.0, x) * (1.0 - smoothstep(_cove[1] - 10.0, _cove[1] + 80.0, x))


## depth(), with the cove.
func depth_at(x: float, y: float) -> float:
	var w := cove_w(x)
	if y < _cove[2]:
		return depth(y) + float(_cove[4]) * w
	return lerpf(depth(y), 3.0 + (TOP - y) * float(_cove[3]), w)


## Smooth value noise along a line, 0 to 1.
static func noise1(t: float, seed_: int) -> float:
	var i := floori(t)
	var f := t - i
	return lerpf(hash2(i, seed_), hash2(i + 1, seed_), f * f * (3.0 - 2.0 * f))


## Buttresses, gullies and broken blocks: how far the wall stands out of its
## plain profile (negative: recessed).
func flute(x: float, y: float) -> float:
	var sheer := 1.0 if y > 186.0 and y < 292.0 else 0.0
	var slope := 1.0 - smoothstep(170.0, 190.0, y)
	slope *= smoothstep(8.0, 30.0, y)
	# Rounded buttresses with narrow dark gullies between them.
	var a := absf(noise1(x / 46.0 + sheer * 0.0, 3) - 0.5) * 2.0
	var b := absf(noise1(x / 17.0, 5) - 0.5) * 2.0
	var out := (sqrt(a) - 0.6) * (9.0 * sheer + 22.0 * slope + 4.0) + (sqrt(b) - 0.6) * (4.0 * sheer + 6.0 * slope + 1.5)
	# Blocks the size of a house, broken out of the face.
	var cx := floori(x / 8.0)
	var cy := floori((y + noise1(x / 90.0, 9) * 6.0) / 11.0)
	var knobs := smoothstep(292.0, 318.0, y)
	out += (hash2(cx, cy) - 0.5) * (2.6 * sheer + 1.4) * (1.0 - knobs)
	out += (noise1(x / 6.0 + y / 9.0, 71) - 0.5) * 3.0 * knobs
	var cove := cove_w(x) if y > _cove[2] - 20.0 else 0.0
	out *= 1.0 - 0.8 * cove
	return out + (hash2(floori(x / 13.0), floori(y / 8.0) + 311) - 0.5) * 7.0 * cove


## What the road cuts at x: per slot [y, z0, z1, weight], weight 0 where no leg
## passes (y is then only where the line is split).
func shelves(x: float) -> Array:
	var out := []
	var above := TOP + 1.0
	for k in SLOTS:
		var best := 1e9
		var found := [0.0, 0.0, 0.0, 0.0]
		for leg: Dictionary in legs[k]:
			var off := maxf(maxf(leg.x0 - x, x - leg.x1), 0.0)
			if off >= best:
				continue
			best = off
			var at := clampf(x, leg.x0, leg.x1)
			var bins: Dictionary = leg.bins
			var f := at / 4.0 - 0.5
			var i := floori(f)
			var a: Variant = bins.get(i, bins.get(i + 1))
			var b: Variant = bins.get(i + 1, a)
			if a == null:
				a = bins.get(floori(at / 4.0), [0.0, 0.0, 0.0])
				b = a
			var t := f - i
			# At a turn the lower of the two, so that no floor between the
			# columns stands over the road coming out of it.
			var turn: bool = at - leg.x0 < 8.0 or leg.x1 - at < 8.0
			found = [minf(a[2], b[2]) if turn else lerpf(a[2], b[2], t), lerpf(a[0], b[0], t), lerpf(a[1], b[1], t), clampf(1.0 - maxf(off - 4.0, 0.0) / TAPER, 0.0, 1.0)]
		found[0] = minf(found[0], above - 0.3)
		above = found[0]
		out.append(found)
	return out


## The ground north of the rim and the wall, down to the bench.
func _upper(x: float, rim: float, foot_y: float, cut: Array) -> Array:
	var pts: Array[Vector4] = []
	for z: float in MESA:
		var away := smoothstep(150.0, 420.0, -z) if z < -150.0 else 0.0
		# Level wherever the road is near enough for a swell to stand over it.
		if away > 0.0:
			away *= smoothstep(110.0, 200.0, route.nearest(x, rim + z, 200.0)[0])
		pts.append(Vector4(rim + z, TOP + noise1(x / 260.0 + z / 190.0, 11) * 14.0 * away, 1.0, 0.0))
	var want := levels
	for y in want:
		if y <= foot_y + 0.6:
			continue
		var z := rim + depth_at(x, y) + flute(x, y) * smoothstep(TOP, TOP - 5.0, y)
		pts.append(Vector4(z, y, 0.0, 0.0))
	pts.append(Vector4(rim + depth_at(x, foot_y), foot_y, 0.0, 0.0))
	return pts


## `z` at height `y`, held back from every road of the slots from `first` on
## that passes below.
func _clear_of(z: float, y: float, cut: Array, first: int) -> float:
	for j in range(first, SLOTS):
		var c: Array = cut[j]
		if c[3] > 0.0 and y > c[0]:
			z = minf(z, lerpf(z, c[1] - SHELF_IN, c[3]))
	return z


## The line at x: an Array of parts, each a PackedVector4Array.
func line(x: float) -> Array:
	var rim := rim_z(x)
	var road := bench_road(x)
	var by: float = road[0]
	var ze := edge_z(x)
	var road_z: float = road[1] if not is_nan(road[1]) else ze - 9.0
	# The hogback is a ridge along the edge, not a lift of the whole bench.
	var foot_y := by * (1.0 - smoothstep(60.0, 260.0, road_z - (rim + 385.0)))
	var cut := shelves(x)
	var upper := _upper(x, rim, foot_y, cut)

	# Split the wall at the shelves and clear what stands in the road's way.
	var parts: Array = []
	var i := 0
	var floor_z := -1e9
	for k in SLOTS + 1:
		var c: Array = cut[k] if k < SLOTS else [-1e9, 0.0, 0.0, 0.0]
		var w: float = c[3]
		var y_cut: float = c[0]
		# The wall above the next cut face, cleared of what stands in the way of
		# the road above it.
		var top_of_cut := y_cut + CUT[0] * w
		var part := PackedVector4Array()
		while i < upper.size() and (part.is_empty() and i > MESA.size() and upper[i].w > 0.0 or upper[i].y > top_of_cut or (k == 0 and i < MESA.size())):
			var p: Vector4 = upper[i]
			var z := p.x
			if k > 0 and cut[k - 1][3] > 0.0:
				# Under a shelf the fill falls steeply.
				var under: Array = cut[k - 1]
				z = maxf(z, lerpf(z, under[2] + SHELF_OUT + (under[0] - p.y) * 0.22, under[3]))
			# Negative w marks for the shader: the fill under a shelf.
			var filled := 0.0
			# Not on the bench, where the same would paint flat ground.
			if k > 0 and cut[k - 1][3] > 0.5 and z > p.x + 0.4 and p.y > 14.0:
				filled = -0.3
			# Nothing overhangs a road below, however many beds lie between.
			if i >= MESA.size():
				z = _clear_of(z, p.y, cut, k)
			z = maxf(z, floor_z)
			floor_z = z if p.z < 0.5 else floor_z
			# Flat ground at the bench's height is dirt, not the face of a bed.
			part.append(Vector4(z, p.y, 1.0 if p.y <= 12.0 else p.z, filled))
			i += 1
		if part.is_empty():
			var z0 := floor_z if floor_z > -1e8 else rim - 18.0
			part.append(Vector4(z0, y_cut if y_cut > -1e8 else foot_y, 0.0, 0.0))
		parts.append(part)
		if k == SLOTS:
			break
		# What the wall holds inside the cut's height is replaced by the face.
		while i < upper.size() and upper[i].y > y_cut:
			i += 1
		var natural := rim + depth_at(x, y_cut) + flute(x, y_cut) * smoothstep(TOP, TOP - 5.0, y_cut)
		var z_in := lerpf(natural, c[1] - SHELF_IN, w)
		var face := PackedVector4Array()
		# Broken into blocks, stepping back in ledges, never over the road.
		# No higher than the floor of the road above it, or the face would stand
		# on that road where two legs meet at a turn.
		var room := 1.0
		if k > 0:
			room = lerpf(1.0, clampf((cut[k - 1][0] - y_cut - 0.3) / CUT[0], 0.0, 1.0), cut[k - 1][3])
		for dy in CUT:
			var y := minf(y_cut + dy * w * room, TOP - 0.5)
			var z := rim + depth_at(x, y) + flute(x, y) * smoothstep(TOP, TOP - 5.0, y)
			var layer := 0 if dy < 2.7 else (1 if dy < 5.3 else (2 if dy < 8.5 else 3))
			var cell := floori(x / 8.0 + layer * 0.5)
			var back := layer * 0.7 + hash2(cell, layer + floori(y_cut / 40.0) * 7 + 77) * 2.6 - 0.9
			# The top sandstone breaks in rounded knobs, not in blocks.
			if y > 300.0:
				back = layer * 0.6 + noise1(x / 5.7, layer + 61) * 2.0 + noise1(x / 17.0, 67) * 2.4 - 2.0
			z = minf(z, lerpf(z, z_in - back * smoothstep(0.2, 0.6, dy), w))
			z = _clear_of(z, y, cut, k + 1)
			z = maxf(z, floor_z)
			floor_z = z
			# The cut face: -1 at its foot, -0.55 at its top.
			var mark: float = -(0.55 + 0.45 * (1.0 - dy / CUT[0])) if w > 0.5 and y > 9.0 else 0.0
			face.append(Vector4(z, y, 1.0 if y <= 12.0 else 0.0, mark))
		# The shelf itself ends this part and begins the next.
		var y := y_cut - 0.14 * w
		z_in = maxf(_clear_of(z_in, y, cut, k + 1), floor_z)
		face.append(Vector4(z_in, y, 1.0 if w > 0.5 else 0.0, w))
		parts.append(face)
		floor_z = maxf(_clear_of(lerpf(natural, c[2] + SHELF_OUT, w), y, cut, k + 1), z_in)
		upper.insert(i, Vector4(floor_z, y - 0.02, 1.0 if w > 0.5 else 0.0, w))
	# Bench, edge, basin, far side: the same number of points at every x.
	var rest := PackedVector4Array()
	var zf := rim + depth_at(x, foot_y)
	var rz := clampf(road_z, zf + 30.0, ze - 6.0)
	var bench_y := func(z: float, ground: float, track: float) -> Vector4:
		var h := by * (1.0 - smoothstep(60.0, 260.0, rz - z))
		var clear: float = route.nearest(x, z, 40.0)[0]
		var bumps := -noise1(x / 23.0 + z / 17.0, 21) * 1.8 * smoothstep(9.0, 30.0, clear)
		return Vector4(z, h - 0.12 + bumps, ground, track)
	for t: float in [0.03, 0.25, 0.5, 0.72, 0.88]:
		rest.append(bench_y.call(lerpf(zf, rz - 14.0, t), 1.0, 0.0))
	for off: float in [-14.0, -7.0, -2.6, 0.0, 2.6]:
		rest.append(bench_y.call(rz + off, 1.0, 1.0 - smoothstep(2.0, 12.0, absf(off))))
	# From the road to the lip. On the hogback the chocolate ledges step down.
	var lip := minf(by, 3.0)
	var top := 1.0 if by < 6.0 else 0.0
	# The bare rock of the lip, pale from the road; never as far as the track.
	var bare := minf(2.6 + noise1(x / 9.0, 33) * 3.6, maxf(ze - rz - 2.3, 0.8))
	# Outside the track's last point, or the ground folds back on itself.
	var zl := clampf(ze - by * 0.55, rz + 2.7, maxf(ze - bare - 0.1, rz + 2.7))
	var inner := maxf(ze - bare, zl + 0.05)
	# Where the road passes the lip's line, the rock comes out under it.
	# (the mesh runs straight from line to line, so a line also answers for the
	# 4 m before it). Not on the hogback, whose lip is high ledges of its own.
	var out := LIP_ROOM + maxf(bench_outer.get(floori(x / 4.0), -1e9), bench_outer.get(floori(x / 4.0) - 1, -1e9))
	var face_z := out if by < 5.0 and out > ze and out - ze <= LIP_OUT else ze
	var steps := PackedVector4Array([bench_y.call(zl, top, 0.0)])
	for e: Array in [[0.18, 0.78], [0.45, 0.72], [0.58, 0.4], [0.82, 0.34], [1.0, 0.0]]:
		var z := lerpf(zl, inner, e[0])
		steps.append(Vector4(z, lerpf(lip, by, e[1]) - 0.14, top, 0.0))
	steps.append(Vector4(inner + 0.2, lip - 0.02, 0.5, 0.0))
	steps.append(Vector4(maxf(face_z, inner + 0.3), lip - 0.1, 0.5, 0.0))
	# High over the lip the edge is a rim to look over: hard ledges in broken
	# steps beside the track, then the air.
	var high := smoothstep(5.0, 16.0, by)
	if high > 0.0:
		var a := noise1(x / 7.0, 91) * 2.4
		var b := noise1(x / 5.0, 93) * 2.4
		# Within nine metres the eye looks over the edge: two short ledges.
		var at := [[3.2, -0.2], [4.6 + a * 0.6, -0.4], [4.8 + a * 0.6, -2.4], [6.8 + b * 0.6, -2.8],
			[7.0 + b * 0.6, -5.6], [8.6 + a * 0.4, -6.2], [ze - rz - 0.2, lip - by], [ze - rz, lip - by - 0.1]]
		var last := -1e9
		for n in steps.size():
			var z := maxf(minf(rz + float(at[n][0]), ze - 0.2 * (7 - n)), last + 0.05)
			var y := by + float(at[n][1])
			steps[n] = steps[n].lerp(Vector4(z, y, 0.0 if n < 4 else 0.5, 0.0), high)
			steps[n].x = maxf(steps[n].x, last + 0.05)
			last = steps[n].x
	# The hill the climb to the overlook passes behind.
	var ridge := smoothstep(440.0, 620.0, x) * (1.0 - smoothstep(1080.0, 1220.0, x))
	ridge *= smoothstep(20.0, 45.0, ze - rz)
	if ridge > 0.0:
		var span := ze - rz - 3.2
		var tall := (6.0 + noise1(x / 46.0, 95) * 7.0 + noise1(x / 17.0, 99) * 3.5) * ridge
		# Tiers: a short face towards the road, a tread of dirt, another face.
		var w := noise1(x / 23.0, 97) * 0.09
		var shape := [[0.0, 0.0, 1.0], [0.15 + w, 0.12, 0.0], [0.17 + w, 0.48, 1.0], [0.38 - w, 0.56, 0.0],
			[0.40 - w, 0.93, 1.0], [0.62 + w, 1.0, 1.0], [0.82, 0.55, 0.0], [1.0, 0.0, 0.5]]
		for n in steps.size():
			var u: float = shape[n][0]
			var y := by + tall * float(shape[n][1]) - (0.3 if n == 7 else 0.0)
			steps[n] = steps[n].lerp(Vector4(rz + 3.2 + span * u, y, shape[n][2], 0.0), ridge)
	rest.append_array(steps)
	# The White Rim: a thick pale cap, undercut, on broken red-brown columns.
	var slot := absf(noise1(x / 13.0, 31) - 0.5) * 2.0
	var col_out := (sqrt(slot) - 0.65) * 9.0 + (hash2(floori(x / 8.0), 41) - 0.5) * 2.5
	var block := hash2(floori(x / 8.0), 43)
	var slab := (hash2(floori(x / 8.0), 47) - 0.5) * 2.6
	for e: Array in [[0.9, -3.0 - block, 0.0], [0.0, -5.5, 0.0], [-0.6, -9.0, 0.0], [-1.4, -12.0, 0.0],
			[-1.6, -12.2, 0.0], [-7.5, -12.5, 1.0], [-5.0, -26.0, 1.0], [-6.0, -27.5, 1.0], [-3.0, -44.0, 1.0], [-3.5, -46.0, 1.0],
			[0.5, -60.0, 1.0]]:
		rest.append(Vector4(face_z + e[0] + col_out * e[2] + slab * (1.0 - e[2]), e[1], 0.5 if e[1] > -12.1 else 0.0, 0.0))
	rest.append(Vector4(face_z + 3.0 + col_out, -68.0, 0.0, 0.0))
	# Back under the lip and down: where the gorge's grid is sunk out of a
	# road's way, the sky would show between it and the cliff.
	rest.append(Vector4(face_z - 8.0, -140.0, 0.0, 0.0))
	parts.append(rest)
	# The far wall, standing back on the plateau beyond the river.
	var far := PackedVector4Array()
	var zfar := 5150.0 + (noise1(x / 700.0, 51) - 0.5) * 700.0 + (noise1(x / 190.0, 53) - 0.5) * 220.0
	for e: Array in [[-320.0, -9.0], [0.0, 0.0], [130.0, 68.0], [150.0, 74.0], [153.0, 118.0], [160.0, 130.0],
			[420.0, 138.0], [470.0, 188.0], [480.0, 291.0], [510.0, 300.0], [530.0, 316.0], [590.0, 338.0],
			[2600.0, 342.0], [5200.0, 344.0]]:
		var y: float = e[1]
		var z: float = zfar + e[0]
		if e[0] > -1.0 and e[0] < 900.0:
			z += flute(x + 3000.0, y) * 2.4
		far.append(Vector4(z, y, 0.0, 0.0))
	parts.append(far)
	return parts


## Read off the line of the nearest 4 m.
func height(x: float, z: float) -> float:
	if z > edge_z(x) + 3.0 and z < 4800.0:
		return gorge.height(x, z)
	var key := roundi(x / 4.0)
	var flat: Variant = _lines.get(key)
	if flat == null:
		var all := PackedVector4Array()
		for part: PackedVector4Array in line(key * 4.0):
			all.append_array(part)
		flat = all
		_lines[key] = flat
	var pts: PackedVector4Array = flat
	for i in range(1, pts.size()):
		var a := pts[i - 1]
		var b := pts[i]
		if z <= b.x and b.x > a.x:
			return lerpf(a.y, b.y, clampf((z - a.x) / (b.x - a.x), 0.0, 1.0))
	return pts[-1].y


func base_height(x: float, z: float) -> float:
	return height(x, z)


func woodness(_x: float, _z: float) -> float:
	return 0.0


func canopy(_s: float) -> float:
	return 0.0


func open_side(s: float) -> float:
	for e: Dictionary in route.data.scenery:
		if s >= e.from and s < e.to:
			return e.view
	return 0.0
