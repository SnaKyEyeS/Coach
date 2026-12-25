extends RefCounted
## A cliff close beside the road: a massive sandstone face split into upright
## columns by clefts and steps, its plane in and out, hollowed here and there,
## broken at the top, over and under thin beds of softer rock, with slabs fallen
## at its foot. The horizontal lines belong to the soft beds alone.
##
## The cliff is not one thing for twelve kilometres: each stretch and each side
## has a character (STRETCHES), with side canyons opening in it. At its foot a
## talus: a slope of rubble, high under a cleft and next to nothing under a sound
## face. The stones lying on it are planted, not meshed (`spots`, scatter.gd).
##
## Each vertex carries in UV the metres along the road and above its floor, so
## that the shader can hang streaks down the face. COLOR.g 0.3 marks a face of
## this wall; COLOR.r says which rock (rock.gdshader), COLOR.a the column's tone.

const Land := preload("land.gd")

const GRID := 4.0  ## m between the places where the ground's height is asked
const PIECE := 180  ## sections per mesh, for culling
const TAPER := 16.0  ## m at least over which a wall rises from nothing at its ends
const GAP := 40.0  ## m without a rise that a wall runs on through, low
const MASSIVE := 0.15
const BEDS := 0.2
const TOP := 0.05  ## the ground behind the wall
const TALUS := 0.12

## Every stretch is the same rock, cut into the same columns (_columns); what
## differs is how deep its clefts are (`depth`), how far its columns stand in
## and out (`relief`), how much their tops differ (`uneven`), how much has
## fallen (`talus`) and how far its middle stands back (`bowl`, m).
const KINDS := {
	"broken": {"depth": 1.0, "relief": 1.0, "uneven": 1.0, "talus": 1.0, "bowl": 0.0},
	"tall": {"depth": 0.9, "relief": 0.8, "uneven": 0.5, "talus": 0.8, "bowl": 0.0},
	"towers": {"depth": 1.5, "relief": 1.25, "uneven": 1.8, "talus": 1.4, "bowl": 0.0},
	"bowl": {"depth": 1.0, "relief": 1.0, "uneven": 0.8, "talus": 1.6, "bowl": 13.0},
}
## [from m of the lap, the left side's kind, the right side's]: by the river
## from the wash to the climb's black streaks, then up the climb's named places.
const STRETCHES := [
	[0.0, "broken", "broken"], [2100.0, "tall", "tall"], [2900.0, "broken", "broken"], [3900.0, "towers", "towers"],
	[4600.0, "tall", "tall"], [8600.0, "broken", "broken"], [9500.0, "tall", "tall"], [10500.0, "broken", "broken"],
	[11450.0, "towers", "tall"], [12350.0, "bowl", "tall"], [12900.0, "broken", "broken"], [13600.0, "towers", "broken"],
	[14350.0, "bowl", "tall"], [15150.0, "broken", "towers"], [15900.0, "tall", "bowl"], [16800.0, "towers", "broken"],
	[17500.0, "tall", "towers"], [18150.0, "broken", "broken"], [19500.0, "tall", "tall"],
	[21000.0, "broken", "broken"], [22700.0, "towers", "towers"], [23150.0, "broken", "broken"], [23700.0, "towers", "towers"],
	[24200.0, "broken", "broken"], [25200.0, "tall", "tall"], [25700.0, "towers", "towers"],
	[26100.0, "broken", "broken"],
]
## Here the wall is as first built, its low soft beds at the foot and nothing
## fallen: the blocks close beside the climb about 19.2 km.
const KEPT := [18750.0, 19650.0]
## Side canyons: [from m, to m, side]; each opens `MOUTH` m back into the rock.
const MOUTHS := [[12060.0, 12100.0, -1.0], [13950.0, 13984.0, -1.0], [16420.0, 16470.0, 1.0],
	[17330.0, 17356.0, 1.0]]
const MOUTH := 24.0
const FLANK := 13.0  ## m of road over which a side canyon's flank turns in


## The stretch `s` lies in: [its kind, from, to].
static func stretch(s: float, side: float) -> Array:
	var k := STRETCHES.size() - 1
	while k > 0 and s < float(STRETCHES[k][0]):
		k -= 1
	var to: float = STRETCHES[k + 1][0] if k + 1 < STRETCHES.size() else 1e9
	return [KINDS[STRETCHES[k][1 if side < 0.0 else 2]], float(STRETCHES[k][0]), to]


## How far back of its line the wall stands at `s`: a bowl, or a side canyon.
static func set_back(s: float, side: float) -> float:
	var here := stretch(s, side)
	var back := 0.0
	if float(here[0].bowl) > 0.0:
		back = float(here[0].bowl) * sin(PI * clampf((s - float(here[1])) / minf(float(here[2]) - float(here[1]), 700.0), 0.0, 1.0))
	for m: Array in MOUTHS:
		if m[2] == side:
			back += MOUTH * smoothstep(float(m[0]) - FLANK, float(m[0]) + 3.0, s) * (1.0 - smoothstep(float(m[1]) - 3.0, float(m[1]) + FLANK, s))
	return back


## The runs of one side: each an Array of [s, height] at every GRID where the
## ground stands `over` it.
static func runs(from: float, to: float, rise: Callable) -> Array:
	var out: Array = []
	var run: Array = []
	var gap: Array = []
	var s := from
	while s <= to:
		var h: float = rise.call(s)
		if h > 2.5:
			run.append_array(gap)
			gap = []
			run.append([s, minf(h, 70.0)])
		elif not run.is_empty():
			gap.append([s, 3.0])
			if gap.size() * GRID > GAP:
				out.append(run)
				run = []
				gap = []
		s += GRID
	if not run.is_empty():
		out.append(run)
	return out


static func _height(run: Array, s: float) -> float:
	var f := clampf((s - float(run[0][0])) / GRID, 0.0, run.size() - 1.0)
	var sum := 0.0
	for k in range(-1, 2):
		var at := clampf(f + k * 1.5, 0.0, run.size() - 1.0)
		var i := int(at)
		sum += lerpf(run[i][1], run[mini(i + 1, run.size() - 1)][1], at - i)
	var h := sum / 3.0
	var ends := minf(s - float(run[0][0]), float(run[-1][0]) - s)
	return maxf(h * smoothstep(0.0, maxf(TAPER, h * 1.6), ends), 2.6)


## Where along the run a section is cut, and what its column is like there:
## [s, how far back it stands, its top (0 to 1), its tone (0 to 1)]. The clefts
## are added to `clefts` as [s, how deep].
static func _columns(from: float, to: float, side: float, rng: RandomNumberGenerator, clefts: Array) -> Array:
	var out: Array = []
	var s := from
	var before := 0.0
	while s < to:
		var w := 2.4 + pow(rng.randf(), 2.0) * 10.0
		var end := minf(s + w, to)
		var back := rng.randf_range(-1.8, 1.8)
		var top := rng.randf()
		var tone := rng.randf()
		# The kind scales what was drawn and draws nothing of its own, so one
		# stretch's character leaves the next one's columns where they were.
		var kind: Dictionary = stretch(s, side)[0]
		back *= float(kind.relief)
		top = 0.5 + (top - 0.5) * float(kind.uneven)
		if not out.is_empty() and rng.randf() < 0.5:
			# A cleft between two columns, narrow and deep.
			var depth := rng.randf_range(1.4, 4.0) * float(kind.depth)
			out.append([s, maxf(back, before) + depth, top * 0.5, tone * 0.3])
			clefts.append([s, depth])
		out.append([s + 0.25, back, top, tone])
		if end - s > 5.0:
			var at := s + (end - s) * rng.randf_range(0.3, 0.7)
			out.append([at, back + rng.randf_range(-0.7, 0.5), top + rng.randf_range(-0.1, 0.1), tone])
		out.append([maxf(end - 0.25, s + 0.3), back + rng.randf_range(-0.3, 0.3), top, tone])
		before = back
		s = end
	# A side canyon's flanks are cut into ribs like any wall.
	for m: Array in MOUTHS:
		if m[2] != side:
			continue
		var own := RandomNumberGenerator.new()
		own.seed = int(m[0])
		var at := float(m[0]) - FLANK
		while at < float(m[1]) + FLANK:
			if at > from and at < to and (at < float(m[0]) + 3.0 or at > float(m[1]) - 3.0):
				var deep := own.randf_range(-2.2, 2.2)
				out.append([at, deep, own.randf(), own.randf()])
				if deep > 0.8:
					clefts.append([at, deep])
			at += own.randf_range(1.2, 2.6)
	out.sort_custom(func(a: Array, b: Array) -> bool: return a[0] < b[0])
	# Sections close enough together for the talus to take its shape: on the
	# line between their neighbours, so the face is the same.
	var close: Array = []
	for i in out.size():
		if i > 0:
			var a: Array = out[i - 1]
			var b: Array = out[i]
			var cuts := floori((float(b[0]) - float(a[0])) / 4.0)
			for c in cuts:
				var t := (c + 1.0) / (cuts + 1.0)
				if not _kept(lerpf(a[0], b[0], t)):
					close.append([lerpf(a[0], b[0], t), lerpf(a[1], b[1], t), lerpf(a[2], b[2], t), a[3]])
		close.append(out[i])
	return close


static func _kept(s: float) -> bool:
	return s > float(KEPT[0]) and s < float(KEPT[1])


## [vertices, normals, colours, indices, uvs] per piece; `side` is -1 or 1,
## `frame` gives for s the road's point and the way to its right.
static func pieces(run: Array, side: float, frame: Callable, natural: Callable, reach_at: Callable,
		rng: RandomNumberGenerator, spots: Array, squeeze := 1.0) -> Array:
	var seed_ := 140 + int(side)
	var rows: Array = []  # [points, uvs, tone]
	var clefts: Array = []
	var cuts := _columns(float(run[0][0]), float(run[-1][0]), side, rng, clefts)
	# The stones have numbers of their own, so that planting.gd and the mesh
	# make the same wall.
	var strewn := RandomNumberGenerator.new()
	strewn.seed = 1000 + int(float(run[0][0])) * 2 + int(side > 0.0)
	var last_s: float = run[0][0]
	for c: Array in cuts:
		var s: float = c[0]
		var at: Array = frame.call(s)
		var p: Vector3 = at[0]
		var out: Vector3 = at[1] * side
		var floor_y := p.y - 0.3
		var h := _height(run, s)
		var reach: float = reach_at.call(s, side)
		var jag := Land.noise1(s / 13.0, seed_) - 0.5
		var foot := 4.35 + jag * 0.6
		var butt := (Land.noise1(s / 43.0, seed_ + 5) - 0.5) * 9.0 + (Land.noise1(s / 16.0, seed_ + 9) - 0.5) * 3.0
		var kind: Dictionary = stretch(s, side)[0]
		var back := set_back(s, side)
		var face := foot + maxf(2.0 + butt + float(c[1]), 0.9) + back
		# What has fallen: under the deep clefts, in fans, and by lengths of the
		# wall next to nothing under its sound faces.
		var fallen := 0.15
		for cleft: Array in clefts:
			var off := (s - float(cleft[0])) / (3.5 + float(cleft[1]))
			if absf(off) < 2.0:
				fallen = maxf(fallen, float(cleft[1]) * 1.5 * exp(-off * off))
		fallen *= smoothstep(0.34, 0.66, Land.noise1(s / 23.0, seed_ + 3)) * 1.5
		fallen = clampf(fallen * float(kind.talus) + back * 0.12, 0.05, minf(h * 0.3, 8.0))
		# Against the road's cut faces there is little room: a low spread only.
		if squeeze < 1.0:
			fallen = minf(fallen, 1.4)
		var kept := _kept(s)
		if kept:
			fallen = 0.05
		# It needs ground to lie on.
		face = maxf(face, foot + fallen * 0.85)
		var height := h * (0.84 + 0.34 * Land.noise1(s / 27.0, seed_ + 13) + 0.12 * (float(c[2]) - 0.5))
		var beds := clampf(minf(h * 0.12, 3.0) * (0.55 + 0.9 * float(c[2])) if kept else fallen, 0.0, height - 1.0)
		var top := clampf(beds + (height - beds) * (0.55 + 0.4 * float(c[2])), beds + 0.5, maxf(height, beds + 0.6))
		# An alcove: the foot of the massive bed fallen out under an arch.
		var hollow := maxf(Land.noise1(s / 34.0, seed_ + 17) - 0.64, 0.0) * 16.0 if h > 16.0 else 0.0
		var roof := beds + (top - beds) * minf(hollow * 0.12, 0.55)
		var lean := 0.035 * (top - beds)
		var set1 := 0.8 + Land.noise1(s / 8.0, seed_ + 19) * 3.0
		var set2 := 0.6 + Land.noise1(s / 11.0, seed_ + 23) * 3.5
		var upper := top + 0.25 + (height - top) * 0.55
		# A ledge part way up this column, at a height of its own.
		var shelf_y := lerpf(roof, top, 0.2 + 0.65 * fposmod(float(c[2]) * 7.3, 1.0))
		var step := maxf(fposmod(float(c[3]) * 5.1, 1.0) - 0.35, 0.0) * 2.6
		# Rubble lies uneven.
		var rough := func(k: int) -> float:
			return Land.hash2(roundi(s * 4.0), k + seed_) - 0.5
		# The slope's toe runs out unevenly where much has fallen.
		var from_o := foot + 0.05 - clampf(fallen - 0.3, 0.0, 1.5) * Land.noise1(s / 2.7, seed_ + 37)
		var up := face - 0.15
		var deep := beds - fallen
		var ledge_o := minf(2.0, deep * 0.4) * (0.4 + 1.2 * Land.noise1(s / 14.0, seed_ + 31))
		var profile := [
			[minf(foot, from_o) - 0.1, -0.6], [from_o, 0.03],
			[lerpf(from_o, up, 0.28) + rough.call(1) * 0.5, fallen * 0.16 + rough.call(2) * minf(fallen, 1.0) * 0.5],
			[lerpf(from_o, up, 0.55) + rough.call(3) * 0.7, fallen * 0.48 + rough.call(4) * minf(fallen, 1.4) * 0.6],
			[lerpf(from_o, up, 0.8) + rough.call(5) * 0.6, fallen * 0.78 + rough.call(6) * minf(fallen, 1.2) * 0.5],
			[up, fallen],
			# Ledges of the soft beds, where there are any.
			[face - ledge_o, fallen + deep * 0.05], [face - ledge_o * 0.9, fallen + deep * 0.46],
			[face - ledge_o * 0.35, fallen + deep * 0.52], [face - ledge_o * 0.3, fallen + deep * 0.94],
			[face, beds + 0.12],
			[face + hollow, beds + 0.2], [face + hollow * 0.8, roof], [face - minf(hollow, 0.4), roof + 0.05],
			[face + lean * 0.3, shelf_y], [face + lean * 0.3 + step, shelf_y + 0.1], [face + lean + step, top],
			[face + lean + step + set1, top + 0.25], [face + lean + step + set1 + 0.3, upper],
			[face + lean + step + set1 + 0.3 + set2, upper + 0.2], [face + lean + step + set1 + 0.7 + set2, maxf(height, upper + 0.3)]]
		if kept:
			# The same rock over a low ledge of soft beds, as many points.
			var ledge := Land.noise1(s / 6.0, seed_ + 3) * 1.1
			var toe := foot + float(c[1]) * 0.25
			var lip := [toe + 1.3 + ledge * 0.7, beds]
			var first := [[foot - 0.05, -0.6], [foot + 0.1, 0.0],
				[toe + 0.55 + ledge * 0.3, minf(h * 0.05, 0.9) * (0.5 + ledge)],
				[toe + 0.7 + ledge * 0.3, beds * 0.55], [toe + 1.2 + ledge * 0.7, beds * 0.55 + 0.12],
				lip, lip, lip, lip, lip]
			first.append_array(profile.slice(10))
			profile = first
		var points := PackedVector3Array()
		var uvs := PackedVector2Array()
		var last := 0.0
		for k in profile.size():
			var o: float = minf(float(profile[k][0]), reach - 0.02 * (profile.size() - k))
			# The roof of an alcove comes forward again.
			if squeeze < 1.0:
				# Laid against a face the land has: the same forms, shallower.
				o = minf(foot + (o - foot) * squeeze, foot + 3.3 + 0.02 * k) if o > foot else o
			o = maxf(o, last + 0.02) if k != 13 else o
			last = o
			var y := floor_y + float(profile[k][1])
			points.append(Vector3(p.x + out.x * o, y, p.z + out.z * o))
			uvs.append(Vector2(s, y - floor_y))
		if s > last_s and not kept:
			_strew(spots, strewn, p, out, minf(s - last_s, 8.0), floor_y, points, h)
			last_s = s
		var far: float = natural.call(p, out, reach)
		var end := Vector3(p.x + out.x * reach, minf(far - 0.5, floor_y + height), p.z + out.z * reach)
		if far < floor_y - 5.0:
			# Nothing behind it: a fin, its back straight down.
			var o := minf(last + 1.5, reach)
			end = Vector3(p.x + out.x * o, float(natural.call(p, out, o)) - 1.0, p.z + out.z * o)
		if squeeze < 1.0:
			# Back into the rock behind it.
			end = Vector3(p.x + out.x * (reach + 1.6), floor_y + height, p.z + out.z * (reach + 1.6))
		points.append(end)
		uvs.append(Vector2(s, end.y - floor_y))
		rows.append([points, uvs, 0.6 + 0.4 * float(c[3]), Vector3(p.x + out.x * reach, floor_y - 1.0, p.z + out.z * reach) if far >= floor_y - 5.0 and squeeze == 1.0 else end, deep, kept])

	var made: Array = []
	for first in range(0, rows.size() - 1, PIECE):
		var v := PackedVector3Array()
		var col := PackedColorArray()
		var uv := PackedVector2Array()
		var idx := PackedInt32Array()
		for i in range(first, mini(first + PIECE, rows.size() - 1)):
			var a: Array = rows[i]
			var b: Array = rows[i + 1]
			for k in (a[0] as PackedVector3Array).size() - 1:
				var rock := (BEDS if a[5] else TALUS) if k < 5 else (BEDS if k < 10 and (a[5] or a[4] > 0.6) else (BEDS if k >= 16 and k < 20 else (TOP if k >= 20 else MASSIVE)))
				var colour := Color(rock, 0.3, 0.0, a[2])
				var n := v.size()
				v.append_array([a[0][k], b[0][k], b[0][k + 1], a[0][k + 1]])
				uv.append_array([a[1][k], b[1][k], b[1][k + 1], a[1][k + 1]])
				col.append_array([colour, colour, colour, colour])
				idx.append_array([n, n + 1, n + 2, n, n + 2, n + 3])
		made.append([v, col, idx, uv])
	# The two ends are closed, or one would look into the rock.
	for e: int in [0, rows.size() - 1]:
		if made.is_empty():
			break
		var piece: Array = made[0 if e == 0 else made.size() - 1]
		var points: PackedVector3Array = rows[e][0]
		var n: int = (piece[0] as PackedVector3Array).size()
		piece[0].append(rows[e][3])
		piece[1].append(Color(MASSIVE, 0.3, 0.0, 0.8))
		piece[3].append(Vector2(rows[e][1][0].x, 0.0))
		for k in points.size():
			piece[0].append(points[k])
			piece[1].append(Color(MASSIVE, 0.3, 0.0, 0.8))
			# Across the end the streaks run by the depth into the rock.
			piece[3].append(rows[e][1][k] + Vector2(Vector2(points[k].x, points[k].z).distance_to(Vector2(points[0].x, points[0].z)), 0.0))
		for k in points.size() - 1:
			piece[2].append_array([n, n + 1 + k, n + 2 + k])
	var out_pieces: Array = []
	for piece: Array in made:
		var nor := PackedVector3Array()
		nor.resize((piece[0] as PackedVector3Array).size())
		nor.fill(Vector3.UP)
		out_pieces.append([piece[0], nor, piece[1], piece[2], piece[3]])
	return out_pieces


## The stones lying on a stretch `ds` long of the talus whose section is
## `points` (the first six are its slope): [where, how large, how far from the
## camera it shows]. A few bushes stand among them, marked by a size below zero.
static func _strew(spots: Array, rng: RandomNumberGenerator, p: Vector3, out: Vector3, ds: float,
		floor_y: float, points: PackedVector3Array, h: float) -> void:
	var fallen: float = points[5].y - floor_y
	var flat := Vector2(points[1].x - p.x, points[1].z - p.z).length()
	var along := out.cross(Vector3.UP)
	var n := ds * (0.6 + minf(fallen, 6.0) * 1.7)
	for i in int(n) + int(rng.randf() < fposmod(n, 1.0)):
		# Up the slope: many small near the road, the great blocks higher or
		# run out to the foot.
		var t := pow(rng.randf(), 0.8) * 5.0
		var k := clampi(int(t), 0, 4) + 1
		var at := points[k].lerp(points[mini(k + 1, 5)], t - int(t))
		# Three sizes: a few great blocks, stones, and much small stuff.
		var roll := rng.randf()
		var size := rng.randf_range(1.2, 1.4 + fallen * 0.25) if roll < 0.06 + 0.012 * fallen \
				else (rng.randf_range(0.6, 1.0) if roll < 0.4 else rng.randf_range(0.25, 0.55))
		if t < 1.0:
			size *= 0.55
		at += along * rng.randf_range(-0.5, 0.5) * ds
		var off := Vector2(at.x - p.x, at.z - p.z).length()
		# Nothing on the track.
		var least := 2.4 + size * 0.7
		if off < least:
			at += out * (least - off)
		at.y -= size * 0.04
		spots.append([at, size])
	# Some have run on over the verge, each as far as it would: no ruled edge.
	if fallen > 0.4:
		for i in int(ds * minf(fallen, 3.0) * 0.45 + rng.randf()):
			var off := flat - pow(rng.randf(), 1.7) * 2.0
			var size := rng.randf_range(0.15, 0.4) * (2.0 if rng.randf() < 0.1 else 1.0)
			spots.append([Vector3(p.x, floor_y + size * 0.1, p.z) + out * maxf(off, 2.4 + size * 0.7)
					+ along * rng.randf_range(-0.5, 0.5) * ds, size])
	# And small stones all over the ground the slope covers, however low.
	var wide := Vector2(points[5].x - points[1].x, points[5].z - points[1].z).length()
	for i in int(ds * minf(wide, 8.0) * 0.55 + rng.randf()):
		var t := rng.randf() * 4.0
		var at := points[int(t) + 1].lerp(points[int(t) + 2], t - int(t)) + along * rng.randf_range(-0.5, 0.5) * ds
		var size := rng.randf_range(0.18, 0.45)
		if Vector2(at.x - p.x, at.z - p.z).length() > 2.4 + size * 0.7:
			spots.append([at, size])
	# Small stuff run out on the floor, and sand's bushes in the corners.
	for i in int(ds * (0.3 + maxf(flat - 3.0, 0.0) * 0.45) + rng.randf()):
		var off := rng.randf_range(2.6, maxf(flat, 3.0))
		spots.append([Vector3(p.x, floor_y + 0.03, p.z) + out * off + along * rng.randf_range(-0.5, 0.5) * ds,
				rng.randf_range(0.07, 0.2)])
	if rng.randf() < ds * 0.035 and h > 6.0:
		var off := maxf(flat - 0.2, 3.2)
		spots.append([Vector3(p.x, floor_y, p.z) + out * off + along * rng.randf_range(-0.5, 0.5) * ds,
				-rng.randf_range(0.5, 1.1)])


## A free-standing blade of rock in a side canyon's mouth.
static func fin(at: Vector3, along: Vector3, long: float, tall: float, thick: float) -> Array:
	return slab(at + Vector3(0, tall * 0.5 - 0.5, 0), Vector3(long, tall, thick), atan2(-along.z, along.x), 0.0, 0.7)


## Slabs fallen from the face, lying as they came down: [vertices, indices,
## colours]. `clear` is how near the road's middle one may come.
static func slab(centre: Vector3, size: Vector3, yaw: float, tip: float, tone: float) -> Array:
	var basis := Basis(Vector3.UP, yaw) * Basis(Vector3.RIGHT, tip)
	var v := PackedVector3Array()
	for y: float in [-0.5, 0.5]:
		for e: Array in [[-0.5, -0.35], [0.15, -0.5], [0.5, -0.1], [0.3, 0.5], [-0.45, 0.4]]:
			var shrink := 0.82 if y > 0.0 else 1.0
			v.append(centre + basis * Vector3(e[0] * size.x * shrink, y * size.y, e[1] * size.z * shrink))
	var idx := PackedInt32Array()
	for i in 5:
		var j := (i + 1) % 5
		idx.append_array([i, j, j + 5, i, j + 5, i + 5])
	for i in range(1, 4):
		idx.append_array([5, 5 + i, 6 + i])
	var col := PackedColorArray()
	col.resize(v.size())
	col.fill(Color(MASSIVE, 0.3, 0.0, 0.6 + 0.4 * tone))
	return [v, idx, col]
