class_name Route
extends RefCounted
## The road: a centre line resampled every STEP metres, with its surface and
## the scenery beside it. Built from the route file alone.

const STEP := 2.0

var pos := PackedVector3Array()  ## centre line, y = elevation
var length := 0.0
var data: Dictionary

var _cells := {}
const _CELL := 24.0


static func load_file(path: String) -> Route:
	var r := Route.new()
	r.data = JSON.parse_string(FileAccess.get_file_as_string(path))
	r._build(r.data["points"])
	return r


func _build(points: Array) -> void:
	var dense := PackedVector3Array()
	var n := points.size()
	for i in n - 1:
		var p0: Array = points[maxi(i - 1, 0)]
		var p1: Array = points[i]
		var p2: Array = points[i + 1]
		var p3: Array = points[mini(i + 2, n - 1)]
		for k in 80:
			var t := k / 80.0
			dense.append(Vector3(
				cubic_interpolate(p1[0], p2[0], p0[0], p3[0], t),
				lerpf(p1[2], p2[2], t),
				cubic_interpolate(p1[1], p2[1], p0[1], p3[1], t)))
	# Even spacing along the horizontal arc.
	var carried := 0.0
	pos.append(dense[0])
	for i in range(1, dense.size()):
		var a := dense[i - 1]
		var b := dense[i]
		var seg := Vector2(b.x - a.x, b.z - a.z).length()
		while carried + seg >= STEP:
			var t := (STEP - carried) / seg
			a = a.lerp(b, t)
			pos.append(a)
			seg -= STEP - carried
			carried = 0.0
		carried += seg
	# Smooth the gradient changes (about 40 m).
	for _pass in 2:
		var src := pos.duplicate()
		for i in pos.size():
			var sum := 0.0
			var lo := maxi(i - 10, 0)
			var hi := mini(i + 10, pos.size() - 1)
			for j in range(lo, hi + 1):
				sum += src[j].y
			pos[i].y = sum / (hi - lo + 1)
	length = (pos.size() - 1) * STEP
	for i in pos.size():
		var key := Vector2i(floori(pos[i].x / _CELL), floori(pos[i].z / _CELL))
		if not _cells.has(key):
			_cells[key] = PackedInt32Array()
		_cells[key].append(i)


func point(s: float) -> Vector3:
	var f := clampf(s / STEP, 0.0, pos.size() - 1.001)
	var i := int(f)
	return pos[i].lerp(pos[i + 1], f - i)


## Horizontal unit direction of travel, averaged over `span` metres.
func forward(s: float, span := 4.0) -> Vector3:
	var d := point(s + span * 0.5) - point(s - span * 0.5)
	d.y = 0.0
	return d.normalized()


## Unit vector to the rider's right.
func right(s: float) -> Vector3:
	return forward(s).cross(Vector3.UP)


func grade(s: float) -> float:
	return (point(s + 5.0).y - point(s - 5.0).y) / 10.0


## Nearest centre-line point within about `reach` metres:
## [horizontal distance, s, side (+1 right, -1 left)].
func nearest(x: float, z: float, reach := 24.0) -> Array:
	var best := 1e9
	var best_i := -1
	var r := ceili(reach / _CELL)
	var cx := floori(x / _CELL)
	var cz := floori(z / _CELL)
	for ix in range(cx - r, cx + r + 1):
		for iz in range(cz - r, cz + r + 1):
			var list: Variant = _cells.get(Vector2i(ix, iz))
			if list == null:
				continue
			for i in list:
				var dx: float = x - pos[i].x
				var dz: float = z - pos[i].z
				var d := dx * dx + dz * dz
				if d < best:
					best = d
					best_i = i
	if best_i < 0:
		return [1e9, 0.0, 1.0]
	var s := best_i * STEP
	var fw := forward(s)
	var rel := Vector3(x - pos[best_i].x, 0.0, z - pos[best_i].z)
	s = clampf(s + rel.dot(fw), 0.0, length)
	var p := point(s)
	var dist := Vector2(x - p.x, z - p.z).length()
	return [dist, s, 1.0 if rel.dot(fw.cross(Vector3.UP)) >= 0.0 else -1.0]


func scenery(s: float) -> String:
	return _span("scenery", "kind", s, "meadow")


func surface(s: float) -> String:
	return _span("surfaces", "surface", s, "cobbles" if grade(s) > 0.07 else "tarmac")


func _span(list: String, field: String, s: float, fallback: String) -> String:
	for e in data.get(list, []):
		if s >= e["from"] and s < e["to"]:
			return e[field]
	return fallback
