extends RefCounted
## Looks for road with nothing under it, which check_ground.gd cannot see: every
## STEP along the lap, a triangle must lie within DEEP below both its edges, of
## the terrain as it is meshed, of what World.extras() builds (a bridge's deck, a
## wall) or of World.solids(). The mesh and not Landscape.height, which reads
## between the mesh's points and answers wrongly where the land is steep beside
## the road. The road itself, water and what a shader carries with the eye do not
## count.
##   With both edges carried, the middle is carried too where
##   - a triangle lies within BED below it: the worlds lay the ground 0.9 m under
##     the road between the two strips that close its sides, and its chords dip
##     further on a slope; or
##   - walls stand on both sides: level rays from under the middle, at the depths
##     SEEN, hit something within ASIDE to the left and to the right. Such a road
##     is a solid thing from wherever it is looked at, hollow or not (a road cut
##     into a mountainside).
## Not seen by this: a hollow no deeper than BED, or one that walls close off.
## crossings() asks of a world's torrents that they cross where the route says.
## Run by tools/check_worlds.gd.

const Built := preload("built.gd")

const STEP := 1.0
const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const DEEP := 1.0  ## m under an edge; a shelf's floor lies 0.3 under it
const BED := 1.5  ## m under the middle
const CROSSING := 0.2  ## m a torrent's line may miss the road at its "at"
const SEEN: Array[float] = [0.5, 1.5]  ## m under the road
const ASIDE := 20.0  ## m to a wall; a chapel's terrace is 15 wide
const CELL := 4.0
## A ray along an edge that two triangles share can miss both: a hand of
## millimetres aside is asked too, which no slit that could be seen would pass.
const ASKED: Array[Vector3] = [Vector3.ZERO, Vector3(0.002, 0, 0.003), Vector3(-0.003, 0, -0.002)]
const EVERYWHERE := 1e5  ## m: bounds this wide are a mesh a shader carries with the eye

var _cells := {}  ## Vector2i -> Array of [a, b, c], only where the road asks


## The number of stretches of road not carried.
func check(built: Built, id: String) -> int:
	var route := built.route
	_cells = {}
	var at := 0.0
	while at < route.length:
		for off: float in [-HALF, 0.0, HALF]:
			_cells[_cell(route.point(at) + route.right(at) * off)] = []
		for k in range(-int(ASIDE / 2.0), int(ASIDE / 2.0) + 1):
			_cells[_cell(route.point(at) + route.right(at) * k * 2.0)] = []
		at += STEP
	for e: Array in built.meshes():
		var mi: MeshInstance3D = e[0]
		var bounds: Variant = mi.mesh.get("custom_aabb")
		var material := mi.material_override as ShaderMaterial
		var shader := material.shader.resource_path.get_file().get_basename() if material and material.shader else ""
		if mi.has_meta("road") or shader in ["water", "fall"] or (bounds is AABB and (bounds as AABB).size.x >= EVERYWHERE):
			continue
		for surface: Array in Built.surfaces(mi.mesh):
			_add(e[1] * (surface[0] as PackedVector3Array), surface[1])
	if built.world.has_method("solids"):
		_gather(built.world.call("solids", built.land))
	var found := 0
	var from := -1.0
	var s := 0.0
	while s < route.length + STEP:
		var held := s >= route.length or _held(route, s)
		if not held and from < 0.0:
			from = s
		elif held and from >= 0.0:
			print("%s: nothing under the road: %.0f-%.0f m" % [id, from, s - STEP])
			found += 1
			from = -1.0
		s += STEP
	print("%s: %d stretches of road not carried, over %.0f m" % [id, found, route.length])
	return found


## The number of torrents whose "at" in the route file, where the world lays its
## bridge, is not where their line crosses the road.
func crossings(route: Route, id: String) -> int:
	var found := 0
	for torrent: Dictionary in route.data.get("torrents", []):
		var p := route.point(torrent.at)
		var q := Vector2(p.x, p.z)
		var off := INF
		for i in torrent.line.size() - 1:
			var a := Vector2(torrent.line[i][0], torrent.line[i][1])
			var b := Vector2(torrent.line[i + 1][0], torrent.line[i + 1][1])
			off = minf(off, q.distance_to(Geometry2D.get_closest_point_to_segment(q, a, b)))
		if off > CROSSING:
			found += 1
			print("%s: the torrent said to cross at %.1f m is %.1f m from the road there" % [id, torrent.at, off])
	return found


func _held(route: Route, s: float) -> bool:
	var middle := route.point(s)
	var right := route.right(s)
	for off: float in [-HALF, HALF]:
		if not _carried(middle + right * off, DEEP):
			return false
	return _carried(middle, BED) or _walled(middle, right)


func _walled(middle: Vector3, right: Vector3) -> bool:
	for depth: float in SEEN:
		var from := middle - Vector3(0, depth, 0)
		for side: float in [-1.0, 1.0]:
			var met := false
			for aside: Vector3 in ASKED:
				met = met or _met(from + aside, from + aside + right * side * ASIDE)
			if not met:
				return false
	return true


## Whether the segment passes through a triangle, asked cell by cell along it.
func _met(from: Vector3, to: Vector3) -> bool:
	var steps := int(from.distance_to(to) / 2.0) + 1
	var last := Vector2i(1 << 30, 0)
	for i in steps + 1:
		var key := _cell(from.lerp(to, float(i) / steps))
		if key == last:
			continue
		last = key
		for t: Array in _cells.get(key, []):
			if Geometry3D.segment_intersects_triangle(from, to, t[0], t[1], t[2]) != null:
				return true
	return false


func _cell(q: Vector3) -> Vector2i:
	return Vector2i(floori(q.x / CELL), floori(q.z / CELL))


func _carried(q: Vector3, deep: float) -> bool:
	for aside: Vector3 in ASKED:
		var from := q + aside
		for t: Array in _cells[_cell(q)]:
			if Geometry3D.segment_intersects_triangle(from + Vector3(0, 0.3, 0), from - Vector3(0, deep, 0), t[0], t[1], t[2]) != null:
				return true
	return false


func _add(v: PackedVector3Array, idx: PackedInt32Array) -> void:
	for i in range(0, idx.size() - 2, 3):
		var t := [v[idx[i]], v[idx[i + 1]], v[idx[i + 2]]]
		var lo: Vector3 = t[0].min(t[1]).min(t[2])
		var hi: Vector3 = t[0].max(t[1]).max(t[2])
		if (hi.x - lo.x) / CELL * (hi.z - lo.z) / CELL > _cells.size():
			for key: Vector2i in _cells:
				if key.x >= floori(lo.x / CELL) and key.x <= floori(hi.x / CELL) and key.y >= floori(lo.z / CELL) and key.y <= floori(hi.z / CELL):
					_cells[key].append(t)
			continue
		for cz in range(floori(lo.z / CELL), floori(hi.z / CELL) + 1):
			for cx in range(floori(lo.x / CELL), floori(hi.x / CELL) + 1):
				var key := Vector2i(cx, cz)
				if _cells.has(key):
					_cells[key].append(t)


## Every [vertices, normals, colours, indices, ...] in `from`, however deep.
func _gather(from: Variant) -> void:
	if not from is Array:
		return
	if from.size() >= 4 and from[0] is PackedVector3Array and from[3] is PackedInt32Array:
		_add(from[0], from[3])
		return
	for e: Variant in from:
		_gather(e)
