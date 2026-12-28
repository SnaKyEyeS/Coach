extends RefCounted
## The river road as a shelf cut in the rock: the track and a narrow verge,
## a ledged face over it on the side the ground stands higher, a broken edge
## and a drop on the other. It follows the road exactly; the gorge's grid lies
## well under it (gorge.gd `ground`), so no cell has to be fine.

const Land := preload("land.gd")
const Landmarks := preload("landmarks.gd")
const Terrain := preload("terrain.gd")
const Wall := preload("wall.gd")

const STEP := 4.0  ## m between cross-sections
const PIECE := 60  ## sections per mesh, for culling
const FAR := 36.0  ## m from the road's middle where it meets the gorge's ground
## Where the bench ends the road goes out over the gorge to its first hairpin.
## The shelf begins this far before the river road does (the bench still carries
## those metres), and a blade of the wall's rock stands over it on the left,
## the side of the rim: [from, to], m from the river road's start.
const EARLY := 8.0
const BROW := [-4.0, 68.0]
const BLADE := 13.0  ## m from the road's middle to the blade's back
## Where two legs of the climb pass a few metres apart in plan and tens of
## metres apart in height, the upper shelf is cut back clear of the lower road
## and would leave the upper road in the air (_wedges). PAST is how far beyond
## the road's edge the rock under it reaches, and CLEAR how high over the lower
## road its foot stays.
const PAST := 0.35
const CLEAR := 13.0
const WEDGE_STEP := 2.0  ## m between the wedge's cross-sections
const WEDGE_JOIN := 40.0  ## m of carried road that a wedge runs on through
## One face of the shelf: [COLOR.r, COLOR.g, COLOR.b] of each strip.
const FLOOR := Color(1.0, 1.0, 0.0)
const CUT := Color(0.0, 0.3, 0.75)
const ROCK := Color(0.0, 0.3, 0.0)
const TALUS := Color(0.0, 0.0, 0.3)


static func build(root: Node3D, land: Land, cliff: Material, shelf: Material) -> void:
	for piece: Array in pieces(land):
		var uv: PackedVector2Array = piece[4] if piece.size() > 4 else PackedVector2Array()
		# The cliffs (wall.gd) are the pieces that carry UV.
		var is_cliff: bool = piece.size() > 4
		Landmarks._instance(root, Terrain._mesh(piece[0], piece[1], piece[2], uv, piece[3]),
				cliff if is_cliff else shelf, "wall" if is_cliff else "shelf")


## The shelf's triangles, [vertices, normals, colours, indices] per piece; the
## fallen blocks are the last. tools/check_ground.gd reads them too.
static func pieces(land: Land, spots: Array = []) -> Array:
	var out: Array = []
	var from := float(land.geo.river_s[0])
	var to := float(land.geo.river_s[1])
	var rng := RandomNumberGenerator.new()
	rng.seed = 83
	var blocks: Array = []
	# The stretch off the bench has numbers of its own, so that the rest of the
	# river road stays as it is.
	var early := RandomNumberGenerator.new()
	early.seed = 87
	var first_blocks: Array = []
	var rows: Array = []  # per section: per side: [points, colours]
	var s := from - EARLY
	while s <= to - 40.0:
		var p := land.route.point(s)
		var right := land.route.right(s)
		# On the inner side of a bend the faces must not cross each other.
		var turn := land.route.right(s - 6.0).signed_angle_to(land.route.right(s + 6.0), Vector3.UP)
		var row: Array = []
		var ridge := _ridge(land, s)
		var brow := s <= from + float(BROW[1])
		# Where the shelf lay as it does further on, what it drew there is still
		# drawn, and thrown away.
		var thrown: Array = []
		if brow and s >= from + 40.0:
			for side: float in [-1.0, 1.0]:
				_face(land, p, right * side, s, side, FAR, rng, thrown, ridge, false)
		var dice := early if brow else rng
		var into := first_blocks if brow else blocks
		for side: float in [-1.0, 1.0]:
			var reach := FAR
			if absf(turn) > 0.02 and signf(turn) == -side:
				reach = clampf(0.8 * 12.0 / absf(turn), 6.0, FAR)
			row.append(_face(land, p, right * side, s, side, reach, dice, into, ridge, brow))
		# Rock breaks through: a knob standing on the edge now and then.
		if ridge and s >= from + 40.0 and rng.randf() < 0.09:
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var at := p + right * side * rng.randf_range(5.0, 7.0)
			var r := rng.randf_range(1.0, 2.4)
			var top := p.y + rng.randf_range(0.8, 4.5)
			(thrown if brow else blocks).append(Landmarks.tower(Vector2(at.x, at.z), [[top, r * 0.55], [top - 0.5, r], [top - 2.0, r * 0.8],
				[top - 3.0, r * 1.15], [p.y - 9.0, r * 1.5]], 7, blocks.size(), 0.45, r * 0.15))
		rows.append(row)
		s += STEP
	for first in range(0, rows.size() - 1, PIECE):
		var v := PackedVector3Array()
		var nor := PackedVector3Array()
		var col := PackedColorArray()
		var idx := PackedInt32Array()
		for i in range(first, mini(first + PIECE, rows.size() - 1)):
			for side in 2:
				var a: Array = rows[i][side]
				var b: Array = rows[i + 1][side]
				for k in (a[0] as PackedVector3Array).size() - 1:
					var at := v.size()
					v.append_array([a[0][k], b[0][k], b[0][k + 1], a[0][k + 1]])
					var colour: Color = a[1][k]
					col.append_array([colour, colour, colour, colour])
					idx.append_array([at, at + 1, at + 2, at, at + 2, at + 3])
		nor.resize(v.size())
		nor.fill(Vector3.UP)
		out.append([v, nor, col, idx])
	blocks.append_array(first_blocks)
	if blocks:
		var v := PackedVector3Array()
		var idx := PackedInt32Array()
		for block: Array in blocks:
			var first := v.size()
			v.append_array(block[0])
			for i: int in block[1]:
				idx.append(first + i)
		var nor := PackedVector3Array()
		nor.resize(v.size())
		nor.fill(Vector3.UP)
		var col := PackedColorArray()
		col.resize(v.size())
		col.fill(Color(0.0, 0.0, 0.0))
		out.append([v, nor, col, idx])
	out.append_array(cliffs(land, spots))
	return out


## Every cliff beside the road; what has fallen at their feet is added to
## `spots` (wall.gd `_strew`), for scatter.gd to plant.
static func cliffs(land: Land, spots: Array) -> Array:
	land.cliffs_lock.lock()
	if land.cliffs_made.is_empty():
		var lying: Array = []
		land.cliffs_made = [_cliffs(land, lying), lying]
	land.cliffs_lock.unlock()
	spots.append_array(land.cliffs_made[1])
	return land.cliffs_made[0]


static func _cliffs(land: Land, spots: Array) -> Array:
	var out := _walls(land, float(land.geo.river_s[0]) + 40.0, float(land.geo.river_s[1]) - 40.0, spots)
	out.append_array(_brow(land, spots))
	for span: Array in [land.geo.drop_s, land.geo.climb_s]:
		out.append_array(_facings(land, float(span[0]), float(span[1]), spots))
		out.append_array(_wedges(land, float(span[0]), float(span[1])))
	return out


## Rock under a road that the land does not carry: wherever the road's outer
## edge stands over the air, a wedge from inside the wall to just past that edge,
## its underside stepping back into the face. It overhangs as rock does, and is
## no deeper than leaves CLEAR over a road below.
static func _wedges(land: Land, from: float, to: float) -> Array:
	var runs: Array = []  # [first, last] m
	var s := from
	while s <= to:
		var p := land.route.point(s)
		var edge := p - land.route.right(s) * Land.ROAD_HALF
		if land.height(edge.x, edge.z) < p.y - 1.0:
			# One wedge runs on over a short carried stretch: two would lie in
			# each other there.
			if runs and s - float(runs[-1][1]) < WEDGE_JOIN:
				runs[-1][1] = s
			else:
				runs.append([s, s])
		s += WEDGE_STEP
	var out: Array = []
	for r: Array in runs:
		out.append_array(_wedge(land, float(r[0]) - 4.0 * WEDGE_STEP, float(r[1]) + 4.0 * WEDGE_STEP))
	return out


## One wedge, [its floor, its rock]: see _wedges.
static func _wedge(land: Land, from: float, to: float) -> Array:
	var tops: Array = []  # per section: [in the wall, the lip]
	var rocks: Array = []  # per section: [points, uvs, tone]
	var s := from
	while s <= to + 0.01:
		var p := land.route.point(s)
		var air := -land.route.right(s)
		# Just under the shelf's own floor, so that the two do not fight.
		var floor_y := p.y - 0.24
		# The rock's columns, as unequal as the wall's.
		var jag := Land.noise1(s / 6.0, 151) - 0.5
		var fine := Land.noise1(s / 2.3, 157) - 0.5
		var lip := Land.ROAD_HALF + PAST + jag * 0.3 + fine * 0.2
		# How far out of the road's middle the wall stands at a height (negative).
		var wall := func(y: float) -> float:
			var o := -Land.SHELF_IN
			for i in 3:
				var q := p + air * o
				o = (_face_z(land, q.x, y) - p.z) / air.z
			return o
		var high := p.y - _below(land, p)
		# Never less than a sliver, or the wedge would have to end in the open:
		# where the land carries the road it lies inside the rock.
		var width := maxf(lip - float(wall.call(floor_y - 0.5)), 0.1)
		var deep := clampf(width * (1.5 + jag * 0.5), 0.6, maxf(high - CLEAR, 0.6))
		# [how far in from the lip as a share of the width, how deep as a share]
		var profile := [[0.0, 0.0], [-0.02, 0.08], [0.09, 0.11 + fine * 0.05], [0.14, 0.3], [0.3, 0.34 + jag * 0.1],
			[0.36, 0.57], [0.55 + fine * 0.1, 0.62], [0.63, 0.82 + jag * 0.1], [0.9, 0.9], [1.0, 1.0]]
		var points := PackedVector3Array()
		var uvs := PackedVector2Array()
		for k in profile.size():
			var y := floor_y - deep * float(profile[k][1])
			var o := lip - width * float(profile[k][0])
			if k == profile.size() - 1:
				# Its foot is inside the wall as it stands down there.
				o = minf(float(wall.call(y)), lip - width) - 1.2
			var q := p + air * o
			points.append(Vector3(q.x, y, q.z))
			uvs.append(Vector2(s, y - floor_y + deep))
		var back := p + air * (lip - width - 1.5)
		tops.append([Vector3(back.x, floor_y, back.z), points[0]])
		rocks.append([points, uvs, 0.6 + 0.4 * Land.hash2(floori(s / 5.0), 163)])
		s += WEDGE_STEP

	var v := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	for i in tops.size() - 1:
		var n := v.size()
		v.append_array([tops[i][0], tops[i + 1][0], tops[i + 1][1], tops[i][1]])
		col.append_array([FLOOR, FLOOR, FLOOR, FLOOR])
		idx.append_array([n, n + 1, n + 2, n, n + 2, n + 3])
	var nor := PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	var floor_piece := [v, nor, col, idx]

	v = PackedVector3Array()
	col = PackedColorArray()
	idx = PackedInt32Array()
	var uv := PackedVector2Array()
	for i in rocks.size() - 1:
		var a: Array = rocks[i]
		var b: Array = rocks[i + 1]
		for k in (a[0] as PackedVector3Array).size() - 1:
			# Thin beds at the lip, the wall's one massive rock below.
			var colour := Color(Wall.BEDS if k < 3 else Wall.MASSIVE, 0.3, 0.0, a[2])
			var n := v.size()
			v.append_array([a[0][k], b[0][k], b[0][k + 1], a[0][k + 1]])
			uv.append_array([a[1][k], b[1][k], b[1][k + 1], a[1][k + 1]])
			col.append_array([colour, colour, colour, colour])
			idx.append_array([n, n + 1, n + 2, n, n + 2, n + 3])
	# The two ends are closed (they stand inside the wall all the same).
	for e: int in [0, rocks.size() - 1]:
		var points: PackedVector3Array = rocks[e][0]
		var n := v.size()
		v.append(tops[e][0])
		uv.append(rocks[e][1][0])
		col.append(Color(Wall.MASSIVE, 0.3, 0.0, 0.8))
		for k in points.size():
			v.append(points[k])
			uv.append(rocks[e][1][k])
			col.append(Color(Wall.MASSIVE, 0.3, 0.0, 0.8))
		for k in points.size() - 1:
			idx.append_array([n, n + 1 + k, n + 2 + k])
	nor = PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	return [floor_piece, [v, nor, col, idx, uv]]


## Where the wall of the land's line at `x` first comes down to height `y`.
static func _face_z(land: Land, x: float, y: float) -> float:
	var before := Vector4(-1e4, 1e4, 0, 0)
	for part: PackedVector4Array in land.line(x):
		for q in part:
			if q.y <= y:
				return lerpf(before.x, q.x, clampf((before.y - y) / maxf(before.y - q.y, 0.001), 0.0, 1.0))
			before = q
	return before.x


## The height of the highest road that passes under `p` within a shelf's width,
## far below where there is none.
static func _below(land: Land, p: Vector3) -> float:
	var best := -1e4
	var s := float(land.geo.climb_s[0])
	while s < float(land.geo.climb_s[1]):
		var q := land.route.point(s)
		if q.y < p.y - 6.0 and Vector2(q.x - p.x, q.z - p.z).length() < Land.SHELF_IN + 4.0:
			best = maxf(best, q.y)
		s += 2.0
	return best


## The cliffs beside the river road, on whichever side the ground stands higher, and
## the fins standing in their side canyons.
static func _walls(land: Land, from: float, to: float, spots: Array) -> Array:
	var out: Array = []
	var rng := RandomNumberGenerator.new()
	rng.seed = 97
	var frame := func(s: float) -> Array:
		return [land.route.point(s), land.route.right(s)]
	var natural := func(p: Vector3, way: Vector3, o: float) -> float:
		return _natural(land, p.x + way.x * o, p.z + way.z * o)
	var reach_at := func(s: float, side: float) -> float:
		var turn := land.route.right(s - 6.0).signed_angle_to(land.route.right(s + 6.0), Vector3.UP)
		if absf(turn) > 0.02 and signf(turn) == -side:
			return clampf(0.8 * 12.0 / absf(turn), 6.5, FAR)
		return FAR + Wall.set_back(s, side)
	for side: float in [-1.0, 1.0]:
		var rise := func(s: float) -> float:
			var p := land.route.point(s)
			var way := land.route.right(s) * side
			# Rock that rises only well out is no wall beside the road.
			var high := maxf(maxf(natural.call(p, way, 13.0), natural.call(p, way, 22.0)),
					minf(natural.call(p, way, 32.0), natural.call(p, way, 42.0)))
			high -= p.y - 0.3
			# On a ridge a fin of rock stands over the road on the rim's side.
			if way.z < 0.0 and _ridge(land, s):
				high = maxf(high, maxf(Land.noise1(s / 37.0, 131) - 0.34, 0.0) * 24.0)
			return high
		for run: Array in Wall.runs(from, to, rise):
			if run.size() >= 3:
				out.append_array(Wall.pieces(run, side, frame, natural, reach_at, rng, spots))
	# A blade of rock left standing in some of the side canyons.
	var blades := [PackedVector3Array(), PackedColorArray(), PackedInt32Array(), PackedVector2Array()]
	for m: Array in [Wall.MOUTHS[1], Wall.MOUTHS[2], Wall.MOUTHS[3]]:
		var s := lerpf(float(m[0]), float(m[1]), 0.62)
		var p := land.route.point(s)
		var high: float = maxf(natural.call(p, land.route.right(s) * float(m[2]), 22.0), natural.call(p, land.route.right(s) * float(m[2]), 32.0))
		if high - p.y < 8.0:
			continue
		var at := p + land.route.right(s) * float(m[2]) * 12.0 + Vector3(0, -0.3, 0)
		var made := Wall.fin(at, land.route.forward(s).rotated(Vector3.UP, 0.5), 9.0, minf((high - p.y) * 0.75, 24.0), 2.6)
		var first: int = blades[0].size()
		blades[0].append_array(made[0])
		blades[1].append_array(made[2])
		for i: int in made[1]:
			blades[2].append(first + i)
		for q: Vector3 in made[0]:
			blades[3].append(Vector2(q.x + q.z, q.y - p.y))
	if not blades[0].is_empty():
		var nor := PackedVector3Array()
		nor.resize(blades[0].size())
		nor.fill(Vector3.UP)
		out.append([blades[0], nor, blades[1], blades[2], blades[3]])
	return out


## The rock over the road where it leaves the bench (BROW): the same cliff, with
## nothing behind it, so its back falls straight into the gorge.
static func _brow(land: Land, spots: Array) -> Array:
	var from := float(land.geo.river_s[0])
	var rng := RandomNumberGenerator.new()
	rng.seed = 89
	var run: Array = []
	var s := from + float(BROW[0])
	while s <= from + float(BROW[1]):
		run.append([s, 3.5 + Land.noise1(s / 17.0, 133) * 4.0])
		s += Wall.GRID
	var frame := func(at: float) -> Array:
		return [land.route.point(at), land.route.right(at)]
	var natural := func(p: Vector3, way: Vector3, o: float) -> float:
		return _natural(land, p.x + way.x * o, p.z + way.z * o)
	# Its back comes down close behind its face: a blade, not a hill.
	var reach_at := func(_s: float, _side: float) -> float:
		return BLADE
	return Wall.pieces(run, -1.0, frame, natural, reach_at, rng, spots)


## The faces the land cuts for the road's legs on the drop and the climb are
## flat at hand: the same cliff stands against them.
static func _facings(land: Land, from: float, to: float, spots: Array) -> Array:
	var out: Array = []
	var rng := RandomNumberGenerator.new()
	rng.seed = int(from)
	var frame := func(s: float) -> Array:
		return [land.route.point(s), land.route.right(s)]
	var natural := func(p: Vector3, way: Vector3, o: float) -> float:
		return land.height(p.x + way.x * o, p.z + way.z * o)
	var reach_at := func(_s: float, _side: float) -> float:
		return Land.SHELF_IN - 0.1
	for side: float in [-1.0, 1.0]:
		var rise := func(s: float) -> float:
			var p := land.route.point(s)
			var way := land.route.right(s) * side
			# Only towards the wall, north.
			if way.z > -0.25:
				return 0.0
			var high := -1e3
			for o: float in [10.0, 13.0, 17.0]:
				high = maxf(high, natural.call(p, way, o))
			return minf(high - (p.y - 0.3), 17.0)
		for run: Array in Wall.runs(from, to, rise):
			if run.size() >= 6:
				out.append_array(Wall.pieces(run, side, frame, natural, reach_at, rng, spots, 0.6))
	return out


## A ridge: the ground lies well below on both sides, well clear of the water.
static func _ridge(land: Land, s: float) -> bool:
	var p := land.route.point(s)
	if p.y <= -262.0:
		return false
	for side: float in [-1.0, 1.0]:
		for o: float in [13.0, 22.0]:
			var q := p + land.route.right(s) * side * o
			if _natural(land, q.x, q.z) >= p.y - 4.0:
				return false
	return true


## The ground before the road was cut.
static func _natural(land: Land, x: float, z: float) -> float:
	if z > land.edge_z(x) + 3.0:
		return land.gorge._natural(x, z)
	return land.height(x, z)


## One side of one cross-section, from the track outwards.
static func _face(land: Land, p: Vector3, out: Vector3, s: float, side: float, reach: float,
		rng: RandomNumberGenerator, blocks: Array,
		ridge: bool, brow: bool) -> Array:
	var natural := func(o: float) -> float:
		return _natural(land, p.x + out.x * o, p.z + out.z * o)
	var seed_ := 90 + int(side)
	var jag := Land.noise1(s / 13.0, seed_) - 0.5
	var fine := Land.noise1(s / 5.0, seed_ + 7) - 0.5
	var floor_y := p.y - 0.3
	# How high the ground stands a little way off.
	var rise: float = maxf(maxf(natural.call(13.0), natural.call(22.0)), maxf(natural.call(32.0), natural.call(42.0) if side < 0.0 else -1e3)) - floor_y
	var far: float = natural.call(reach)
	var offsets := PackedFloat32Array([0.0])
	var heights := PackedFloat32Array([floor_y])
	var colours := PackedColorArray()
	var add := func(o: float, y: float, colour: Color) -> void:
		offsets.append(maxf(minf(o, reach), offsets[-1] + 0.02))
		heights.append(y)
		colours.append(colour)
	var from := float(land.geo.river_s[0])
	if rise > 2.5 or (brow and side < 0.0 and s >= from + float(BROW[0])):
		# The floor to the foot; the cliff over it is wall.gd's.
		var foot := 4.35 + (Land.noise1(s / 13.0, 140 + int(side)) - 0.5) * 0.6
		add.call(foot, floor_y, FLOOR)
		for t in 11:
			add.call(foot + 0.02 * (t + 1), floor_y - 0.6, ROCK)
	elif brow and minf(natural.call(9.0), natural.call(16.0)) < floor_y - 6.0:
		# Off the bench, on the gorge's side: the verge, a broken edge and the
		# drop itself, in tiers close under the road, so that the body of rock
		# stays narrow and the gorge beside it open.
		var edge := 3.5 + jag * 1.0 + fine * 0.8
		var down := clampf(floor_y - minf(natural.call(9.0), natural.call(16.0)), 6.0, 110.0)
		add.call(edge, floor_y - 0.05, FLOOR)
		add.call(edge + 0.2, floor_y - 0.5, CUT)
		var at := 0
		for e: Array in [[0.5, 0.04], [1.3, 0.06], [1.6, 0.22], [2.3, 0.24], [2.6, 0.45], [3.6, 0.47], [3.9, 0.72], [5.0, 0.75], [5.4, 1.0]]:
			var wander := (Land.noise1(s / 9.0, seed_ + at * 3 + 11) - 0.5) * 1.6
			add.call(edge + float(e[0]) + wander, floor_y - 0.5 - down * float(e[1]), ROCK)
			at += 1
		add.call(reach, minf(far, floor_y - down) - 3.0, ROCK)
	elif ridge:
		# Both sides fall away: a rib of rock, narrow and steep, not a bank of
		# fill; on the side of the rim it stands over the road in places.
		var edge := 4.1 + jag * 2.0 + fine * 2.0
		if rng.randf() < 0.35:
			var r := rng.randf_range(0.3, 0.9) * (1.0 if rng.randf() < 0.85 else 2.0)
			var near_ := maxf(edge - r * 0.4, 1.7 + r * 1.7)
			blocks.append(Landmarks.tower(Vector2(p.x + out.x * near_, p.z + out.z * near_), [[floor_y + r, r * 0.6],
				[floor_y + r * 0.6, r], [floor_y - 1.2, r * 1.2]], 6, blocks.size(), 0.55, r * 0.15))
		var down := clampf(floor_y - minf(natural.call(9.0), natural.call(16.0)), 1.5, 70.0)
		add.call(edge, floor_y - 0.05, FLOOR)
		add.call(edge + 0.3, floor_y - 0.1, CUT)
		add.call(edge + 1.3 + fine, floor_y - 0.15, ROCK)
		add.call(edge + 1.7, floor_y - 0.2, ROCK)
		add.call(edge + 3.2 + jag * 2.0, floor_y - minf(down, 0.6), ROCK)
		for e: Array in [[3.7, 0.3], [5.4, 0.34], [5.9, 0.68], [7.8, 0.73], [8.4, 1.0]]:
			var wander := (Land.noise1(s / 8.0, seed_ + int(float(e[0]) * 10.0)) - 0.5) * 2.4
			add.call(edge + float(e[0]) + wander, floor_y - down * float(e[1]), ROCK)
		add.call(edge + 11.0 + down * 0.15, floor_y - down - 2.0, TALUS)
		add.call(reach, minf(far, floor_y - down) - 3.0, ROCK)
	else:
		var edge := 4.0 + jag * 1.6 + fine * 1.2
		add.call(edge, floor_y - 0.05, FLOOR)
		var drop := clampf(floor_y - float(natural.call(10.0)), 1.0, 16.0)
		add.call(edge + 0.25, floor_y - minf(drop, 2.2 + fine), ROCK)
		add.call(edge + 1.6 + fine * 2.0, floor_y - minf(drop, 2.8), ROCK)
		add.call(edge + 2.1 + drop * 0.12, floor_y - drop, ROCK)
		# By the water the shelf goes under the shore at once: the sand and the
		# waterline are the ground's.
		var shore := floor_y < -262.0
		var dive := 4.0 if shore else 0.0
		add.call(maxf(edge + 4.0 + drop, 14.0), minf(floor_y - drop - 1.0, natural.call(14.0)) - dive, TALUS)
		add.call(maxf(edge + 8.0 + drop, 22.0), minf(floor_y - drop - 1.5, natural.call(22.0)) - dive, ROCK)
		for t in 5:
			add.call(offsets[-1] + 0.02, heights[-1], ROCK)
		add.call(reach, minf(far, floor_y) - 1.0 - dive, ROCK)
		if rng.randf() < 0.22 and drop > 2.0:
			var r := rng.randf_range(0.35, 1.1)
			var off := maxf(edge - r * 0.3, 1.7 + r * 1.7)
			var at := Vector2(p.x + out.x * off, p.z + out.z * off)
			blocks.append(Landmarks.tower(at, [[floor_y + r * 0.8, r * 0.7], [floor_y + r * 0.5, r], [floor_y - 0.8, r * 1.1]],
				5, blocks.size(), 0.45, r * 0.1))
	var points := PackedVector3Array()
	for k in offsets.size():
		points.append(Vector3(p.x + out.x * offsets[k], heights[k], p.z + out.z * offsets[k]))
	return [points, colours]
