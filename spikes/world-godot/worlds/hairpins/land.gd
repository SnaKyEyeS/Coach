extends Landscape
## The core's land, fitted to the road, then raised away from it so that the
## road climbs inside a mountain: a flank behind the hairpins, a spur between
## them and the way down, shoulders beside the col.

func takes_snapshot() -> bool:
	return true


## The eight legs: where each starts along the road, and where the last ends.
var leg_marks := PackedFloat32Array()


func _init(r: Route, p_rules: Dictionary) -> void:
	super(r, p_rules)
	_find_legs()
	if restored:
		return
	var samples := PackedVector3Array()

	for i in range(0, r.pos.size(), 12):
		samples.append(r.pos[i])
	var n := FastNoiseLite.new()
	n.seed = 17
	n.frequency = 1.0 / 190.0
	n.fractal_type = FastNoiseLite.FRACTAL_RIDGED
	n.fractal_octaves = 3
	# Distance to the road, on a coarse grid: fine enough for a mountain.
	const COARSE := 4
	var wide := size.x / COARSE + 2
	var far := PackedFloat32Array()
	far.resize(wide * (size.y / COARSE + 2))
	for j in size.y / COARSE + 2:
		for i in wide:
			var x := origin.x + i * GRID * COARSE
			var z := origin.y + j * GRID * COARSE
			var best := 1e18
			for p in samples:
				best = minf(best, (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z))
			far[j * wide + i] = sqrt(best)
	for j in size.y:
		for i in size.x:
			var x := origin.x + i * GRID
			var z := origin.y + j * GRID
			var fx := float(i) / COARSE
			var fz := float(j) / COARSE
			var k := int(fz) * wide + int(fx)
			var near := lerpf(lerpf(far[k], far[k + 1], fx - int(fx)), lerpf(far[k + wide], far[k + wide + 1], fx - int(fx)), fz - int(fz))
			# North rises most; the valley's mouth to the south stays open.
			var north := 0.18 + 0.82 * (1.0 - smoothstep(-500.0, 700.0, z))
			# The valley's west side rises all along, to face the climb.
			north = maxf(north, 0.85 * (1.0 - smoothstep(-800.0, -250.0, x)))
			# Nothing between two legs rises: it would hide the road from below.
			var up := clampf(near - 95.0, 0.0, 330.0) * 0.4 * north
			up += (n.get_noise_2d(x, z) * 46.0 + 12.0) * smoothstep(100.0, 240.0, near) * north
			# The col: behind it the ground falls away, so that the pass is a
			# notch against the sky and the great peaks stand beyond it.
			var notch := (1.0 - smoothstep(60.0, 420.0, absf(x + 215.0))) * (1.0 - smoothstep(-1500.0, -1350.0, z))
			_base[j * size.x + i] += up
			if near > 60.0:
				var cap := 420.0 + (z + 1400.0) * 0.45
				_base[j * size.x + i] = lerpf(_base[j * size.x + i], minf(_base[j * size.x + i], cap), notch * smoothstep(60.0, 130.0, near))
	_even_flank()


## The turns' outermost points (see make_route.py), as distances along the road.
func _find_legs() -> void:
	var from := 0.0
	var to := 0.0
	var s := 0.0
	while s < route.length:
		if route.scenery(s) == "hairpins":
			if from == 0.0:
				from = s
			to = s
		s += 8.0
	leg_marks = PackedFloat32Array([from])
	for i in 7:
		var east := 1.0 if i % 2 == 0 else -1.0
		var half: float = [330.0, 320.0, 300.0, 310.0, 285.0, 265.0, 240.0][i]
		var apex := Vector2(east * (half * 0.86 + 52.0), -255.0 - i * 145.0 - 72.5)
		leg_marks.append(route.nearest(apex.x, apex.y, 90.0)[1])
	leg_marks.append(to)


## Which leg, 0 to 7, or -1 off the flank.
func leg_of(s: float) -> int:
	for i in leg_marks.size() - 1:
		if s >= leg_marks[i] and s < leg_marks[i + 1]:
			return i
	return -1


## Between two legs the flank falls evenly, a little hollow: the inverse
## distance fit leaves a bench round each road and a step between, which hides
## the leg below from the leg above.
func _even_flank() -> void:
	var crossings: Array = []  ## per grid column, [z, road height] pairs
	for i in size.x:
		crossings.append([])
	var s := 0.0
	var prev := route.point(0.0)
	while s < route.length:
		s += 4.0
		var p := route.point(s)
		if route.scenery(s) == "hairpins" and p.z < -180.0:
			var a := (prev.x - origin.x) / GRID
			var b := (p.x - origin.x) / GRID
			if int(a) != int(b):
				var i := maxi(int(a), int(b))
				var t := (i - a) / (b - a)
				crossings[i].append(Vector2(lerpf(prev.z, p.z, t), lerpf(prev.y, p.y, t)))
		prev = p
	var delta := PackedFloat32Array()
	delta.resize(_base.size())
	for i in size.x:
		var col: Array = crossings[i]
		col.sort_custom(func(a: Vector2, b: Vector2) -> bool: return a.x < b.x)
		for j in size.y:
			var z := origin.y + j * GRID
			for c in col.size() - 1:
				var up: Vector2 = col[c]
				var down: Vector2 = col[c + 1]
				if z >= up.x and z < down.x and down.x - up.x < 420.0:
					var t := (z - up.x) / maxf(down.x - up.x, 1.0)
					var h := lerpf(up.y, down.y, t) - sin(PI * t) * 5.0
					delta[j * size.x + i] = h - _base[j * size.x + i]
					break
	# Softened where the legs end.
	for pass_ in 2:
		var soft := delta.duplicate()
		for j in range(1, size.y - 1):
			for i in range(1, size.x - 1):
				var k := j * size.x + i
				soft[k] = (delta[k] * 4.0 + (delta[k - 1] + delta[k + 1] + delta[k - size.x] + delta[k + size.x]) * 2.0
					+ delta[k - size.x - 1] + delta[k - size.x + 1] + delta[k + size.x - 1] + delta[k + size.x + 1]) / 16.0
		delta = soft
	for k in _base.size():
		_base[k] += delta[k]


## The view is downhill, and on the flank downhill is south: leg by leg, so
## that the side changes at every turn. (The core's rule takes one side for a
## whole stretch of scenery.)
func open_side(s: float) -> float:
	if route.scenery(s) == "hairpins":
		var south := route.right(s).z
		return signf(south) if absf(south) > 0.2 else 0.0
	return super(s)
