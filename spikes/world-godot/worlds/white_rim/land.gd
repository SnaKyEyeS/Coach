extends Landscape
## The canyon, as cross-sections: at any x the land is one line running south
## (z growing) from the mesa, down the wall, over the White Rim bench, off its
## edge to the basin, the river and the far wall. The road's shelves are cut
## into that line where the road passes. The mesh (terrain.gd) joins the lines
## of neighbouring x; `height` reads one.
##
## A line is a list of parts; consecutive parts are joined by one face (the
## floor of a road shelf, or nothing). Points are Vector4(z, y, ground, track).

const TOP := 340.0
const SLOTS := 4  ## road legs stacked at one x, at most
const SHELF_IN := 4.6  ## m of shelf behind the road's centre
const SHELF_OUT := 3.4  ## and in front of it
const TAPER := 14.0  ## m over which a shelf ends beyond a hairpin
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
var _lines := {}


func _init(r: Route, p_rules: Dictionary) -> void:
	super(r, p_rules)
	geo = r.data.geo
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
	_read_legs(geo.drop_s, false)
	_read_legs(geo.climb_s, true)
	_read_bench(geo.drop_s[1], geo.climb_s[0])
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
				bins[b] = [p.z, p.z, p.y, 1]
			else:
				var e: Array = bins[b]
				e[0] = minf(e[0], p.z)
				e[1] = maxf(e[1], p.z)
				e[2] += p.y
				e[3] += 1
		for b: int in bins:
			var e: Array = bins[b]
			bins[b] = [e[0], e[1], e[2] / e[3]]
		legs[k].append({"x0": x0, "x1": x1, "bins": bins})


func _read_bench(from: float, to: float) -> void:
	var s := from
	var sums := {}
	while s < to:
		var p := route.point(s)
		var b := floori(p.x / 8.0)
		if not sums.has(b):
			sums[b] = [0.0, 0.0, 0]
		sums[b][0] += p.y
		sums[b][1] += p.z
		sums[b][2] += 1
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


func river_z(x: float) -> float:
	return _table("river", x)


## Where the river runs: never close under the rim.
func river_at(x: float) -> float:
	return maxf(river_z(x), edge_z(x) + 760.0)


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
	out += (hash2(cx, cy) - 0.5) * (2.6 * sheer + 1.4)
	return out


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
			found = [lerpf(a[2], b[2], t), lerpf(a[0], b[0], t), lerpf(a[1], b[1], t), clampf(1.0 - off / TAPER, 0.0, 1.0)]
		found[0] = minf(found[0], above - 0.3)
		above = found[0]
		out.append(found)
	return out


## The ground north of the rim and the wall, down to the bench.
func _upper(x: float, rim: float, foot_y: float, cut: Array) -> Array:
	var pts: Array[Vector4] = []
	for z: float in MESA:
		var away := smoothstep(150.0, 420.0, -z) if z < -150.0 else 0.0
		# The last few metres are the caprock itself.
		pts.append(Vector4(rim + z, TOP + noise1(x / 260.0 + z / 190.0, 11) * 14.0 * away, 1.0 if z < -4.0 else 0.0, 0.0))
	var want := levels
	for y in want:
		if y <= foot_y + 0.6:
			continue
		var z := rim + depth(y) + flute(x, y) * smoothstep(TOP, TOP - 5.0, y)
		pts.append(Vector4(z, y, 0.0, 0.0))
	pts.append(Vector4(rim + depth(foot_y), foot_y, 0.0, 0.0))
	return pts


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
			if k < SLOTS and w > 0.0 and p.y > y_cut and i >= MESA.size():
				z = minf(z, lerpf(z, c[1] - SHELF_IN, w))
			z = maxf(z, floor_z)
			floor_z = z if p.z < 0.5 else floor_z
			part.append(Vector4(z, p.y, p.z, 0.0))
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
		var natural := rim + depth(y_cut) + flute(x, y_cut) * smoothstep(TOP, TOP - 5.0, y_cut)
		var z_in := lerpf(natural, c[1] - SHELF_IN, w)
		var face := PackedVector4Array()
		# Broken into blocks, stepping back in ledges, never over the road.
		for dy in CUT:
			var y := minf(y_cut + dy * w, TOP - 0.5)
			var z := rim + depth(y) + flute(x, y) * smoothstep(TOP, TOP - 5.0, y)
			var layer := 0 if dy < 2.7 else (1 if dy < 5.3 else (2 if dy < 8.5 else 3))
			var cell := floori(x / 8.0 + layer * 0.5)
			var back := layer * 0.7 + hash2(cell, layer + floori(y_cut / 40.0) * 7 + 77) * 2.6 - 0.9
			z = minf(z, lerpf(z, z_in - back * smoothstep(0.2, 0.6, dy), w))
			z = maxf(z, floor_z)
			floor_z = z
			face.append(Vector4(z, y, 0.0, 0.0))
		# The shelf itself ends this part and begins the next.
		var y := y_cut - 0.14 * w
		z_in = maxf(z_in, floor_z)
		face.append(Vector4(z_in, y, 1.0 if w > 0.5 else 0.0, w))
		parts.append(face)
		floor_z = maxf(lerpf(natural, c[2] + SHELF_OUT, w), z_in)
		upper.insert(i, Vector4(floor_z, y - 0.02, 1.0 if w > 0.5 else 0.0, w))
	# Bench, edge, basin, far side: the same number of points at every x.
	var rest := PackedVector4Array()
	var zf := rim + depth(foot_y)
	var rz := clampf(road_z, zf + 30.0, ze - 6.0)
	var bench_y := func(z: float, ground: float, track: float) -> Vector4:
		var h := by * (1.0 - smoothstep(60.0, 260.0, rz - z))
		var bumps := (noise1(x / 23.0 + z / 17.0, 21) - 0.5) * 2.2 * smoothstep(9.0, 30.0, absf(z - rz))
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
	var zl := clampf(ze - by * 0.55, rz + 2.0, maxf(ze - bare - 0.1, rz + 2.0))
	rest.append(bench_y.call(zl, top, 0.0))
	var inner := maxf(ze - bare, zl + 0.05)
	for e: Array in [[0.18, 0.78], [0.45, 0.72], [0.58, 0.4], [0.82, 0.34], [1.0, 0.0]]:
		var z := lerpf(zl, inner, e[0])
		rest.append(Vector4(z, lerpf(lip, by, e[1]) - 0.14, top, 0.0))
	rest.append(Vector4(inner + 0.2, lip - 0.02, 0.5, 0.0))
	rest.append(Vector4(maxf(ze, inner + 0.3), lip - 0.1, 0.5, 0.0))
	# The White Rim: a thick pale cap, undercut, on broken red-brown columns.
	var slot := absf(noise1(x / 13.0, 31) - 0.5) * 2.0
	var col_out := (sqrt(slot) - 0.65) * 9.0 + (hash2(floori(x / 8.0), 41) - 0.5) * 2.5
	var block := hash2(floori(x / 8.0), 43)
	var slab := (hash2(floori(x / 8.0), 47) - 0.5) * 2.6
	for e: Array in [[0.9, -3.0 - block, 0.0], [0.0, -5.5, 0.0], [-0.6, -9.0, 0.0], [-1.4, -12.0, 0.0],
			[-1.6, -12.2, 0.0], [-7.5, -12.5, 1.0], [-5.0, -26.0, 1.0], [-6.0, -27.5, 1.0], [-3.0, -44.0, 1.0], [-3.5, -46.0, 1.0],
			[0.5, -60.0, 1.0]]:
		rest.append(Vector4(ze + e[0] + col_out * e[2] + slab * (1.0 - e[2]), e[1], 0.5 if e[1] > -12.1 else 0.0, 0.0))
	var last := rest[-1].x
	var rzv := river_at(x)
	var zfar := 3900.0 + (noise1(x / 700.0, 51) - 0.5) * 900.0 + (noise1(x / 190.0, 53) - 0.5) * 220.0
	zfar = maxf(zfar, rzv + 700.0)
	for e: Array in [[last + 30.0, -88.0], [last + 100.0, -124.0], [last + 170.0, -129.0], [last + 173.0, -138.0],
			[last + 290.0, -141.0], [last + 293.0, -150.0],
			[rzv - 180.0, -152.0], [rzv - 110.0, -178.0], [rzv - 40.0, -184.0], [rzv + 40.0, -184.0],
			[rzv + 110.0, -176.0], [rzv + 180.0, -150.0],
			[zfar - 420.0, -146.0], [zfar - 415.0, -136.0], [zfar, -130.0], [zfar + 130.0, -62.0], [zfar + 150.0, -56.0],
			[zfar + 153.0, -12.0], [zfar + 160.0, 0.0], [zfar + 420.0, 8.0], [zfar + 470.0, 58.0], [zfar + 500.0, 70.0],
			[zfar + 640.0, 158.0], [zfar + 680.0, 188.0], [zfar + 690.0, 291.0], [zfar + 720.0, 300.0],
			[zfar + 740.0, 316.0], [zfar + 800.0, 338.0], [zfar + 2600.0, 342.0], [zfar + 5200.0, 344.0]]:
		var y: float = e[1]
		var z: float = e[0]
		if z > zfar - 1.0 and z < zfar + 900.0:
			z += flute(x + 3000.0, y) * 2.4
		rest.append(Vector4(z, y, 0.5 if y > -13.0 and y < 9.0 else 0.0, 0.0))
	parts.append(rest)
	return parts


## Read off the line of the nearest 4 m.
func height(x: float, z: float) -> float:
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
