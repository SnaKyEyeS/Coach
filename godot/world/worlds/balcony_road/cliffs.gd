extends RefCounted
## The road's own rock: the faces cut above it, the cliffs below it, the tunnel,
## the half gallery and the waterfall. All in big flat facets whose tones come
## from their directions.
##
## A "profile" is one column of a face across the road: points [d, y], metres
## out from the centre line and above the road.

const Poster := preload("../../kits/poster/kit.gd")
const STEP := 7.0
const CHUNK := 16  ## columns per mesh
## Where the cliff's first face starts, from the centre line: well under the
## road, for its columns are STEP apart and the chord between two of them strays
## from a bending road. Starting at the road's edge left slits there.
const UNDER_ROAD := 1.0

const ROCK := ["#c4856a", "#bd7f66", "#c98f6c", "#ab7160", "#c08468"]
const ROCK_LOW := ["#9c6459", "#8f5a57", "#a56b5c"]
const ROCK_PALE := "#dda878"
const WET := ["#76505c", "#6b4856", "#825860"]
const GRASS := ["#557a4a", "#678a4f", "#47694a", "#789553"]
const DARK := "#4a3346"
## The beds from the foot up: warm mid, a few pale, a few in mauve shadow.
## The beds from the foot up: [top, tone]. Thick ones in the rock's warm mid
## tone, thin ones between them pale or in mauve shadow.
const BEDS := [[1.9, "#b4745f"], [2.3, "#dfa876"], [4.4, "#c4856a"], [4.75, "#9c6062"],
	[6.6, "#c98f6c"], [7.0, "#e3b07e"], [8.0, "#b4745f"], [8.5, "#8f565a"], [9.4, "#c4856a"], [9.85, "#dfa876"],
	[11.8, "#bd7f66"], [12.3, "#9c6062"], [14.6, "#c98f6c"], [15.1, "#e3b07e"], [17.8, "#b4745f"],
	[18.5, "#9c6062"], [21.5, "#c4856a"], [22.2, "#dfa876"], [26.0, "#bd7f66"], [99.0, "#b4745f"]]
const DROP_BEDS := [[2.4, "#bd7f66"], [3.2, "#9c6062"], [6.4, "#c4856a"], [7.4, "#dfa876"], [11.0, "#b4745f"],
	[12.4, "#8f565a"], [17.0, "#c98f6c"], [18.6, "#9c6062"], [25.0, "#bd7f66"], [27.0, "#dfa876"], [70.0, "#a86c5e"]]
const ROCKY := 2.0  ## Poster.face code: beds and joints drawn near the eye
const CRACK := "#5c384c"
const CRACK_SOFT := "#8a5458"

var land
var route: Route
var mat: Material
var water_mat: Material
var _rng := RandomNumberGenerator.new()

## Per side (0 left, 1 right): the columns' profiles, for planting on them.
var walls: Array = [[], []]
var blocks: Array = []  ## per side, see _cut_blocks
var skirts: Array = [[], []]
## Every mesh build() made, as [surfaces, is water]: what the cache keeps, and
## what build() makes them from again.
var stash: Array = []
var _replaying := false


func _init(p_land, p_mat: Material, p_water: Material) -> void:
	land = p_land
	route = p_land.route
	mat = p_mat
	water_mat = p_water


## Where the profile point [d, y] of the column at `s` is in the world.
func point(s: float, side: float, p: Vector2) -> Vector3:
	return route.point(s) + route.right(s) * side * p.x + Vector3(0, p.y, 0)


## Metres between columns, the same for the builder and for who plants on them.
func columns() -> int:
	return int(route.length / STEP) + 1


func column_s(i: int) -> float:
	return minf(i * STEP, route.length - 1.0)


## How far out a face may go on this side before a bend folds it over itself.
func _room(s: float, side: float) -> float:
	var a := route.forward(s - 14.0, 8.0)
	var b := route.forward(s + 14.0, 8.0)
	var turn := a.signed_angle_to(b, Vector3.UP)  # positive to the left
	var inner := -1.0 if turn > 0.0 else 1.0
	if side != inner or absf(turn) < 0.05:
		return 40.0
	return maxf(28.0 / absf(turn) * 0.85, 3.5)


func compute() -> void:
	_cut_blocks()
	_rng.seed = 5
	for i in columns():
		var s := column_s(i)
		for k in 2:
			var side := -1.0 if k == 0 else 1.0
			var room := minf(_room(s, side), maxf(land._column(land.reach[k], s), 3.0))
			walls[k].append(_wall_profile(s, side, room))
			skirts[k].append(_skirt_profile(s, side, room))


## The rock is split by upright cracks into blocks, each standing a little
## further out or back than its neighbours. [from, to, depth at from, depth at
## to, height factor, shift of the strata's tones]
func _cut_blocks() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 41
	for k in 2:
		var list: Array = []
		var s := 0.0
		var lean := 0.0
		while s < route.length:
			var to := minf(s + rng.randf_range(4.5, 14.0), route.length)
			var depth := rng.randf_range(0.0, 1.7)
			var rise := rng.randf_range(0.86, 1.12)
			if rng.randf() < 0.1:
				rise *= 1.25  # a buttress
			# [.., 6: lean of the near joint, 7: of the far one (metres along per
			# metre up), 8, 9: how far the head is broken off at each end,
			# 10: the stratum where a block is missing, or -9]
			var next := rng.randf_range(-0.32, 0.32)
			list.append([s, to, depth, depth + rng.randf_range(-0.7, 0.7), rise, rng.randi() % 3 * int(rng.randf() < 0.5),
				lean, next, rng.randf_range(0.0, 1.8) * float(rng.randf() < 0.6), rng.randf_range(0.0, 1.8) * float(rng.randf() < 0.6),
				rng.randi_range(0, 5) if rng.randf() < 0.22 else -9])
			lean = next
			s = to
		blocks.append(list)


func _block_at(s: float, side: float) -> Array:
	var list: Array = blocks[0 if side < 0.0 else 1]
	var lo := 0
	var hi := list.size() - 1
	while lo < hi:
		var m := (lo + hi + 1) / 2
		if list[m][0] <= s:
			lo = m
		else:
			hi = m - 1
	return list[lo]


## Height of the foot of stratum `k`: beds that rise and dip by a few degrees
## along the road, never crossing one another.
func bed(s: float, k: int) -> float:
	if k <= 0:
		return -0.35
	var dip := 1.3 * sin(s * 0.071) + 0.5 * sin(s * 0.163 + 1.0)
	return maxf(BEDS[mini(k - 1, BEDS.size() - 1)][0] + dip + 0.22 * sin(s * 0.047 + k * 2.1), -0.3 + 0.12 * k)


## The kind of special face at `s`: 0 ordinary, 1 behind the gallery, 2 the
## waterfall's recess.
func _special(s: float, side: float) -> int:
	if side == land.open_side(s):
		return 0
	if land.in_mark("waterfall", s):
		return 2
	return 1 if land.in_mark("gallery", s, 4.0) else 0


func _crest(s: float, side: float, block: Array) -> float:
	var h: float = land.wall_at(s, side)
	match _special(s, side):
		1: return maxf(h, 17.0) * block[4]
		2: return 30.0
	if h > 3.0:
		h *= (0.76 + 0.26 * sin(s * 0.021) + 0.12 * sin(s * 0.057 + 1.0)) * block[4]
	return maxf(h, 0.3)


## Metres from the centre line to the face of stratum `k`. Every few strata the
## face steps back, leaving a ledge.
func _depth(s: float, side: float, block: Array, k: int, y: float) -> float:
	var out: float = 2.65 + land.terrace(s, side)
	if _special(s, side) == 2:
		return out + 2.0 + 0.12 * maxf(y, 0.0)
	var steps := (0.7 if k >= 3 else 0.0) + (1.0 if k >= 8 else 0.0) + (1.2 if k >= 12 else 0.0) + (1.2 if k >= 16 else 0.0)
	var along := clampf((s - block[0]) / maxf(block[1] - block[0], 0.1), 0.0, 1.0)
	var bulge: float = lerpf(block[2], block[3], along) * smoothstep(1.0, 6.0, land.wall_at(s, side))
	return out + bulge + 0.12 * maxf(y, 0.0) + steps


func _wall_profile(s: float, side: float, room: float) -> PackedVector2Array:
	var block := _block_at(s, side)
	var h := _crest(s, side, block)
	var y2 := minf(bed(s, 3), h * 0.45)
	var y5 := minf(bed(s, 8), h * 0.75)
	var top := 0
	while bed(s, top + 1) < h:
		top += 1
	var cap := _depth(s, side, block, top, h) + 2.6
	var back := maxf(cap + 1.0, 30.0 + land.terrace(s, side))
	var at := point(s, side, Vector2(minf(back, room), 0.0))
	var back_y: float = land.height(at.x, at.z) - at.y - 0.8
	# Where the land behind lies lower than the road, there is nothing to reach
	# back to: a strip laid out to it would hide the drop.
	if back_y < -3.0:
		back = cap + 0.5
		back_y = -3.0
	var profile := PackedVector2Array([Vector2(_depth(s, side, block, 0, 0.0), -0.35),
		Vector2(_depth(s, side, block, 2, y2), y2 - 0.02), Vector2(_depth(s, side, block, 3, y2), y2),
		Vector2(_depth(s, side, block, 7, y5), y5 - 0.02), Vector2(_depth(s, side, block, 8, y5), y5),
		Vector2(_depth(s, side, block, top, h), h), Vector2(cap, h * 0.96 + 0.3), Vector2(back, back_y)])
	for n in profile.size():
		profile[n].x = minf(profile[n].x, maxf(room - (profile.size() - 1 - n) * 0.15, 1.9))
	return profile


func _skirt_profile(s: float, side: float, room: float) -> PackedVector2Array:
	var d := maxf(land.drop_at(s, side), 3.5)
	var ter: float = land.terrace(s, side)
	var r := _rng
	# Varying over tens of metres: a depth of its own for every column would
	# cut the foot of the cliff into teeth.
	d *= 1.0 + 0.13 * sin(s * 0.083 + side) + 0.07 * sin(s * 0.21)
	r.randf()
	var verge := 2.55 + ter + r.randf_range(-0.2, 0.3)
	var profile := PackedVector2Array([
		Vector2(UNDER_ROAD, -0.09), Vector2(verge, -0.12), Vector2(verge + 0.55, -0.7),
		Vector2(verge + 0.7 + d * r.randf_range(0.08, 0.2), -d * r.randf_range(0.4, 0.62)),
		Vector2(verge + 1.2 + d * r.randf_range(0.22, 0.42), -d - 2.0)])
	var g: float = land.graded(s)
	var flat := [Vector2(UNDER_ROAD, -0.09), Vector2(2.55, -0.14), Vector2(3.3, -0.35), Vector2(4.6, -0.7), Vector2(6.5, -1.4)]
	for n in profile.size():
		profile[n] = profile[n].lerp(flat[n], g)
		profile[n].x = minf(profile[n].x, maxf(room, 2.2) + n * 0.15)
	return profile


func build(parent: Node3D) -> void:
	if not stash.is_empty():
		_replaying = true
		for e: Array in stash:
			var kept := MeshKit.new()
			kept._surfaces = e[0]
			_add(parent, kept, water_mat if e[1] else null)
		return
	_rng.seed = 17
	var n := columns()
	var start := 0
	while start < n - 1:
		var kit := MeshKit.new()
		for i in range(start, mini(start + CHUNK, n - 1)):
			var s0 := column_s(i)
			var s1 := column_s(i + 1)
			for k in 2:
				var side := -1.0 if k == 0 else 1.0
				if not land.over_water(route.point(s0)):
					_skirt_strip(kit, s0, s1, side, skirts[k][i], skirts[k][i + 1])
		_add(parent, kit)
		start += CHUNK
	for k in 2:
		var side := -1.0 if k == 0 else 1.0
		var list: Array = blocks[k]
		var i := 0
		while i < list.size():
			var kit := MeshKit.new()
			for j in range(i, mini(i + CHUNK, list.size())):
				_block(kit, side, list[j])
			_add(parent, kit)
			i += CHUNK
	_tunnel(parent)
	_gallery(parent)
	_waterfall(parent)


func _add(parent: Node3D, kit: MeshKit, material: Material = null) -> void:
	if kit._surfaces.is_empty():
		return
	if not _replaying:
		stash.append([kit._surfaces, material == water_mat and material != null])
	var mi := MeshInstance3D.new()
	mi.mesh = kit.build(func(_m: String) -> Material: return mat if material == null else material)
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


func _pick(list: Array) -> Color:
	return Color(list[_rng.randi() % list.size()])


## One quad of a face, as two facets that may differ in colour, seen from
## `hint`.
func _facets(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, d: Vector3, hint: Vector3, col: Color, odd: Color) -> void:
	if _rng.randf() < 0.5:
		Poster.face(kit, a, b, c, hint, col)
		Poster.face(kit, a, c, d, hint, odd)
	else:
		Poster.face(kit, a, b, d, hint, col)
		Poster.face(kit, b, c, d, hint, odd)


## One block of the wall: its strata as flat bands of two or three tones, a
## dark line under each bed, the ledges' tops in grass, the dark crack at its
## far end and its own side faces, so that the cracks read as depth.
func _block(kit: MeshKit, side: float, block: Array) -> void:
	var from: float = block[0]
	var to: float = block[1]
	var mid := (from + to) * 0.5
	var view: bool = side == land.open_side(mid)
	if land.in_mark("tunnel", mid) and not view:
		return
	var crest := _crest(mid, side, block)
	# A low side that looks out has no face: the verge and the cliff below
	# (the skirt) are all there is.
	if view and crest < 1.6 or crest < 0.6:
		return
	var towards := -route.right(mid) * side
	var special := _special(mid, side)
	var gap := 0.0 if special == 2 else 0.22
	var room := func(s: float, d: float) -> float:
		return minf(d, maxf(minf(_room(s, side), land._column(land.reach[0 if side < 0.0 else 1], s)) - 1.0, 2.2))
	var pieces := maxi(int(ceil((to - from) / 3.4)), 1)
	var count := 1
	while bed(mid, count) < crest - 0.6:
		count += 1
	var rock := crest > 1.6
	for k in count:
		# Some blocks stand in a tone of their own, a shade darker.
		var tone := Color(BEDS[mini(k, BEDS.size() - 1)][1])
		if int(block[5]) == 1:
			tone = tone.lerp(Color("#8f565a"), 0.35)
		elif int(block[5]) == 2:
			tone = tone.lerp(Color("#e3b07e"), 0.3)
		if special == 2:
			tone = _pick(WET)
		elif not rock:
			tone = Color(GRASS[1])
		var niche: bool = rock and k >= int(block[10]) and k < int(block[10]) + 2 and k < count - 1
		if niche:
			tone = tone.lerp(Color(CRACK), 0.4)
		for i in pieces:
			var s0 := lerpf(from + gap, to - gap, float(i) / pieces)
			var s1 := lerpf(from + gap, to - gap, float(i + 1) / pieces)
			var y0 := [bed(s0, k), bed(s1, k)]
			var y1 := [minf(bed(s0, k + 1), crest) if k < count - 1 else crest,
				minf(bed(s1, k + 1), crest) if k < count - 1 else crest]
			# A broken head: corners knocked off the top of the block.
			if k == count - 1 and rock:
				if i == 0:
					y1[0] = maxf(y1[0] - block[8], y0[0] + 0.1)
				if i == pieces - 1:
					y1[1] = maxf(y1[1] - block[9], y0[1] + 0.1)
			var in0 := 1.5 if niche and pieces > 1 and i == 0 else 0.0
			var in1 := 1.5 if niche and i == 0 else 0.0
			if niche and pieces == 1:
				in0 = 1.2
				in1 = 1.2
			elif niche and i == 0:
				in0 = 1.3
			var d0: float = room.call(s0, _depth(s0, side, block, k, y0[0]) + in0)
			var d1: float = room.call(s1, _depth(s1, side, block, k, y0[1]) + in1)
			# The joints at the block's ends lean; inside it the pieces are upright.
			var l0: float = block[6] if i == 0 else 0.0
			var l1: float = block[7] if i == pieces - 1 else 0.0
			var a := point(s0 + l0 * y0[0], side, Vector2(d0 + 0.12, y0[0]))
			var b := point(s1 + l1 * y0[1], side, Vector2(d1 + 0.12, y0[1]))
			var c := point(s1 + l1 * y1[1], side, Vector2(d1, y1[1]))
			var d := point(s0 + l0 * y1[0], side, Vector2(d0, y1[0]))
			Poster.panel(kit, a, b, c, d, towards, tone, ROCKY if rock else 0.0)
			# The line of the bed below: a narrow undercut in shadow.
			if k > 0 and rock and k % 2 == 1:
				Poster.panel(kit, point(s0, side, Vector2(d0 + 0.08, y0[0])), point(s1, side, Vector2(d1 + 0.08, y0[1])),
					point(s1, side, Vector2(d1 + 0.07, y0[1] + 0.17)), point(s0, side, Vector2(d0 + 0.07, y0[0] + 0.17)),
					towards, Color(CRACK_SOFT))
			# The top: on to the next stratum, or the crest's lip.
			var up0: float = room.call(s0, _depth(s0, side, block, k + 1, y1[0]) if k < count - 1 else d0 + 2.6)
			var up1: float = room.call(s1, _depth(s1, side, block, k + 1, y1[1]) if k < count - 1 else d1 + 2.6)
			var ledge := up0 - d0 > 0.6
			var lip := 0.0 if k < count - 1 else -0.04 * crest + 0.3
			Poster.panel(kit, d, c, point(s1 + l1 * y1[1], side, Vector2(up1 + (0.12 if k < count - 1 else 0.0), y1[1] + lip)),
				point(s0 + l0 * y1[0], side, Vector2(up0 + (0.12 if k < count - 1 else 0.0), y1[0] + lip)),
				Vector3.UP * 3.0 + towards,
				Color(GRASS[1]) if ledge or k == count - 1 else tone)
		# The block's two sides, seen along the road.
		for e: Array in [[from + gap, -1.0, block[6]], [to - gap, 1.0, block[7]]]:
			var s: float = e[0]
			var y0 := bed(s, k)
			var y1 := minf(bed(s, k + 1), crest) if k < count - 1 else crest
			var d0: float = room.call(s, _depth(s, side, block, k, y0))
			var back: float = room.call(s, d0 + 2.4)
			if k == count - 1 and rock:
				y1 = maxf(y1 - (block[8] if e[1] < 0.0 else block[9]), y0 + 0.1)
			var at0: float = s + e[2] * y0
			var at1: float = s + e[2] * y1
			Poster.panel(kit, point(at0, side, Vector2(d0, y0)), point(at0, side, Vector2(back, y0)),
				point(at1, side, Vector2(back, y1)), point(at1, side, Vector2(d0, y1)), route.forward(s) * e[1],
				tone.lerp(Color(CRACK), 0.55) if rock else tone, ROCKY if rock else 0.0)
	if rock and special != 2:
		_fractures(kit, side, block, crest, towards, room)
	# The crest's back slope, down to the land.
	var k2 := 0 if side < 0.0 else 1
	for i in pieces:
		var s0 := lerpf(from, to, float(i) / pieces)
		var s1 := lerpf(from, to, float(i + 1) / pieces)
		var pts: Array[Vector3] = []
		for s: float in [s0, s1]:
			var p: PackedVector2Array = walls[k2][clampi(int(round(s / STEP)), 0, walls[k2].size() - 1)]
			var d: float = room.call(s, _depth(s, side, block, count - 1, crest) + 2.6)
			pts.append(point(s, side, Vector2(d, crest * 0.96 + 0.3)))
			# On the view side nothing may reach out and hide the drop.
			pts.append(point(s, side, Vector2(d + 1.2, -3.0) if view else Vector2(maxf(p[7].x, d + 0.5), p[7].y)))
		Poster.panel(kit, pts[0], pts[2], pts[3], pts[1], Vector3.UP * 3.0 + towards, Color(GRASS[0]))
	# The crack at the far end: a dark slot between this block and the next.
	if rock and special != 2:
		var next := _block_at(minf(to + 0.1, route.length - 0.1), side)
		var h := minf(crest, _crest(minf(to + 1.0, route.length - 1.0), side, next))
		var d: float = room.call(to, maxf(_depth(to, side, block, 0, 0.0), _depth(to, side, next, 0, 0.0)) + 0.55)
		var lean := 0.12 * h
		var top: float = to + block[7] * h
		Poster.panel(kit, point(to - gap - 0.05, side, Vector2(d, -0.35)), point(to + gap + 0.05, side, Vector2(d, -0.35)),
			point(top + gap + 0.05, side, Vector2(room.call(to, d + lean + 1.0), h)),
			point(top - gap - 0.05, side, Vector2(room.call(to, d + lean + 1.0), h)), towards, Color(CRACK))


func _skirt_strip(kit: MeshKit, s0: float, s1: float, side: float, p0: PackedVector2Array, p1: PackedVector2Array) -> void:
	var out := route.right((s0 + s1) * 0.5) * side
	var broad := hash(int(s0 / 30.0) * 13 + int(side))
	var tone := Color(ROCK_LOW[broad % ROCK_LOW.size()]) if broad % 3 == 0 else Color(ROCK[broad % ROCK.size()])
	_rng.randf()
	var grassy: bool = land.graded(s0) > 0.5
	for n in p0.size() - 1:
		var col := tone
		var odd := tone
		if land.in_mark("tunnel", (s0 + s1) * 0.5, 1.0) and n < 2:
			col = Color("#6a5262")
			odd = col
		elif n == 0:
			col = Color(GRASS[1])
			odd = col
		elif n == 1:
			col = Color(GRASS[2])
			odd = col
		elif grassy and (n == 2 or land.graded(s0) > 0.5):
			col = Color(GRASS[1] if land.graded(s0) > 0.5 else GRASS[0])
			odd = col.darkened(0.08)
		elif _rng.randf() < 0.2:
			odd = Color(ROCK_PALE) if _rng.randf() < 0.2 else _pick(ROCK)
		if n >= 2 and land.graded(s0) <= 0.5 and minf(p0[4].y, p1[4].y) < -4.0:
			break
		_facets(kit, point(s0, side, p0[n]), point(s1, side, p1[n]), point(s1, side, p1[n + 1]), point(s0, side, p0[n + 1]),
			out + Vector3.UP * (4.0 if n == 0 else 0.5), col, odd)
	if land.graded(s0) > 0.5 or minf(p0[4].y, p1[4].y) >= -4.0:
		return
	# The drop is bedded like the face above: level bands of rock at the same
	# depths below the road all along, each with a lit ledge.
	var top := 0.7
	for k in DROP_BEDS.size():
		var low: float = DROP_BEDS[k][0]
		var a := Vector2(_drop_x(p0, top), maxf(-top, p0[4].y))
		var b := Vector2(_drop_x(p1, top), maxf(-top, p1[4].y))
		var c := Vector2(_drop_x(p1, low) + 0.3, maxf(-low, p1[4].y))
		var d := Vector2(_drop_x(p0, low) + 0.3, maxf(-low, p0[4].y))
		if a.y - d.y < 0.05 and b.y - c.y < 0.05:
			break
		Poster.panel(kit, point(s0, side, a), point(s1, side, b), point(s1, side, c), point(s0, side, d),
			out + Vector3.UP * 0.5, Color(DROP_BEDS[k][1]))
		Poster.panel(kit, point(s0, side, d), point(s1, side, c), point(s1, side, c - Vector2(0.3, 0)),
			point(s0, side, d - Vector2(0.3, 0)), Vector3.UP, Color(ROCK_PALE) if k % 2 == 0 else Color(ROCK[0]))
		top = low
	_scree(kit, s0, s1, side, p0[4], p1[4])


## The drop ends on a fan of broken stone lying down to the valley side.
func _scree(kit: MeshKit, s0: float, s1: float, side: float, a: Vector2, b: Vector2) -> void:
	var feet: Array[Vector3] = []
	for e: Array in [[s0, a], [s1, b]]:
		var p: Vector2 = e[1]
		var s: float = e[0]
		var from := point(s, side, p)
		var high: float = from.y - land.height(from.x, from.z)
		var reach := clampf(high * 0.9, 3.0, 26.0) * (1.0 + 0.3 * sin(s * 0.093) + 0.15 * sin(s * 0.31))
		var at := point(s, side, Vector2(minf(p.x + reach, maxf(_room(s, side), p.x + 1.0)), 0.0))
		at.y = minf(land.height(at.x, at.z) - 1.0, from.y - 1.0)
		feet.append(at)
	var top0 := point(s0, side, a)
	var top1 := point(s1, side, b)
	var out := route.right((s0 + s1) * 0.5) * side + Vector3.UP
	var tone := Color("#b98d7c") if sin(s0 * 0.057) + sin(s0 * 0.017) > 0.3 else Color("#a87c72")
	Poster.panel(kit, top0, top1, feet[1], feet[0], out, tone)


## How far out the drop's face stands `depth` metres under the road.
func _drop_x(p: PackedVector2Array, depth: float) -> float:
	var y := clampf(-depth, p[4].y, p[2].y)
	for n in [2, 3]:
		if y >= p[n + 1].y:
			return lerpf(p[n].x, p[n + 1].x, (p[n].y - y) / maxf(p[n].y - p[n + 1].y, 0.01))
	return p[4].x


## Upright fracture lines: slivers of shadow running up a few beds, leaning a
## little, with a pale edge on one side.
func _fractures(kit: MeshKit, side: float, block: Array, crest: float, towards: Vector3, room: Callable) -> void:
	var s: float = block[0] + _rng.randf_range(1.0, 3.0)
	while s < block[1] - 0.8:
		var k := _rng.randi_range(0, 9)
		var run := _rng.randi_range(2, 5)
		var lean := _rng.randf_range(-0.5, 0.5)
		var wide := _rng.randf_range(0.14, 0.34)
		var at := s
		for j in run:
			var y0 := bed(at, k + j)
			var y1 := minf(bed(at, k + j + 1), crest)
			if y0 >= crest - 0.3:
				break
			var w0 := wide * (1.0 - float(j) / run)
			var w1 := wide * (1.0 - float(j + 1) / run)
			var d: float = room.call(at, _depth(at, side, block, k + j, y0)) - 0.05
			var next := at + lean * (y1 - y0) * 0.4
			Poster.panel(kit, point(at - w0, side, Vector2(d + 0.1, y0)), point(at + w0, side, Vector2(d + 0.1, y0)),
				point(next + w1, side, Vector2(d, y1)), point(next - w1, side, Vector2(d, y1)), towards, Color(CRACK))
			Poster.panel(kit, point(at + w0, side, Vector2(d + 0.09, y0)), point(at + w0 * 1.9, side, Vector2(d + 0.09, y0)),
				point(next + w1 * 1.9, side, Vector2(d - 0.01, y1)), point(next + w1, side, Vector2(d - 0.01, y1)), towards,
				Color(ROCK_PALE))
			at = next
		s += _rng.randf_range(2.5, 7.0)


## The tunnel: through a buttress of the mountain, rough rock on the hill side
## and, every other bay, an arched window on the valley that throws its light
## across the road.
func _tunnel(parent: Node3D) -> void:
	var t0: float = land.marks.tunnel[0]
	var t1: float = land.marks.tunnel[1]
	var side: float = land.open_side((t0 + t1) * 0.5)
	# [metres to the view side, height]
	var inner := [Vector2(-3.0, -0.3), Vector2(-3.15, 2.5), Vector2(-2.3, 4.2), Vector2(0.0, 5.0),
		Vector2(2.3, 4.2), Vector2(3.15, 2.5), Vector2(3.0, -0.3)]
	var outer := [Vector2(-22.0, 2.0), Vector2(-15.0, 15.0), Vector2(-7.0, 18.0), Vector2(-1.0, 15.0),
		Vector2(3.6, 11.0), Vector2(5.2, 5.0), Vector2(6.5, -14.0)]
	var count := int((t1 - t0) / 6.5)
	var rings: Array = []
	var rough: Array = []
	_rng.seed = 23
	for i in count + 1:
		var ring: Array = []
		var swell := 1.0 if i > 0 and i < count else 0.8
		for o: Vector2 in outer:
			ring.append(o * Vector2(1.0, swell) + Vector2(_rng.randf_range(-1.0, 1.0), _rng.randf_range(-2.0, 2.5) if o.y > 0.0 else 0.0))
		rings.append(ring)
		var hewn: Array = []
		for n in inner.size():
			# The hill side and the roof are broken rock; the windows' side is dressed.
			var jag := Vector2(_rng.randf_range(-0.45, 0.15), _rng.randf_range(-0.2, 0.45)) if n < 4 else Vector2.ZERO
			hewn.append(inner[n] + (jag if i > 0 and i < count and n > 0 else Vector2.ZERO))
		rough.append(hewn)
	var kit := MeshKit.new()
	var pale := Color("#ead9b4")
	for i in count:
		var s0 := lerpf(t0, t1, float(i) / count)
		var s1 := lerpf(t0, t1, float(i + 1) / count)
		var centre := route.point((s0 + s1) * 0.5) + Vector3(0, 2.2, 0)
		var tone := _pick(ROCK)
		var window := i % 2 == 1 and i < count - 1
		for n in inner.size() - 1:
			var a := point(s0, side, rough[i][n])
			var b := point(s1, side, rough[i + 1][n])
			var c := point(s1, side, rough[i + 1][n + 1])
			var d := point(s0, side, rough[i][n + 1])
			if not (window and n >= 4):
				var dark := Color(DARK).lightened(0.06 + 0.1 * _rng.randf())
				var odd := Color("#6a4a5c") if _rng.randf() < 0.45 else dark
				_facets(kit, a, b, c, d, centre - (a + c) * 0.5, dark, odd)
				a = point(s0, side, rings[i][n])
				b = point(s1, side, rings[i + 1][n])
				c = point(s1, side, rings[i + 1][n + 1])
				d = point(s0, side, rings[i][n + 1])
				var shell := Color(ROCK_PALE) if _rng.randf() < 0.12 else tone
				_facets(kit, a, b, c, d, (a + c) * 0.5 - centre, tone, shell)
		if window:
			var out := route.right((s0 + s1) * 0.5) * side
			# Section of the window: inside face and outside face, sill and head.
			var in_low := Vector2(3.1, 0.9)
			var in_high := Vector2(3.15, 3.7)
			var out_low := Vector2(4.6, 0.8)
			var out_high := Vector2(4.4, 4.3)
			var q := func(s: float, v: Vector2) -> Vector3: return point(s, side, v)
			# Wall above and below the opening, inside and out.
			Poster.panel(kit, q.call(s0, inner[4]), q.call(s1, inner[4]), q.call(s1, in_high), q.call(s0, in_high), -out, Color("#7a5668"))
			Poster.panel(kit, q.call(s0, in_low), q.call(s1, in_low), q.call(s1, inner[6]), q.call(s0, inner[6]), -out, Color("#7a5668"))
			Poster.panel(kit, q.call(s0, rings[i][4]), q.call(s1, rings[i + 1][4]), q.call(s1, out_high), q.call(s0, out_high), out, tone)
			Poster.panel(kit, q.call(s0, out_low), q.call(s1, out_low), q.call(s1, rings[i + 1][6]), q.call(s0, rings[i][6]), out, tone)
			# Head and sill through the thickness, lit by the day.
			Poster.panel(kit, q.call(s0, in_high), q.call(s1, in_high), q.call(s1, out_high), q.call(s0, out_high), Vector3.DOWN, Color("#c9957c"))
			Poster.panel(kit, q.call(s0, in_low), q.call(s1, in_low), q.call(s1, out_low), q.call(s0, out_low), Vector3.UP, pale)
			# The jambs, and the corners that make the head an arch.
			for e: Array in [[s0, s0 + 1.5, 1.0], [s1, s1 - 1.5, -1.0]]:
				var f: Vector3 = route.forward(e[0]) * e[2]
				Poster.panel(kit, q.call(e[0], in_low), q.call(e[0], out_low), q.call(e[0], out_high), q.call(e[0], in_high), f, pale)
				for v: Array in [[in_high, -out], [out_high, out]]:
					Poster.face(kit, q.call(e[0], v[0]), q.call(e[1], v[0]), q.call(e[0], v[0] - Vector2(0, 1.3)), v[1], Color("#8a6474"))
			# The light it throws, slanting across the road.
			var lay := func(s: float, d: float) -> Vector3: return point(s, side, Vector2(d, 0.035))
			Poster.panel(kit, lay.call(s0 + 0.9, 1.7), lay.call(s1 - 0.9, 1.7), lay.call(s1 + 1.3, -1.7), lay.call(s0 + 2.1, -1.7),
				Vector3.UP, Color("#c9a59a"))
		# Lamps in the roof.
		elif i % 2 == 0:
			var lamp := point((s0 + s1) * 0.5, side, Vector2(0, 4.75))
			var f := route.forward(s0)
			var r := route.right(s0)
			Poster.panel(kit, lamp - r * 0.3 - f * 0.5, lamp + r * 0.3 - f * 0.5, lamp + r * 0.3 + f * 0.5,
				lamp - r * 0.3 + f * 0.5, Vector3.DOWN, Color("#ffd98a"))
	for e: Array in [[t0, rings[0], -1.0], [t1, rings[count], 1.0]]:
		var s: float = e[0]
		var hint: Vector3 = route.forward(s) * e[2]
		for n in inner.size() - 1:
			var tone := _pick(ROCK)
			_facets(kit, point(s, side, inner[n]), point(s, side, inner[n + 1]),
				point(s, side, e[1][n + 1]), point(s, side, e[1][n]), hint, tone, _pick(ROCK_LOW) if _rng.randf() < 0.3 else tone)
		# A pale stone ring around the mouth.
		for n in inner.size() - 1:
			var grow := Vector2(1.16, 1.12)
			var back := hint * 0.25
			Poster.panel(kit, point(s, side, inner[n]) + back, point(s, side, inner[n + 1]) + back,
				point(s, side, inner[n + 1] * grow) + back, point(s, side, inner[n] * grow) + back, hint,
				pale if n % 2 == 0 else Color("#dcc8a2"))
	_add(parent, kit)


## A roof of rock over the road, open to the view on stone pillars.
func _gallery(parent: Node3D) -> void:
	var t0: float = land.marks.gallery[0]
	var t1: float = land.marks.gallery[1]
	var side: float = land.open_side((t0 + t1) * 0.5)
	var count := int((t1 - t0) / 7.0)
	var kit := MeshKit.new()
	_rng.seed = 29
	for i in count:
		var s0 := lerpf(t0, t1, float(i) / count)
		var s1 := lerpf(t0, t1, float(i + 1) / count)
		# The slab's section, from the wall out and back over the top.
		var section := [Vector2(-6.0, 4.6), Vector2(3.75, 4.3), Vector2(3.95, 5.3), Vector2(2.0, 6.3), Vector2(-6.0, 8.0)]
		var tone := _pick(ROCK)
		for n in section.size() - 1:
			var col := Color(DARK).lightened(0.14 if i % 2 == 0 else 0.22) if n == 0 else Color("#ead9b4") if n == 1 else tone
			var hint := Vector3.DOWN if n == 0 else Vector3.UP + route.right(s0) * side * (2.0 if n == 1 else 0.3)
			_facets(kit, point(s0, side, section[n]), point(s1, side, section[n]),
				point(s1, side, section[n + 1]), point(s0, side, section[n + 1]), hint, col, col)
		# A rib of darker rock across the roof at every pillar.
		var f := route.forward(s0)
		var rib := Color("#3b2a40")
		Poster.panel(kit, point(s0, side, Vector2(-6.0, 4.35)) - f * 0.45, point(s0, side, Vector2(3.75, 4.05)) - f * 0.45,
			point(s0, side, Vector2(3.75, 4.05)) + f * 0.45, point(s0, side, Vector2(-6.0, 4.35)) + f * 0.45, Vector3.DOWN, rib)
		for e: float in [-0.45, 0.45]:
			Poster.panel(kit, point(s0, side, Vector2(-6.0, 4.35)) + f * e, point(s0, side, Vector2(3.75, 4.05)) + f * e,
				point(s0, side, Vector2(3.75, 4.35)) + f * e, point(s0, side, Vector2(-6.0, 4.65)) + f * e, f * signf(e), rib)
		var pillar := point(s0, side, Vector2(3.5, 2.0))
		kit.box(Poster.S, pillar, Vector3(0.32, 4.7, 0.36), Color("#e6d3ac"), Basis.looking_at(f, Vector3.UP))
		# An arch from pillar to pillar, and a low parapet between them.
		var stone := Color("#d9c39a")
		var sm := (s0 + s1) * 0.5
		for e: Array in [[s0, s0 + 1.9, s0], [s1, s1 - 1.9, s1]]:
			Poster.face(kit, point(e[0], side, Vector2(3.5, 4.35)), point(e[1], side, Vector2(3.5, 4.35)),
				point(e[2], side, Vector2(3.5, 2.9)), -route.right(sm) * side, stone)
		Poster.panel(kit, point(s0, side, Vector2(3.3, -0.1)), point(s1, side, Vector2(3.3, -0.1)),
			point(s1, side, Vector2(3.3, 0.62)), point(s0, side, Vector2(3.3, 0.62)), -route.right(sm) * side, stone)
	for e: Array in [[t0, -1.0], [t1, 1.0]]:
		var s: float = e[0]
		var hint: Vector3 = route.forward(s) * e[1]
		_facets(kit, point(s, side, Vector2(-6.0, 4.6)), point(s, side, Vector2(3.75, 4.3)),
			point(s, side, Vector2(3.95, 5.3)), point(s, side, Vector2(-6.0, 8.0)), hint, _pick(ROCK), _pick(ROCK))
		var pillar := point(s, side, Vector2(3.3, 2.0))
		kit.box(Poster.S, pillar, Vector3(0.6, 4.7, 0.6), Color("#e6d3ac"), Basis.looking_at(route.forward(s), Vector3.UP))
	_add(parent, kit)


## Water down the recess, under the road and on down the cliff.
func _waterfall(parent: Node3D) -> void:
	var span: Array = land.marks.waterfall
	var s: float = (span[0] + span[1]) * 0.5
	var view: float = land.open_side(s)
	var i := int(round(s / STEP))
	var wall: PackedVector2Array = walls[0 if view > 0.0 else 1][i]
	var skirt: PackedVector2Array = skirts[0 if view < 0.0 else 1][i]
	var top := wall[5].y
	# Three leaps, each ledge throwing its own foam.
	_ribbon(parent, s, -view, [Vector2(9.6, top + 1.5), Vector2(7.6, top * 0.72), Vector2(7.2, top * 0.68),
		Vector2(5.6, top * 0.4), Vector2(5.2, top * 0.36), Vector2(3.2, 0.2)], 5.0, 11.0)
	for side_f: float in [-1.0, 1.0]:
		_ribbon(parent, s + side_f * 8.5, -view, [Vector2(8.8, top * 0.55), Vector2(5.0, top * 0.3), Vector2(3.4, 0.2)], 1.2, 2.6)
	# The pool under it, and the water coming out below the road.
	_ribbon(parent, s, -view, [Vector2(4.4, 0.14), Vector2(1.9, 0.08)], 9.0, 7.0)
	_ribbon(parent, s, view, [Vector2(skirt[2].x + 0.3, skirt[2].y), Vector2(skirt[3].x + 0.9, skirt[3].y),
		Vector2(skirt[4].x + 1.0, skirt[4].y)], 2.8, 5.0)
	var kit := MeshKit.new()
	var f := route.forward(s)
	# Spray where it lands.
	for e: Array in [[3.3, 0.1, 26, 1.7], [5.4, top * 0.37, 8, 1.2], [7.4, top * 0.69, 6, 1.0]]:
		for k in int(e[2]):
			var at := point(s + _rng.randf_range(-1.0, 1.0) * (8.0 if e[1] < 1.0 else 4.0), -view, Vector2(e[0] + _rng.randf_range(-0.3, 0.5), e[1]))
			Poster.puff(kit, at, _rng.randf_range(0.4, 1.0) * e[3], Color("#cfe6e0"), Color("#f4efdd"), _rng, 0.3)
	for k in range(-5, 6):
		var at := point(s + k * 1.7, view, Vector2(2.15, 0.32))
		kit.box(Poster.S, at, Vector3(0.45, 0.75, 1.55), Color("#e6d3ac") if k % 2 == 0 else Color("#d8c29a"),
			Basis.looking_at(f, Vector3.UP))
	_add(parent, kit)


## A strip of water through the profile points, `w0` half wide at the top.
func _ribbon(parent: Node3D, s: float, side: float, profile: Array, w0: float, w1: float) -> void:
	var kit := MeshKit.new()
	var f := route.forward(s)
	var along := 0.0
	var n := profile.size()
	for k in n - 1:
		var a := point(s, side, profile[k])
		var b := point(s, side, profile[k + 1])
		var wa := lerpf(w0, w1, float(k) / (n - 1))
		var wb := lerpf(w0, w1, float(k + 1) / (n - 1))
		var next := along + a.distance_to(b)
		var i := kit.vertex("w", a - f * wa, Vector3.UP, Color.WHITE, Vector2(-1, along))
		kit.vertex("w", a + f * wa, Vector3.UP, Color.WHITE, Vector2(1, along))
		kit.vertex("w", b + f * wb, Vector3.UP, Color.WHITE, Vector2(1, next))
		kit.vertex("w", b - f * wb, Vector3.UP, Color.WHITE, Vector2(-1, next))
		kit.index("w", i, i + 1, i + 2)
		kit.index("w", i, i + 2, i + 3)
		along = next
	_add(parent, kit, water_mat)
