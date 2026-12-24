extends Landscape
## The high basin: the road's own heights spread over the ground, meadow swells,
## hollows for the tarns, scree fans, and a rise towards the mountains.

const CELL := 32.0
const REACH := 3300.0  ## half the side of the mapped square

var lakes: Array
var fans: Array
var torrents: Array
var _grid := PackedFloat32Array()
var _n := 0
var _swell := FastNoiseLite.new()
var _fine := FastNoiseLite.new()


func _init(r: Route) -> void:
	super(r, {"own_relief": true, "canopy": {}, "falls": {}, "woods": {}})
	lakes = r.data.lakes
	fans = r.data.fans
	torrents = r.data.torrents
	_swell.seed = 12
	_swell.frequency = 1.0 / 290.0
	_swell.fractal_octaves = 3
	_fine.seed = 4
	_fine.frequency = 1.0 / 55.0
	_fine.fractal_octaves = 2
	origin = Vector2(-REACH, -REACH)
	size = Vector2i(int(REACH * 2 / GRID) + 1, int(REACH * 2 / GRID) + 1)
	# Inverse-distance weighting of the road's heights, on a coarse grid.
	_n = int(REACH * 2 / CELL) + 1
	_grid.resize(_n * _n)
	var samples := PackedVector3Array()
	for i in range(0, route.pos.size(), 30):
		samples.append(route.pos[i])
	for j in _n:
		for i in _n:
			var x := i * CELL - REACH
			var z := j * CELL - REACH
			var sum := 0.0
			var weight := 0.0
			for p in samples:
				var d := (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z) + 3600.0
				var w := 1.0 / (d * d)
				sum += p.y * w
				weight += w
			_grid[j * _n + i] = sum / weight


func _spread(x: float, z: float) -> float:
	var fx := clampf((x + REACH) / CELL, 0.0, _n - 1.001)
	var fz := clampf((z + REACH) / CELL, 0.0, _n - 1.001)
	var i := int(fx)
	var j := int(fz)
	fx -= i
	fz -= j
	var k := j * _n + i
	return lerpf(lerpf(_grid[k], _grid[k + 1], fx), lerpf(_grid[k + _n], _grid[k + _n + 1], fx), fz)


## Distance from a lake's middle in units of its wandering shore: 1 at the water.
func shore(x: float, z: float, lake: Array) -> float:
	var q := Vector2(x - lake[0], z - lake[1]).rotated(-float(lake[5])) / Vector2(lake[2], lake[3])
	return q.length() + _fine.get_noise_2d(x * 0.8, z * 0.8) * 0.22


## 0 to 1: how much of a scree fan lies at the point; and its height there.
func scree(x: float, z: float) -> Vector2:
	var best := Vector2.ZERO
	for f: Array in fans:
		var foot := Vector2(f[0], f[1])
		var axis := Vector2(f[2], f[3]) - foot
		var rel := Vector2(x, z) - foot
		var t := rel.dot(axis) / axis.length_squared()
		var off := absf(rel.cross(axis.normalized()))
		var wide := lerpf(150.0, 18.0, clampf(t, 0.0, 1.0))
		var w := (1.0 - smoothstep(wide * 0.6, wide, off + _fine.get_noise_2d(x * 2.0, z * 2.0) * 22.0)) \
				* smoothstep(-0.08, 0.08, t) * (1.0 - smoothstep(1.0, 1.25, t))
		# The height eases away behind the apex: no wall at the back.
		var lift := clampf(t, 0.0, 1.0) * float(f[4]) * (1.0 - smoothstep(1.0, 2.6, t)) \
				* (1.0 - smoothstep(wide * 0.5, wide * 1.8, off))
		best = Vector2(maxf(best.x, w), maxf(best.y, lift))
	return best


func height(x: float, z: float) -> float:
	var n := route.nearest(x, z, 64.0)
	var d: float = n[0]
	var away := smoothstep(14.0, 130.0, d)
	var h := _spread(x, z) + _swell.get_noise_2d(x, z) * 30.0 * away + _fine.get_noise_2d(x, z) * 2.2 * smoothstep(5.0, 30.0, d)
	# Up to the feet of the mountains.
	var out := Vector2(x, z).length()
	h += smoothstep(1850.0, 3200.0, out) * (110.0 + _swell.get_noise_2d(z, x) * 90.0)
	var fan := scree(x, z)
	h += fan.y * smoothstep(6.0, 45.0, d)
	var bank := 30.0  # how far out the road's verge eases into the land
	for lake: Array in lakes:
		var q := shore(x, z, lake)
		bank = minf(bank, lerpf(9.0, 30.0, smoothstep(1.3, 2.2, q)))
		# Low ground round the water, so that the road looks into it.
		if q < 3.2:
			h = lerpf(minf(h, lake[4] + 0.6 + (q - 1.0) * 1.6), h, smoothstep(2.0, 3.2, q))
		if q < 1.7:
			var bed: float = lake[4] - 2.5
			var rim: float = lake[4] + 0.5 + (q - 1.0) * 2.0
			var near := lerpf(bed, rim, smoothstep(0.8, 1.12, q))
			h = lerpf(near, h, smoothstep(1.12, 1.7, q))
		# Nothing beyond the shore lies under the water's plane.
		if q > 1.1 and q < 3.0:
			h = maxf(h, lake[4] + 0.6 * smoothstep(1.1, 1.3, q) - 20.0 * smoothstep(2.4, 3.0, q))
	if d < 40.0:
		var road := route.point(n[1]).y - 0.07 - 0.25 * smoothstep(1.7, 3.0, d)
		h = lerpf(road, h, smoothstep(3.2, bank, d))
		if d < 1.7:
			h -= 0.1
	# The torrents cut their beds last, under the road too: there it is planked.
	var bed := torrent(x, z)
	if bed < 9.0:
		h -= 1.8 * (1.0 - smoothstep(3.4, 12.0, bed))
	return h


## Metres from the nearest torrent's line (64 or more when there is none near).
func torrent(x: float, z: float) -> float:
	var best := 64.0
	var q := Vector2(x, z)
	for t: Dictionary in torrents:
		var line: Array = t.line
		var mid: Array = line[line.size() / 2]
		if q.distance_to(Vector2(mid[0], mid[1])) > 300.0:
			continue
		for i in line.size() - 1:
			var a := Vector2(line[i][0], line[i][1])
			var b := Vector2(line[i + 1][0], line[i + 1][1])
			best = minf(best, q.distance_to(Geometry2D.get_closest_point_to_segment(q, a, b)))
	return best


func canopy(_s: float) -> float:
	return 0.0


func open_side(_s: float) -> float:
	return 0.0


func woodness(_x: float, _z: float) -> float:
	return 0.0
