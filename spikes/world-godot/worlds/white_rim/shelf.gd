extends RefCounted
## The river road as a shelf cut in the rock: the track and a narrow verge,
## a ledged face over it on the side the ground stands higher, a broken edge
## and a drop on the other. It follows the road exactly; the gorge's grid lies
## well under it (gorge.gd `ground`), so no cell has to be fine.

const Land := preload("land.gd")
const Landmarks := preload("landmarks.gd")
const Terrain := preload("terrain.gd")

const STEP := 4.0  ## m between cross-sections
const PIECE := 60  ## sections per mesh, for culling
const FAR := 36.0  ## m from the road's middle where it meets the gorge's ground
## One face of the shelf: [COLOR.r, COLOR.g, COLOR.b] of each strip.
const FLOOR := Color(1.0, 1.0, 0.0)
const CUT := Color(0.0, 0.3, 0.75)
const ROCK := Color(0.0, 0.3, 0.0)
const TALUS := Color(0.0, 0.0, 0.3)


static func build(root: Node3D, land: Land, mat: Material) -> void:
	for piece: Array in pieces(land):
		Landmarks._instance(root, Terrain._mesh(piece[0], piece[1], piece[2], PackedVector2Array(), piece[3]), mat, "shelf")


## The shelf's triangles, [vertices, normals, colours, indices] per piece; the
## fallen blocks are the last. tools/check_ground.gd reads them too.
static func pieces(land: Land) -> Array:
	var out: Array = []
	var from := float(land.geo.river_s[0])
	var to := float(land.geo.river_s[1])
	var rng := RandomNumberGenerator.new()
	rng.seed = 83
	var blocks: Array = []
	var rows: Array = []  # per section: per side: [points, colours]
	var s := from + 40.0
	while s <= to - 40.0:
		var p := land.route.point(s)
		var right := land.route.right(s)
		# On the inner side of a bend the faces must not cross each other.
		var turn := land.route.right(s - 6.0).signed_angle_to(land.route.right(s + 6.0), Vector3.UP)
		var row: Array = []
		# A ridge: the ground lies well below on both sides, well clear of
		# the water.
		var ridge := p.y > -262.0
		for side: float in [-1.0, 1.0]:
			for o: float in [13.0, 22.0]:
				var q := p + right * side * o
				ridge = ridge and _natural(land, q.x, q.z) < p.y - 4.0
		for side: float in [-1.0, 1.0]:
			var reach := FAR
			if absf(turn) > 0.02 and signf(turn) == -side:
				reach = clampf(0.8 * 12.0 / absf(turn), 6.0, FAR)
			row.append(_face(land, p, right * side, s, side, reach, rng, blocks, ridge))
		# Rock breaks through: a knob standing on the edge now and then.
		if ridge and rng.randf() < 0.09:
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			var at := p + right * side * rng.randf_range(5.0, 7.0)
			var r := rng.randf_range(1.0, 2.4)
			var top := p.y + rng.randf_range(0.8, 4.5)
			blocks.append(Landmarks.tower(Vector2(at.x, at.z), [[top, r * 0.55], [top - 0.5, r], [top - 2.0, r * 0.8],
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
	return out


## The ground before the road was cut.
static func _natural(land: Land, x: float, z: float) -> float:
	if z > land.edge_z(x) + 3.0:
		return land.gorge._natural(x, z)
	return land.height(x, z)


## One side of one cross-section, from the track outwards.
static func _face(land: Land, p: Vector3, out: Vector3, s: float, side: float, reach: float,
		rng: RandomNumberGenerator, blocks: Array,
		ridge: bool) -> Array:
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
	if rise > 2.5:
		var h := minf(rise, 70.0)
		var foot := 4.3 + jag * 0.8 + fine * 0.5
		add.call(foot, floor_y, FLOOR)
		# Cliff, ledge, cliff: a tier every twelve metres or so.
		var tiers := clampi(roundi(h / 12.0), 2, 5)
		var o := foot
		var up := 0.0
		for t in tiers:
			var next := h * (t + 1.0) / tiers
			if t < tiers - 1:
				next *= 1.0 + (Land.noise1(s / 17.0 + t * 3.1, seed_ + 11 + t) - 0.5) * 0.5
			# Buttresses and bays: the face is in and out along the road.
			o += 0.4 + (next - up) * 0.09 + maxf(Land.noise1(s / 9.0 + t * 13.7, seed_ + 41) - 0.4, 0.0) * 3.0
			add.call(o, floor_y + next, CUT if t == 0 else ROCK)
			o += 1.0 + Land.noise1(s / 7.0 + t * 5.7, seed_ + 23 + t) * 3.2
			add.call(o, floor_y + next + 0.3, ROCK)
			up = next
		# Every section has the same points.
		for t in 5 - tiers:
			add.call(o + 0.02, floor_y + up + 0.3, ROCK)
			add.call(o + 0.04, floor_y + up + 0.3, ROCK)
		add.call(reach, far - 0.5, ROCK)
		if rng.randf() < 0.45:
			var r := rng.randf_range(0.3, 0.8) * (1.0 if rng.randf() < 0.85 else 2.0)
			var near_ := maxf(foot - r * 0.4, 1.7 + r * 1.7)
			var at := Vector2(p.x + out.x * near_, p.z + out.z * near_)
			blocks.append(Landmarks.tower(at, [[floor_y + r * 1.1, r * 0.6], [floor_y + r * 0.6, r], [floor_y - 0.4, r * 1.2]],
				5, blocks.size(), 0.5, r * 0.2))
	elif ridge:
		# Both sides fall away: a rib of rock, narrow and steep, not a bank of
		# fill; on the side of the rim it stands over the road in places.
		var edge := 4.1 + jag * 2.0 + fine * 2.0
		var up := 0.0
		if rng.randf() < 0.35:
			var r := rng.randf_range(0.3, 0.9) * (1.0 if rng.randf() < 0.85 else 2.0)
			var near_ := maxf(edge - r * 0.4, 1.7 + r * 1.7)
			blocks.append(Landmarks.tower(Vector2(p.x + out.x * near_, p.z + out.z * near_), [[floor_y + r, r * 0.6],
				[floor_y + r * 0.6, r], [floor_y - 1.2, r * 1.2]], 6, blocks.size(), 0.55, r * 0.15))
		if out.z < 0.0:
			up = maxf(Land.noise1(s / 37.0, 131) - 0.36, 0.0) * 17.0 * (0.8 + Land.noise1(s / 6.0, 133) * 0.4)
		var down := clampf(floor_y - minf(natural.call(9.0), natural.call(16.0)), 1.5, 70.0)
		add.call(edge, floor_y - 0.05, FLOOR)
		# Over the road first (flat where there is no rib), then down.
		add.call(edge + 0.3 + up * 0.05, floor_y + up * 0.62, CUT)
		add.call(edge + 1.3 + fine, floor_y + up * 0.66, ROCK)
		add.call(edge + 1.7 + up * 0.08, floor_y + up, ROCK)
		add.call(edge + 3.2 + jag * 2.0, floor_y + up * 0.85 - minf(down, 0.6), ROCK)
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
