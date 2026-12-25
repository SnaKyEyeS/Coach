extends RefCounted
## A cliff close beside the road: a massive sandstone face split into upright
## columns by clefts and steps, its plane in and out, hollowed here and there,
## broken at the top, over and under thin beds of softer rock, with slabs fallen
## at its foot. The horizontal lines belong to the soft beds alone.
##
## Each vertex carries in UV the metres along the road and above its floor, so
## that the shader can hang streaks down the face. COLOR.g 0.3 marks a face of
## this wall; COLOR.r says which rock (rock.gdshader), COLOR.a the column's tone.

const Land := preload("land.gd")

const GRID := 4.0  ## m between the places where the ground's height is asked
const PIECE := 90  ## sections per mesh, for culling
const TAPER := 16.0  ## m at least over which a wall rises from nothing at its ends
const GAP := 40.0  ## m without a rise that a wall runs on through, low
const MASSIVE := 0.15
const BEDS := 0.2
const TOP := 0.05  ## the ground behind the wall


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
## [s, how far back it stands, its top (0 to 1), its tone (0 to 1)].
static func _columns(from: float, to: float, rng: RandomNumberGenerator) -> Array:
	var out: Array = []
	var s := from
	var before := 0.0
	while s < to:
		var w := 2.4 + pow(rng.randf(), 2.0) * 10.0
		var end := minf(s + w, to)
		var back := rng.randf_range(-1.8, 1.8)
		var top := rng.randf()
		var tone := rng.randf()
		if not out.is_empty() and rng.randf() < 0.5:
			# A cleft between two columns, narrow and deep.
			out.append([s, maxf(back, before) + rng.randf_range(1.4, 4.0), top * 0.5, tone * 0.3])
		out.append([s + 0.25, back, top, tone])
		if end - s > 5.0:
			var at := s + (end - s) * rng.randf_range(0.3, 0.7)
			out.append([at, back + rng.randf_range(-0.7, 0.5), top + rng.randf_range(-0.1, 0.1), tone])
		out.append([maxf(end - 0.25, s + 0.3), back + rng.randf_range(-0.3, 0.3), top, tone])
		before = back
		s = end
	return out


## [vertices, normals, colours, indices, uvs] per piece; `side` is -1 or 1,
## `frame` gives for s the road's point and the way to its right.
static func pieces(run: Array, side: float, frame: Callable, natural: Callable, reach_at: Callable,
		rng: RandomNumberGenerator, squeeze := 1.0) -> Array:
	var seed_ := 140 + int(side)
	var rows: Array = []  # [points, uvs, tone]
	for c: Array in _columns(float(run[0][0]), float(run[-1][0]), rng):
		var s: float = c[0]
		var at: Array = frame.call(s)
		var p: Vector3 = at[0]
		var out: Vector3 = at[1] * side
		var floor_y := p.y - 0.3
		var h := _height(run, s)
		var reach: float = reach_at.call(s, side)
		var jag := Land.noise1(s / 13.0, seed_) - 0.5
		var foot := 4.35 + jag * 0.6
		var beds := minf(h * 0.12, 3.0) * (0.55 + 0.9 * float(c[2]))
		var ledge := Land.noise1(s / 6.0, seed_ + 3) * 1.1
		var butt := (Land.noise1(s / 43.0, seed_ + 5) - 0.5) * 9.0 + (Land.noise1(s / 16.0, seed_ + 9) - 0.5) * 3.0
		var face := foot + maxf(2.0 + butt + float(c[1]), 0.9)
		# The soft beds break where the columns do.
		var toe := foot + float(c[1]) * 0.25
		var height := h * (0.84 + 0.34 * Land.noise1(s / 27.0, seed_ + 13) + 0.1 * (float(c[2]) - 0.5))
		var top := clampf(beds + (height - beds) * (0.55 + 0.4 * float(c[2])), beds + 0.5, height)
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
		var profile := [
			[foot - 0.05, -0.6], [foot + 0.1, 0.0],
			[toe + 0.55 + ledge * 0.3, minf(h * 0.05, 0.9) * (0.5 + ledge)],
			[toe + 0.7 + ledge * 0.3, beds * 0.55], [toe + 1.2 + ledge * 0.7, beds * 0.55 + 0.12],
			[toe + 1.3 + ledge * 0.7, beds], [face, beds + 0.12],
			[face + hollow, beds + 0.2], [face + hollow * 0.8, roof], [face - minf(hollow, 0.4), roof + 0.05],
			[face + lean * 0.3, shelf_y], [face + lean * 0.3 + step, shelf_y + 0.1], [face + lean + step, top],
			[face + lean + step + set1, top + 0.25], [face + lean + step + set1 + 0.3, upper],
			[face + lean + step + set1 + 0.3 + set2, upper + 0.2], [face + lean + step + set1 + 0.7 + set2, maxf(height, upper + 0.3)]]
		var points := PackedVector3Array()
		var uvs := PackedVector2Array()
		var last := 0.0
		for k in profile.size():
			var o: float = minf(float(profile[k][0]), reach - 0.02 * (profile.size() - k))
			# The roof of an alcove comes forward again.
			if squeeze < 1.0:
				# Laid against a face the land has: the same forms, shallower.
				o = minf(foot + (o - foot) * squeeze, foot + 3.3 + 0.02 * k) if o > foot else o
			o = maxf(o, last + 0.02) if k != 9 else o
			last = o
			var y := floor_y + float(profile[k][1])
			points.append(Vector3(p.x + out.x * o, y, p.z + out.z * o))
			uvs.append(Vector2(s, y - floor_y))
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
		rows.append([points, uvs, 0.6 + 0.4 * float(c[3]), Vector3(p.x + out.x * reach, floor_y - 1.0, p.z + out.z * reach) if far >= floor_y - 5.0 and squeeze == 1.0 else end])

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
				var rock := BEDS if k < 6 or (k >= 12 and k < 16) else (TOP if k >= 16 else MASSIVE)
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
