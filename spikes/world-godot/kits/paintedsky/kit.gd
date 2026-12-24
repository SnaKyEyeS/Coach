extends RefCounted
## Plants of the painted manner: every leaf and blade is one brush dab of
## geometry. Vertex colour: r place on the colour ramp, g random, a bend.


## A pointed dab: a flat diamond from `p` along `axis`.
static func dab(kit: MeshKit, surf: String, p: Vector3, axis: Vector3, width: float, col: Color, facing: Vector3) -> void:
	var side := axis.cross(facing).normalized() * width * 0.5
	var mid := p + axis * 0.45
	var a := kit.vertex(surf, p, facing, col)
	kit.vertex(surf, mid + side, facing, col)
	kit.vertex(surf, p + axis, facing, col)
	kit.vertex(surf, mid - side, facing, col)
	kit.index(surf, a, a + 1, a + 2)
	kit.index(surf, a, a + 2, a + 3)


static func _dir(rng: RandomNumberGenerator) -> Vector3:
	return Vector3(rng.randf_range(-1, 1), rng.randf_range(-1, 1), rng.randf_range(-1, 1)).normalized()


## A tapering ribbon that starts along `dir` and droops by `droop`.
static func blade(kit: MeshKit, surf: String, base: Vector3, dir: Vector3, length: float, width: float,
		droop: float, segments: int, shade: Vector2, sway: float, rnd: float) -> void:
	var side := dir.cross(Vector3.UP).normalized()
	if side == Vector3.ZERO:
		side = Vector3.RIGHT
	var p := base
	var d := dir.normalized()
	var first := -1
	for i in segments + 1:
		var t := float(i) / segments
		var w := width * (1.0 - t * t * 0.9) * 0.5
		var col := Color(lerpf(shade.x, shade.y, t), rnd, 0.0, sway * t * t)
		var n := side.cross(d).normalized()
		var k := kit.vertex(surf, p - side * w, n, col)
		kit.vertex(surf, p + side * w, n, col)
		if first >= 0:
			kit.index(surf, first, first + 1, k + 1)
			kit.index(surf, first, k + 1, k)
		first = k
		d = (d + Vector3(0, -droop / segments, 0)).normalized()
		p += d * (length / segments)


## A clump of grass, `count` blades within `spread` metres.
static func tuft(kit: MeshKit, surf: String, count: int, height: float, width: float, spread: float,
		lean: float, variant: int, origin := Vector3.ZERO) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 100 + variant * 31 + count
	for i in count:
		var a := rng.randf() * TAU
		var r := sqrt(rng.randf()) * spread
		var base := origin + Vector3(cos(a) * r, -0.03, sin(a) * r)
		var out := Vector3(cos(a), 0, sin(a)) * rng.randf_range(0.05, lean) * (0.4 + r / maxf(spread, 0.01))
		var h := height * rng.randf_range(0.55, 1.15)
		var tip := rng.randf_range(0.5, 1.0)
		blade(kit, surf, base, out + Vector3.UP, h, width * rng.randf_range(0.7, 1.3), rng.randf_range(0.1, 0.7),
			2, Vector2(tip - 0.3, tip + 0.05), h, rng.randf())


## Reeds: stiff tall leaves and a few brown heads.
static func reeds(count: int, height: float, width: float, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 300 + variant * 7 + count
	for i in count:
		var base := Vector3(rng.randf_range(-0.45, 0.45), -0.1, rng.randf_range(-0.45, 0.45))
		var h := height * rng.randf_range(0.6, 1.15)
		var lean := Vector3(rng.randf_range(-0.22, 0.22), 1.0, rng.randf_range(-0.22, 0.22))
		var tip := rng.randf_range(0.5, 1.0)
		blade(kit, "reed", base, lean, h, width, rng.randf_range(0.0, 0.5), 3, Vector2(tip - 0.6, tip), h * 0.8, rng.randf())
		if i % 6 == 0:
			var top := base + lean.normalized() * h * 1.12
			blade(kit, "reed", base, lean, h * 1.12, width * 0.35, 0.0, 2, Vector2(0.4, 0.6), h * 0.8, 0.5)
			for k in 3:
				dab(kit, "reedhead", top + _dir(rng) * 0.03, Vector3(0, 0.2, 0) + _dir(rng) * 0.02, 0.055,
					Color(0.5, rng.randf(), 0, h * 0.8), _dir(rng))
	return kit


## Flowers on thin stems: `heads` small round heads of `petals` dabs each.
static func flowers(kit: MeshKit, surf: String, heads: int, height: float, size: float, petals: int, spread: float, variant: int) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 500 + variant * 13 + heads
	for i in heads:
		var base := Vector3(rng.randf_range(-spread, spread), 0, rng.randf_range(-spread, spread))
		var h := height * rng.randf_range(0.7, 1.2)
		var top := base + Vector3(rng.randf_range(-0.06, 0.06), h, rng.randf_range(-0.06, 0.06))
		blade(kit, "grass", base, top - base, h, 0.012, 0.05, 2, Vector2(0.2, 0.45), h, 0.5)
		# Petals in a tight wheel, tipped towards the eye of a passing rider.
		var up := Vector3(rng.randf_range(-0.3, 0.3), 1.0, rng.randf_range(0.2, 0.8)).normalized()
		var u := up.cross(Vector3.RIGHT).normalized()
		var w := up.cross(u)
		var first := rng.randf() * TAU
		for n in petals:
			var a := first + TAU * n / petals
			var axis := (u * cos(a) + w * sin(a)) * size * 0.75
			rng.randf()  # once drawn for a tone; kept so that layouts do not move
			dab(kit, surf, top, axis, size * 0.62, Color(1, 1, 1, h), up)


## A pollard willow: a short gnarled trunk, its knotted head and a burst of thin
## shoots. lod 0 near, 1 middle, 2 far.
static func willow(lod: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 900 + variant * 17
	var height := 1.75 + variant * 0.25
	var lean := Vector3(rng.randf_range(-0.16, 0.16), 0, rng.randf_range(-0.16, 0.16))
	var sides: int = [11, 7, 5][lod]
	var rows: int = [5, 3, 1][lod]
	var centre := func(t: float) -> Vector3:
		return lean * t * t + Vector3(0, t * height - 0.1, 0)
	for i in rows:
		var t0 := float(i) / rows
		var t1 := float(i + 1) / rows
		var r := func(t: float) -> float:
			return 0.31 - 0.04 * sin(t * PI) + 0.04 * maxf(t - 0.75, 0.0) / 0.25 + rng.randf_range(-0.012, 0.012)
		kit.tube("bark", centre.call(t0), centre.call(t1), r.call(t0), r.call(t1), sides, Color.WHITE)
	var head: Vector3 = centre.call(1.0)
	kit.blob("bark", head + Vector3(0, -0.02, 0), Vector3(0.36, 0.26, 0.36), 1 if lod < 2 else 0, 0.18, rng, 0.75)
	# Knuckles where years of shoots were cut.
	if lod < 2:
		for i in 6:
			var a := TAU * i / 6 + rng.randf()
			kit.blob("bark", head + Vector3(cos(a) * 0.24, rng.randf_range(-0.06, 0.2), sin(a) * 0.24),
				Vector3.ONE * rng.randf_range(0.11, 0.18), 1 if lod == 0 else 0, 0.25, rng, 0.7)
	# Ridges and clefts of the old bark.
	if lod < 2:
		for i in (70 if lod == 0 else 18):
			var a := rng.randf() * TAU
			var t := rng.randf_range(0.04, 0.7)
			var out := Vector3(cos(a), 0, sin(a))
			var p: Vector3 = centre.call(t) + out * (0.322 - 0.04 * sin(t * PI))
			dab(kit, "bark_dark" if i % 2 else "bark_light", p, Vector3(rng.randf_range(-0.08, 0.08), rng.randf_range(0.25, 0.6), rng.randf_range(-0.08, 0.08)),
				0.045, Color.WHITE, out)
	var shoots: int = [220, 85, 30][lod]
	for i in shoots:
		var a := rng.randf() * TAU
		var tilt := pow(rng.randf(), 0.75) * 1.25
		var out := Vector3(cos(a), 0, sin(a))
		var dir := (out * sin(tilt) + Vector3.UP * cos(tilt)).normalized()
		var from := head + out * 0.24 * minf(tilt, 1.0) + Vector3(0, 0.12, 0)
		var length := rng.randf_range(1.0, 2.05) * (1.0 - tilt * 0.12)
		var droop := rng.randf_range(0.15, 0.75) * (0.3 + tilt)
		var tone := rng.randf_range(0.25, 0.9) - tilt * 0.12
		var width: float = [0.035, 0.07, 0.2][lod]
		var segs: int = [4, 2, 2][lod]
		blade(kit, "willow", from, dir, length, width, droop, segs, Vector2(tone - 0.25, tone + 0.25), 0.9, rng.randf())
		# Narrow leaves along the shoot.
		var leaves: int = [17, 6, 0][lod]
		var p := from
		var d := dir
		for k in leaves:
			d = (d + Vector3(0, -droop / leaves, 0)).normalized()
			p += d * (length / leaves)
			var axis := (d * 0.8 + _dir(rng) * 0.75).normalized()
			var size: float = [0.17, 0.34][mini(lod, 1)]
			var t := float(k) / leaves
			dab(kit, "willow", p, axis * size * rng.randf_range(0.7, 1.2), size * 0.17,
				Color(clampf(tone + t * 0.3 - 0.15 + rng.randf_range(-0.15, 0.2), 0, 1), rng.randf(), 0, 0.9 * t), _dir(rng))
	# The painted mass of the crown: broad dabs that the thin shoots fringe.
	var mass: int = [70, 34, 16][lod]
	var broad: float = [0.16, 0.24, 0.42][lod]
	for i in mass:
		var d := _dir(rng)
		var p := head + Vector3(0, 0.85, 0) + d * Vector3(0.8, 0.62, 0.8) * rng.randf_range(0.35, 1.0)
		var axis := (p - head).normalized()
		dab(kit, "willow", p - axis * broad, axis * broad * rng.randf_range(2.2, 3.4), broad,
			Color(clampf(0.34 + d.y * 0.28 - d.x * 0.12 + rng.randf_range(-0.1, 0.1), 0, 1), rng.randf(), 0, 0.5), _dir(rng))
	# Grass about the foot.
	if lod == 0:
		tuft(kit, "grass", 34, 0.55, 0.03, 0.55, 0.5, variant)
	return kit


## A slender poplar: a bare stem and a narrow column of small leaves in clumps.
static func poplar(lod: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 1300 + variant * 29
	var height := 11.5 + variant * 1.2
	var bend := Vector3(rng.randf_range(-0.25, 0.25), 0, rng.randf_range(-0.25, 0.25))
	var at := func(t: float) -> Vector3:
		return bend * sin(t * 2.6) + Vector3(0, t * height, 0)
	var rows: int = [8, 4, 2][lod]
	for i in rows:
		var t0 := float(i) / rows
		var t1 := float(i + 1) / rows
		kit.tube("bark", at.call(t0), at.call(t1), lerpf(0.17, 0.02, t0), lerpf(0.17, 0.02, t1), [8, 6, 4][lod], Color.WHITE)
	var clumps: int = [95, 60, 22][lod]
	var per: int = [30, 8, 2][lod]
	var size: float = [0.17, 0.42, 1.05][lod]
	for i in clumps:
		var t := (i + rng.randf()) / clumps
		var h := lerpf(0.3, 1.0, t)
		var radius := 1.05 * pow(sin(clampf(t * 0.86 + 0.08, 0.0, 1.0) * PI), 0.7)
		var a := i * 2.4 + rng.randf()
		var mid: Vector3 = at.call(h) + Vector3(cos(a), 0, sin(a)) * radius * rng.randf_range(0.15, 0.95)
		var tone := rng.randf_range(0.2, 0.75) + (0.25 if cos(a) < -0.2 else 0.0)
		if lod == 0 and i % 2 == 0:
			blade(kit, "twig", at.call(h - 0.05), mid - at.call(h - 0.05), mid.distance_to(at.call(h - 0.05)), 0.018, -0.1, 2, Vector2.ZERO, 0.2, 0.5)
		# A dark heart to each clump, so that the column reads as painted mass.
		for k in [3, 1, 0][lod]:
			var heart := mid + _dir(rng) * 0.16
			var up := (Vector3(0, 1.0, 0) + _dir(rng) * 0.7).normalized()
			var big: float = [0.34, 0.75, 0.0][lod]
			dab(kit, "poplar", heart - up * big * 0.5, up * big, big * 0.55,
				Color(clampf(tone - 0.22, 0, 1), rng.randf(), 0, 0.3 * t + 0.1), _dir(rng))
		for k in per:
			var p := mid + Vector3(rng.randf_range(-0.28, 0.28), rng.randf_range(-0.3, 0.3), rng.randf_range(-0.28, 0.28))
			var axis := (Vector3(0, 0.6, 0) + _dir(rng)).normalized()
			dab(kit, "poplar", p - axis * size * 0.5, axis * size * rng.randf_range(0.7, 1.25), size * 0.46,
				Color(clampf(tone + rng.randf_range(-0.2, 0.2), 0, 1), rng.randf(), 0, 0.5 * t + 0.15), _dir(rng))
	return kit


## A rounded crown of dabs on a short stem: orchard, hedge and distant trees.
static func crown(lod: int, variant: int, radius := 2.4, stem := 2.2) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 1700 + variant * 11
	if stem > 0.0:
		kit.tube("bark", Vector3(0, -0.2, 0), Vector3(0, stem + radius * 0.5, 0), 0.19, 0.08, 6, Color.WHITE)
	var centre := Vector3(0, stem + radius * 0.75, 0)
	kit.blob("crown_core", centre, Vector3(radius, radius * 0.82, radius) * 0.28, 1, 0.45, rng, 0.5)
	var count: int = [1150, 220, 46][lod]
	var size: float = [0.23, 0.56, 1.2][lod] * radius / 2.4
	for i in count:
		var d := _dir(rng)
		var p := centre + d * Vector3(radius, radius * 0.85, radius) * rng.randf_range(0.7, 1.05)
		var tone := 0.45 + d.y * 0.45 - d.x * 0.15 + rng.randf_range(-0.18, 0.18)
		var axis := d.cross(_dir(rng)).normalized()
		dab(kit, "crown", p - axis * size * 0.6, axis * size * 1.2, size * 0.5,
			Color(clampf(tone, 0, 1), rng.randf(), 0, 0.12), (d + _dir(rng) * 0.6).normalized())
	return kit


## A mountain fir: a short stem and tiers of drooping dabs. lod 0 near, 1 far.
static func fir(lod: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 2100 + variant * 7
	var height := 6.0 + variant * 1.6
	kit.tube("bark", Vector3(0, -0.2, 0), Vector3(0, height * 0.9, 0), 0.2, 0.03, 5, Color.WHITE)
	var tiers: int = [13, 7][lod]
	var per: int = [30, 11][lod]
	for i in tiers:
		var t := float(i) / tiers
		var y := lerpf(0.8, height * 0.97, t)
		var reach := lerpf(1.9, 0.25, t) * rng.randf_range(0.85, 1.15)
		for k in per:
			var a := TAU * (k + rng.randf()) / per
			var out := Vector3(cos(a), 0, sin(a))
			var from := Vector3(0, y + rng.randf_range(-0.15, 0.35), 0) + out * reach * 0.12
			var axis := (out + Vector3(0, -0.42 + rng.randf_range(-0.12, 0.12), 0)).normalized() * reach * rng.randf_range(0.75, 1.1)
			var tone := 0.45 - out.x * 0.28 + t * 0.2 + rng.randf_range(-0.14, 0.14)
			dab(kit, "fir", from, axis, reach * ([0.3, 0.6][lod] as float), Color(clampf(tone, 0, 1), rng.randf(), 0, 0.05),
				(Vector3.UP + out * 0.4).normalized())
	dab(kit, "fir", Vector3(0, height * 0.9, 0), Vector3(0, height * 0.14, 0), 0.3, Color(0.6, 0.5, 0, 0.05), Vector3.BACK)
	return kit


## A weathered boulder, its sunny top paler; `size` is its half width.
static func boulder(variant: int, size: float, detail: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 2300 + variant * 5 + detail
	kit.blob("boulder", Vector3(0, size * 0.25, 0), Vector3(size, size * 0.68, size * 0.85), detail, 0.42, rng, 0.8)
	if detail > 0:
		kit.blob("boulder", Vector3(size * 0.8, size * 0.1, size * 0.4), Vector3(size, size * 0.8, size) * 0.42, detail - 1, 0.4, rng, 0.8)
	return kit


## A cow along x, level back and hanging head. pose 0 grazing, 1 head up and
## turned, 2 lying. Red-and-white or black-and-white by `variant`.
static func cow(variant: int, pose: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 60 + variant
	var hide := "cow_white" if variant == 0 else "cow_brown"
	var muzzle := "cow_black" if variant == 0 else "cow_white"
	var low := -0.5 if pose == 2 else 0.0
	var at := func(x: float, y: float, z: float) -> Vector3: return Vector3(x, y + low, z)
	# The barrel: a long square body, rounded at chest and rump.
	kit.box(hide, at.call(0.0, 1.05, 0.0), Vector3(1.45, 0.68, 0.68), Color.WHITE)
	kit.blob(hide, at.call(0.68, 1.04, 0.0), Vector3(0.36, 0.42, 0.35), 2, 0.03, rng, 0.82)
	kit.blob(hide, at.call(-0.68, 1.08, 0.0), Vector3(0.34, 0.36, 0.36), 2, 0.03, rng, 0.82)
	kit.blob(hide, at.call(0.0, 0.86, 0.0), Vector3(0.75, 0.34, 0.38), 2, 0.03, rng, 0.8)
	for z: float in [-0.26, 0.26]:
		kit.blob(hide, at.call(-0.66, 1.4, z), Vector3(0.13, 0.09, 0.1), 0, 0.0, rng, 0.9)
	var neck: Vector3 = at.call(0.82, 1.15, 0.0)
	var head: Vector3 = [Vector3(1.38, 0.42, 0.0), Vector3(1.28, 1.52 + low, 0.3), Vector3(1.3, 0.92, 0.12)][pose]
	kit.tube(hide, neck, head, 0.27, 0.14, 7, Color.WHITE)
	var nose := head + (Vector3(0.2, -0.3, 0.0) if pose == 0 else Vector3(0.24, -0.12, 0.2 if pose == 1 else 0.0))
	kit.tube(hide if variant == 1 else muzzle, head, nose, 0.17, 0.1, 7, Color.WHITE)
	kit.blob("cow_black", nose, Vector3(0.1, 0.08, 0.1), 0, 0.0, rng, 0.9)
	for z: float in [-0.2, 0.2]:
		kit.tube(hide, head + Vector3(0, 0.08, z * 0.4), head + Vector3(-0.08, 0.1, z), 0.06, 0.015, 4, Color.WHITE)
		kit.tube("cow_white", head + Vector3(0.02, 0.12, z * 0.3), head + Vector3(0.06, 0.26, z * 0.55), 0.025, 0.008, 4, Color.WHITE)
	if pose == 2:
		for z: float in [-0.38, 0.38]:
			kit.tube(hide, Vector3(0.45, 0.2, z), Vector3(0.95, 0.1, z), 0.14, 0.07, 5, Color.WHITE)
	else:
		for x: float in [-0.68, 0.62]:
			for z: float in [-0.23, 0.23]:
				var knee := Vector3(x + (0.05 if x < 0.0 else 0.0), 0.44, z)
				kit.tube(hide, Vector3(x, 0.92, z), knee, 0.14, 0.08, 5, Color.WHITE)
				kit.tube(hide, knee, Vector3(x + 0.03, 0.08, z), 0.075, 0.055, 5, Color.WHITE)
				kit.tube("cow_black", Vector3(x + 0.03, 0.08, z), Vector3(x + 0.04, 0.0, z), 0.07, 0.08, 5, Color.WHITE)
		kit.blob("cow_udder", at.call(-0.32, 0.6, 0.0), Vector3(0.24, 0.15, 0.2), 1, 0.0, rng, 0.85)
	kit.tube(hide, at.call(-0.99, 1.3, 0.0), at.call(-1.1, 0.55, 0.0), 0.04, 0.02, 4, Color.WHITE)
	kit.blob("cow_black", at.call(-1.1, 0.46, 0.0), Vector3(0.05, 0.13, 0.05), 0, 0.0, rng, 0.9)
	return kit


## A mountain pine creeping low: a mound of upturned branches. lod 0 near, 1 far.
static func dwarf_pine(lod: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 2500 + variant * 11
	var reach := 1.3 + variant * 0.35
	for i in [260, 60][lod]:
		var a := rng.randf() * TAU
		var r := sqrt(rng.randf()) * reach
		var out := Vector3(cos(a), 0, sin(a))
		var lift := (1.0 - pow(r / reach, 2.0)) * reach * 0.55
		var from := out * r * 0.8 + Vector3(0, lift * rng.randf_range(0.3, 1.0), 0)
		var axis := (out * 0.5 + Vector3(0, rng.randf_range(0.5, 1.2), 0)).normalized() * rng.randf_range(0.2, 0.36) * ([1.0, 1.9][lod] as float)
		var tone := clampf(0.3 + lift / reach - out.x * 0.2 + rng.randf_range(-0.15, 0.2), 0.0, 1.0)
		dab(kit, "fir", from, axis, ([0.17, 0.4][lod] as float), Color(tone, rng.randf(), 0, 0.1), (Vector3.UP + out * 0.6).normalized())
	return kit
