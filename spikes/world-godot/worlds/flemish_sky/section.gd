extends RefCounted
## The cross-section of the polder at every metre of the route: the dyke the
## road runs on, the ditch on the left, the canal on the right. Read only once
## built, so scatter threads may share it.

const WATER := 0.45  ## canal level above the polder
const DITCH := 0.05

var route: Route
var _canal: Array
var _bridges: Array


func _init(r: Route) -> void:
	route = r
	_canal = r.data.canal
	_bridges = r.data.bridges


## [near bank, width] of the canal at `s`, metres right of the road centre.
func canal(s: float) -> Vector2:
	var a: Array = _canal[0]
	for b: Array in _canal:
		if s < b[0]:
			var t := smoothstep(0.0, 1.0, clampf((s - a[0]) / maxf(b[0] - a[0], 1.0), 0.0, 1.0))
			return Vector2(lerpf(a[1], b[1], t), lerpf(a[2], b[2], t))
		a = b
	return Vector2(a[1], a[2])


## +1 where the canal lies right of the road, -1 where it has crossed over.
func canal_side(s: float) -> float:
	var at := fposmod(s, route.length)
	for span: Array in route.data.get("canal_left", []):
		if at >= span[0] and at < span[1]:
			return -1.0
	return 1.0


## Distance to the nearest side channel crossing under the road.
func to_bridge(s: float) -> float:
	var best := 1e9
	for b: float in _bridges:
		best = minf(best, absf(fposmod(s - b + route.length * 0.5, route.length) - route.length * 0.5))
	return best


func has_ditch(s: float) -> bool:
	var k := route.scenery(s)
	return k != "village" and k != "mill" and to_bridge(s) > 12.0


## Distance from the road centre to the foot of the landward slope.
func foot(s: float) -> float:
	return 2.5 + route.point(s).y * 2.3


## Cross-section of one side: rows of [distance, height, rough grass, mud].
func profile(s: float, side: float) -> Array:
	var h := route.point(s).y
	# The two sides meet under the road's middle. Stopping at its edges would
	# leave a slit wherever a bend carries the edge past the straight between
	# two rows.
	var out := [[0.0, h - 0.15, 1.0, 0.0], [1.55, h - 0.04, 1.0, 0.0], [2.5, h - 0.12, 1.0, 0.0]]
	if side != canal_side(s):
		var f := foot(s)
		var shoulder := lerpf(2.5, f, 0.3 + 0.25 * smoothstep(3.0, 14.0, h))
		var ditch := has_ditch(s)
		out.append([shoulder, h * lerpf(0.68, 0.9, smoothstep(3.0, 14.0, h)), 1.0, 0.0])
		out.append([lerpf(shoulder, f, 0.55), h * 0.3, 1.0, 0.0])
		out.append([f, 0.03, 1.0, 0.0])
		out.append([f + 1.0, 0.1, 1.0, 0.3])
		out.append([f + 1.5, -0.01 if ditch else 0.03, 1.0, 1.0 if ditch else 0.0])
		out.append([f + 2.6, -0.01 if ditch else 0.03, 1.0, 1.0 if ditch else 0.0])
		out.append([f + 3.2, 0.1, 1.0, 0.3])
		out.append([f + 6.0, 0.0, 0.8, 0.0])
		out.append([f + 14.0, -0.01, 0.0, 0.0])
		out.append([f + 22.0, -0.02, 0.0, 0.0])
		out.append([f + 34.0, -0.03, 0.0, 0.0])
	else:
		var c := canal(s)
		var near := c.x
		var far := c.x + c.y
		out.append([lerpf(2.5, near, 0.35), lerpf(h - 0.12, 0.75, 0.38), 1.0, 0.0])
		out.append([lerpf(2.5, near, 0.72), lerpf(h - 0.12, 0.75, 0.78), 1.0, 0.0])
		out.append([near - 0.45, 0.72, 1.0, 0.0])
		out.append([near + 0.05, 0.42, 1.0, 1.0])
		out.append([near + 0.8, 0.05, 0.0, 1.0])
		out.append([far - 0.8, 0.05, 0.0, 1.0])
		out.append([far + 0.0, 0.44, 1.0, 0.8])
		out.append([far + 1.1, 0.85, 1.0, 0.0])
		out.append([far + 3.2, 0.82, 1.0, 0.0])
		out.append([far + 7.0, 0.0, 0.7, 0.0])
		out.append([far + 30.0, -0.02, 0.0, 0.0])
	if to_bridge(s) < 6.0:
		# The dyke is cut where the side channel passes.
		for row: Array in out:
			row[1] = minf(row[1], 0.05)
			row[3] = 1.0
	return out


## Ground height `d` metres to one side of the road.
func height(s: float, side: float, d: float) -> float:
	var rows := profile(s, side)
	var a: Array = rows[0]
	for b: Array in rows:
		if d < b[0]:
			return lerpf(a[1], b[1], clampf((d - a[0]) / maxf(b[0] - a[0], 0.01), 0.0, 1.0))
		a = b
	return 0.0


func at(s: float, side: float, d: float) -> Vector3:
	var p := route.point(s) + route.right(s) * side * d
	p.y = height(s, side, d)
	return p


## Height of the ground at any point near or far from the road.
func ground(x: float, z: float) -> float:
	var n := route.nearest(x, z, 70.0)
	return height(n[1], n[2], n[0]) if n[0] < 70.0 else 0.0


func in_canal(x: float, z: float, margin := 1.0) -> bool:
	var n := route.nearest(x, z, 96.0)
	if n[0] > 96.0 or n[2] != canal_side(n[1]):
		return false
	var c := canal(n[1])
	return n[0] > c.x - margin and n[0] < c.x + c.y + margin
