extends RefCounted
## Paints one world's map from what make_maps.gd took from the built world: a
## drawn relief, north up. Heights in metres and marks on a picture of
## `width` x `height` pixels go in, one picture per theme comes out.

const THREADS := 4
const NONE := -1e9  ## no land at this pixel

## The marks, each a mask over the picture.
enum Mark { WOOD, SCRUB, CROP, ROCK, WATER, LINE, BUILT }

const THEMES := {
	"dark": {"paper": "#23272b", "high": "#353c42", "wood": "#2b3d34", "scrub": "#2a352f", "crop": "#38382c",
		"water": "#30506c", "shore": "#4b7594", "rock": "#565a63", "contour": "#65707d", "index": "#8c97a4",
		"parcel": "#565d50", "line": "#7d838c", "built": "#aeb6c2", "shade": 0.55},
	"light": {"paper": "#f1efe9", "high": "#e3dccd", "wood": "#c5d8b4", "scrub": "#d6dfc4", "crop": "#eae2c0",
		"water": "#b4d0e6", "shore": "#6e9cc0", "rock": "#a9a39a", "contour": "#c4b29b", "index": "#a48a6b",
		"parcel": "#bbb298", "line": "#8f887c", "built": "#57606f", "shade": 0.35},
}

var width: int
var height: int
var ppm: float  ## pixels per metre
var corner: Vector2  ## plan x, z of the top left pixel's outer corner
var ground := PackedFloat32Array()
var marks: Array[PackedByteArray] = []
var parcels := PackedInt32Array()  ## field ids at half size, see Mark
var woods := Image.new()  ## L8, small: woodland the ground itself shows


func _init(plan: Rect2, pixels_per_metre: float) -> void:
	ppm = pixels_per_metre
	corner = plan.position
	width = roundi(plan.size.x * ppm)
	height = roundi(plan.size.y * ppm)
	ground.resize(width * height)
	ground.fill(NONE)
	for k in Mark.size():
		var mask := PackedByteArray()
		mask.resize(width * height)
		marks.append(mask)


func pixel(x: float, z: float) -> Vector2:
	return (Vector2(x, z) - corner) * ppm


## The land's height under a plan point, NONE outside it.
func height_at(x: float, z: float) -> float:
	var p := Vector2i(pixel(x, z).floor())
	if p.x < 0 or p.y < 0 or p.x >= width or p.y >= height:
		return NONE
	return ground[p.y * width + p.x]


## One triangle of the land, in plan metres with y up: the highest wins.
func raise(a: Vector3, b: Vector3, c: Vector3) -> void:
	var pa := pixel(a.x, a.z)
	var pb := pixel(b.x, b.z)
	var pc := pixel(c.x, c.z)
	var area := (pb - pa).cross(pc - pa)
	if absf(area) < 1e-6:
		return
	var x0 := maxi(0, ceili(minf(pa.x, minf(pb.x, pc.x)) - 0.5))
	var x1 := mini(width - 1, floori(maxf(pa.x, maxf(pb.x, pc.x)) - 0.5))
	var y0 := maxi(0, ceili(minf(pa.y, minf(pb.y, pc.y)) - 0.5))
	var y1 := mini(height - 1, floori(maxf(pa.y, maxf(pb.y, pc.y)) - 0.5))
	for j in range(y0, y1 + 1):
		for i in range(x0, x1 + 1):
			var p := Vector2(i + 0.5, j + 0.5)
			var u := (pc - pb).cross(p - pb) / area
			var v := (pa - pc).cross(p - pc) / area
			if u < -0.001 or v < -0.001 or u + v > 1.001:
				continue
			var y := a.y * u + b.y * v + c.y * (1.0 - u - v)
			var k := j * width + i
			if y > ground[k]:
				ground[k] = y


## Marks a disc; `radius` in pixels.
func dot(mark: Mark, at: Vector2, radius: float) -> void:
	var mask := marks[mark]
	for j in range(maxi(0, floori(at.y - radius)), mini(height, ceili(at.y + radius))):
		for i in range(maxi(0, floori(at.x - radius)), mini(width, ceili(at.x + radius))):
			if Vector2(i + 0.5 - at.x, j + 0.5 - at.y).length_squared() <= radius * radius:
				mask[j * width + i] = 255
	marks[mark] = mask


func stroke(mark: Mark, from: Vector2, to: Vector2, radius: float) -> void:
	var steps := maxi(1, ceili(from.distance_to(to) / maxf(radius * 0.7, 0.5)))
	for k in steps + 1:
		dot(mark, from.lerp(to, float(k) / steps), radius)


## A filled triangle in pixels, never thinner than `least` pixels.
func fill(mark: Mark, a: Vector2, b: Vector2, c: Vector2, least: float) -> void:
	var mask := marks[mark]
	var area := (b - a).cross(c - a)
	if absf(area) > 1e-6:
		for j in range(maxi(0, floori(minf(a.y, minf(b.y, c.y)))), mini(height, ceili(maxf(a.y, maxf(b.y, c.y))))):
			for i in range(maxi(0, floori(minf(a.x, minf(b.x, c.x)))), mini(width, ceili(maxf(a.x, maxf(b.x, c.x))))):
				var p := Vector2(i + 0.5, j + 0.5)
				var u := (c - b).cross(p - b) / area
				var v := (a - c).cross(p - c) / area
				if u >= 0.0 and v >= 0.0 and u + v <= 1.0:
					mask[j * width + i] = 255
		marks[mark] = mask
	var longest := maxf(a.distance_to(b), maxf(b.distance_to(c), c.distance_to(a)))
	if longest > 0.0 and absf(area) / longest < least:
		for edge: Array in [[a, b], [b, c], [c, a]]:
			stroke(mark, edge[0], edge[1], least * 0.5)


## {theme: Image}, once everything is marked.
func paint() -> Dictionary:
	var n := width * height
	var covered := Image.create(width, height, false, Image.FORMAT_L8)
	var bytes := PackedByteArray()
	bytes.resize(n)
	var sample := PackedFloat32Array()
	for k in n:
		if ground[k] > NONE:
			bytes[k] = 255
	for k in range(0, n, 97):
		if ground[k] > NONE:
			sample.append(ground[k])
	sample.sort()
	var low := sample[int(sample.size() * 0.02)]
	var high := sample[int(sample.size() * 0.98)]
	covered.set_data(width, height, false, Image.FORMAT_L8, bytes)
	# How much of the map shows at each pixel: nothing outside the land, and a
	# band of fading inside it and inside the picture's edges.
	var band := 0.07 * mini(width, height)
	var coarse := covered.duplicate() as Image
	coarse.resize(maxi(2, roundi(width / band * 2.0)), maxi(2, roundi(height / band * 2.0)), Image.INTERPOLATE_BILINEAR)
	coarse.resize(width, height, Image.INTERPOLATE_BILINEAR)
	var near := coarse.get_data()
	var smooth := _smoothed(_filled(low))
	var step := 100.0
	for s: float in [10.0, 20.0, 25.0, 50.0]:
		if (high - low) / s <= 12.0:
			step = s
			break
	var wooded := PackedByteArray()
	if not woods.is_empty():
		var big := woods.duplicate() as Image
		big.resize(width, height, Image.INTERPOLATE_BILINEAR)
		wooded = big.get_data()
	var out := {}
	for theme: String in THEMES:
		var rows := _in_bands(func(from: int, to: int) -> PackedByteArray:
			return _compose(THEMES[theme], from, to, smooth, near, wooded, low, high, step, band))
		out[theme] = Image.create_from_data(width, height, false, Image.FORMAT_RGB8, rows)
	return out


## The heights with no holes: off the land, the lowest.
func _filled(low: float) -> PackedFloat32Array:
	var out := ground.duplicate()
	for k in out.size():
		if out[k] <= NONE:
			# Small gaps between meshes take their neighbour's height.
			var left := out[k - 1] if k > 0 else low
			out[k] = left
	return out


## Softened twice by a box, so that contours run clean over the meshes' facets.
func _smoothed(values: PackedFloat32Array) -> PackedFloat32Array:
	var out := values
	var radius := maxi(2, roundi(20.0 * ppm))
	for turn in 2:
		for along: bool in [true, false]:
			var next := out.duplicate()
			var lines := height if along else width
			var length := width if along else height
			var jump := 1 if along else width
			var span := 2 * radius + 1
			for line in lines:
				var first := line * width if along else line
				var sum := 0.0
				for i in range(-radius, radius + 1):
					sum += out[first + clampi(i, 0, length - 1) * jump]
				for i in length:
					next[first + i * jump] = sum / span
					sum += out[first + mini(i + radius + 1, length - 1) * jump] - out[first + maxi(i - radius, 0) * jump]
			out = next
	return out


## `work(from, to)` over the picture's rows on a few threads, its bytes in order.
func _in_bands(work: Callable) -> PackedByteArray:
	var bands := THREADS * 4
	var parts := []
	parts.resize(bands)
	var task := WorkerThreadPool.add_group_task(func(k: int) -> void:
		parts[k] = work.call(height * k / bands, height * (k + 1) / bands), bands, THREADS)
	WorkerThreadPool.wait_for_group_task_completion(task)
	var out := PackedByteArray()
	for part: PackedByteArray in parts:
		out.append_array(part)
	return out


func _compose(look: Dictionary, from: int, to: int, smooth: PackedFloat32Array, near: PackedByteArray,
		wooded: PackedByteArray, low: float, high: float, step: float, band: float) -> PackedByteArray:
	var paper := Color(look.paper)
	var tint := Color(look.high)
	var wood := Color(look.wood)
	var scrub := Color(look.scrub)
	var crop := Color(look.crop)
	var water := Color(look.water)
	var shore := Color(look.shore)
	var rock := Color(look.rock)
	var contour := Color(look.contour)
	var index := Color(look.index)
	var parcel := Color(look.parcel)
	var line := Color(look.line)
	var built := Color(look.built)
	var shade: float = look.shade
	var relief := high - low >= 15.0
	# Gentle country is not made to look like mountains.
	var gain := 1.6 * clampf((high - low) / 250.0, 0.4, 1.0)
	var m_wood := marks[Mark.WOOD]
	var m_scrub := marks[Mark.SCRUB]
	var m_crop := marks[Mark.CROP]
	var m_rock := marks[Mark.ROCK]
	var m_water := marks[Mark.WATER]
	var m_line := marks[Mark.LINE]
	var m_built := marks[Mark.BUILT]
	var half := (width + 1) / 2
	var out := PackedByteArray()
	out.resize((to - from) * width * 3)
	var o := 0
	for j in range(from, to):
		for i in width:
			var k := j * width + i
			var right := k + 1 if i < width - 1 else k
			var left := k - 1 if i > 0 else k
			var down := k + width if j < height - 1 else k
			var up := k - width if j > 0 else k
			var h := smooth[k]
			var c := paper
			if relief:
				c = c.lerp(tint, clampf((h - low) / (high - low), 0.0, 1.0))
			if not wooded.is_empty() and wooded[k] > 102:
				c = wood
			if m_crop[k]:
				c = crop
			if m_scrub[k]:
				c = c.lerp(scrub, 0.8)
			if m_wood[k]:
				c = wood
			var gx := (smooth[right] - smooth[left]) * 0.5 * ppm
			var gy := (smooth[down] - smooth[up]) * 0.5 * ppm
			var slope := sqrt(gx * gx + gy * gy)
			# Lit from the north west.
			var lit := 1.0 + 0.45 * shade * clampf((gx + gy) * gain, -1.0, 1.0)
			c = Color(c.r * lit, c.g * lit, c.b * lit)
			if slope > 0.8:
				c = c.lerp(rock, minf((slope - 0.8) * 1.5, 1.0) * 0.8)
			if m_rock[k]:
				c = c.lerp(rock, 0.75)
			if not parcels.is_empty() and not m_wood[k]:
				var q := (j / 2) * half + i / 2
				var id := parcels[q]
				if id != 0 and ((i % 2 == 0 and i > 0 and parcels[q - 1] != id)
						or (j % 2 == 0 and j > 0 and parcels[q - half] != id)):
					c = c.lerp(parcel, 0.8)
			if relief:
				var level := floorf(h / step)
				var east := floorf(smooth[right] / step)
				var south := floorf(smooth[down] / step)
				var here := level != east or level != south
				var fat := false
				if here:
					fat = posmod(int(maxf(level, maxf(east, south))), 5) == 0
				elif j > 0:
					# The index lines are two pixels wide.
					var above := floorf(smooth[up] / step)
					fat = above != level and posmod(int(maxf(level, above)), 5) == 0
				if here or fat:
					c = c.lerp(index if fat else contour, clampf(1.6 - slope, 0.25, 1.0) * (1.0 if fat else 0.85))
			if m_water[k]:
				c = water
			elif m_water[left] or m_water[right] or m_water[up] or m_water[down]:
				c = shore
			if m_line[k]:
				c = line
			if m_built[k]:
				c = built
			var edge := mini(mini(i, width - 1 - i), mini(j, height - 1 - j))
			var shown := clampf(near[k] / 127.5 - 1.0, 0.0, 1.0) * smoothstep(0.0, band, float(edge))
			if ground[k] <= NONE and not (m_water[k] or m_built[k]):
				shown = 0.0
			c = paper.lerp(c, shown)
			out[o] = clampi(roundi(c.r * 255.0), 0, 255)
			out[o + 1] = clampi(roundi(c.g * 255.0), 0, 255)
			out[o + 2] = clampi(roundi(c.b * 255.0), 0, 255)
			o += 3
	return out
