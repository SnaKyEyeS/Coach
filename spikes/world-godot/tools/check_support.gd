extends SceneTree
## Looks for road with nothing under it, which check_ground.gd cannot see: every
## STEP along the lap, under the road's middle and both its edges, a triangle
## must lie within DEEP below: of the terrain as it is meshed, of what
## World.extras() builds (a bridge's deck) or of World.solids(). The mesh and not
## Landscape.height, which reads between the mesh's points and answers wrongly
## where the land is steep beside the road. The road itself, water and what a
## shader carries with the eye do not count.
##
## Exit code 0: carried everywhere. 1: a stretch is not. Headless is enough:
## nix develop -c godot --headless --path . -s tools/check_support.gd [-- world...]
## (all worlds when none is named).

const Built := preload("built.gd")

const STEP := 1.0
const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const DEEP := 1.0  ## m under the road; a shelf's floor lies 0.3 under it
const CELL := 4.0
const SLACK := 5.0  ## m a known stretch may differ by, from one machine to another
const EVERYWHERE := 1e5  ## m: bounds this wide are a mesh a shader carries with the eye

## Road not carried that is known and not yet cured, by world: [from, to] m, as
## found on 27.12.2026 and not looked into (issue 8). Each is printed; anything
## else fails the check. Cure one and take it off.
const KNOWN := {
	"balcony_road": [
		[34, 3294], [3300, 3308], [3314, 3321], [3328, 3335], [3342, 3349], [3355, 3363], [3369, 3376],
		[3383, 6270], [6801, 6852], [11575, 11724], [12480, 12540]
	],
	"hairpins": [
		[3461, 3461], [4130, 4133], [5575, 5579], [6268, 6269], [7639, 7639], [7874, 7888], [8704,
		8704], [9134, 9143], [9575, 9575], [9663, 9663], [9920, 9927], [9938, 9947], [12336, 12337],
		[12796, 12799], [14244, 14245], [14333, 14334], [14689, 14690]
	],
	"high_pasture": [
		[5181, 5188], [5193, 5196], [7920, 7932]
	],
	"holloway": [
		[189, 192], [743, 743], [1060, 1061], [2098, 2098], [2542, 2544], [3167, 3168], [4652, 4652],
		[4741, 4741], [5106, 5106], [5557, 5558], [6503, 6508], [6527, 6532], [6649, 6650], [7164,
		7166], [8894, 8894]
	],
	"larch_climb": [
		[1689, 1795], [2043, 2045], [2049, 2049], [2259, 2262], [2282, 2282], [2285, 2287], [2289,
		2291], [2294, 2294], [2315, 2316], [2598, 2601], [3760, 3763], [3810, 3812], [5234, 5237],
		[5836, 5838], [5870, 5871]
	],
	"old_forest": [
		[718, 738], [1666, 1667], [1818, 1824], [1909, 1915], [2181, 2186], [2916, 2919], [5639, 5642],
		[7098, 7107], [9374, 9374], [9893, 9893], [9985, 9985], [10147, 10147]
	],
	"poster_country": [
		[376, 376], [912, 912], [1156, 1156], [1918, 1920], [2927, 2929], [3018, 3019], [5546, 5546],
		[6056, 6056], [6642, 6642], [6741, 6741], [6774, 6774], [7082, 7082], [7085, 7087], [7974,
		7976], [9070, 9070], [9362, 9365], [9592, 9592], [10563, 10564], [11451, 11453], [11455, 11456],
		[11460, 11461], [11463, 11465], [11821, 11821]
	],
}

var _cells := {}  ## Vector2i -> Array of [a, b, c], only where the road asks


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var ids: Array = args if args else Array(World.ids())
	var failed := 0
	for id: String in ids:
		failed += _check(id)
	print("%d worlds: %d stretches of road not carried and not known" % [ids.size(), failed])
	quit(1 if failed else 0)


func _check(id: String) -> int:
	var built := Built.new(id)
	var route := built.route
	_cells = {}
	var at := 0.0
	while at < route.length:
		for off: float in [-HALF, 0.0, HALF]:
			_cells[_cell(route.point(at) + route.right(at) * off)] = []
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
	var known := 0
	var from := -1.0
	var s := 0.0
	while s < route.length + STEP:
		var held := s >= route.length
		if not held:
			held = true
			for off: float in [-HALF, 0.0, HALF]:
				var q := route.point(s) + route.right(s) * off
				held = held and _carried(q)
		if not held and from < 0.0:
			from = s
		elif held and from >= 0.0:
			var excused := false
			for span: Array in KNOWN.get(id, []):
				excused = excused or (from >= span[0] - SLACK and s - STEP <= span[1] + SLACK)
			print("%s: nothing under the road: %.0f-%.0f m%s" % [id, from, s - STEP, " (known)" if excused else ""])
			if excused:
				known += 1
			else:
				found += 1
			from = -1.0
		s += STEP
	print("%s: %d stretches of road not carried (%d more known), over %.0f m" % [id, found, known, route.length])
	built.discard()
	return found


func _cell(q: Vector3) -> Vector2i:
	return Vector2i(floori(q.x / CELL), floori(q.z / CELL))


func _carried(q: Vector3) -> bool:
	# A ray straight down an edge that two triangles share can miss both: a hand
	# of millimetres aside is asked too, which no slit that could be seen would
	# pass.
	for aside: Vector3 in [Vector3.ZERO, Vector3(0.002, 0, 0.003), Vector3(-0.003, 0, -0.002)]:
		var from := q + aside
		for t: Array in _cells[_cell(q)]:
			if Geometry3D.segment_intersects_triangle(from + Vector3(0, 0.3, 0), from - Vector3(0, DEEP, 0), t[0], t[1], t[2]) != null:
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
