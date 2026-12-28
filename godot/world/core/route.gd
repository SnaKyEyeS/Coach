class_name Route
extends RefCounted
## The road: a centre line resampled every STEP metres, with its surface and
## the scenery beside it. Built from the route file alone.

const STEP := 2.0

var pos := PackedVector3Array()  ## centre line, y = elevation
var length := 0.0
var data: Dictionary
var loop := false  ## "loop": true in the route file: the last point joins the first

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
	loop = data.get("loop", false)
	for i in (n if loop else n - 1):
		var p0: Array = points[posmod(i - 1, n) if loop else maxi(i - 1, 0)]
		var p1: Array = points[i]
		var p2: Array = points[(i + 1) % n]
		var p3: Array = points[(i + 2) % n if loop else mini(i + 2, n - 1)]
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
			if loop:
				for j in range(i - 10, i + 11):
					sum += src[posmod(j, pos.size())].y
				pos[i].y = sum / 21.0
				continue
			var lo := maxi(i - 10, 0)
			var hi := mini(i + 10, pos.size() - 1)
			for j in range(lo, hi + 1):
				sum += src[j].y
			pos[i].y = sum / (hi - lo + 1)
	length = (pos.size() - 1) * STEP
	if loop:
		# The closing segment, from the last sample back to the first, counts
		# as one step; a sample too close to the first is dropped.
		if pos[-1].distance_to(pos[0]) < STEP * 0.5:
			pos.remove_at(pos.size() - 1)
		length = pos.size() * STEP
	for i in pos.size():
		var key := Vector2i(floori(pos[i].x / _CELL), floori(pos[i].z / _CELL))
		if not _cells.has(key):
			_cells[key] = PackedInt32Array()
		_cells[key].append(i)


func point(s: float) -> Vector3:
	if loop:
		var g := fposmod(s, length) / STEP
		var k := int(g)
		return pos[k % pos.size()].lerp(pos[(k + 1) % pos.size()], g - k)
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
	s = fposmod(s + rel.dot(fw), length) if loop else clampf(s + rel.dot(fw), 0.0, length)
	var p := point(s)
	var dist := Vector2(x - p.x, z - p.z).length()
	return [dist, s, 1.0 if rel.dot(fw.cross(Vector3.UP)) >= 0.0 else -1.0]


func scenery(s: float) -> String:
	return _span("scenery", "kind", s, "meadow")


## The kinds of scenery around `s` with their shares, over `span` metres, so
## that one kind gives way to the next without a line: {kind: 0..1}.
func blend(s: float, span := 70.0) -> Dictionary:
	var out := {}
	for k in 9:
		var kind := scenery(_wrap(s + (k - 4) * span / 8.0))
		out[kind] = out.get(kind, 0.0) + 1.0 / 9.0
	return out


## A table {kind: number} read across the transition.
func weighted(s: float, table: Dictionary, fallback: float, span := 70.0) -> float:
	var v := 0.0
	var shares := blend(s, span)
	for kind: String in shares:
		v += float(table.get(kind, fallback)) * shares[kind]
	return v


## For scatter rules: the kind to plant here, `roll` a random 0..1. Near a
## change the two kinds interleave.
func scenery_mixed(s: float, roll: float, span := 70.0) -> String:
	return scenery(_wrap(s + (roll - 0.5) * span))


func _wrap(s: float) -> float:
	return fposmod(s, length) if loop else clampf(s, 0.0, length - 1.0)


func surface(s: float) -> String:
	return _span("surfaces", "surface", s, "cobbles" if grade(s) > 0.07 else "tarmac")


func _span(list: String, field: String, s: float, fallback: String) -> String:
	if loop:
		s = fposmod(s, length)  # or the seam would fall back for those looking past it
	for e in data.get(list, []):
		if s >= e["from"] and s < e["to"]:
			return e[field]
	return fallback
