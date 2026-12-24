extends RefCounted
## What grows where. Each method is one job of World.plant_jobs.

const Kit := preload("../../kits/poster/kit.gd")

const AVENUE_STEP := 14.0  ## also the road's painted shadow bars

var land: Landscape
var route: Route


func _init(p_land: Landscape) -> void:
	land = p_land
	route = land.route


## A great head of seeds on a stalk, turned to the west.
static func sunflower(variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 150 + variant
	for i in 5:
		var base := Vector3(rng.randf_range(-0.5, 0.5), 0, rng.randf_range(-0.5, 0.5))
		var head := base + Vector3(0, rng.randf_range(0.75, 1.0), 0)
		kit.box(Kit.S, base.lerp(head, 0.5), Vector3(0.05, head.y, 0.05), Color("#4f6b3c"))
		var petals := PackedVector2Array()
		var heart := PackedVector2Array()
		for k in 12:
			var a := TAU * k / 12.0
			petals.append(Vector2(cos(a), sin(a)) * (0.2 if k % 2 == 0 else 0.13))
			heart.append(Vector2(cos(a), sin(a)) * 0.07)
		Kit.flat(kit, head, petals, Color("#f4bd3f"), false)
		Kit.flat(kit, head, heart, Color("#5a3a34"), true)
		for f: float in [-1.0, 1.0]:
			Kit.face(kit, base + Vector3(0, head.y * 0.35, 0), base + Vector3(0.32 * f, head.y * 0.5, 0.1 * f),
				base + Vector3(0.05 * f, head.y * 0.55, 0), Vector3.UP, Color("#557a43"))
	return kit


## A clump of ripe corn, 1 high: upright stalks, each with its ear, so that a
## field reads as one even block of gold.
static func corn(variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 160 + variant
	for i in 22:
		var at := Vector3(rng.randf_range(-0.8, 0.8), 0, rng.randf_range(-0.8, 0.8))
		var top := at + Vector3(rng.randf_range(-0.08, 0.08), rng.randf_range(0.72, 0.92), rng.randf_range(-0.08, 0.08))
		var turn := rng.randf() * PI
		var side := Vector3(cos(turn), 0, sin(turn)) * 0.05
		var out := Vector3(-side.z, 0, side.x)
		Kit.face(kit, at - side, top, at + side, out, Color("#c2913f"))
		Kit.face(kit, top - side * 1.1, top + Vector3(0, 0.2, 0), top + side * 1.1, out,
			Color("#f4cd6a") if i % 3 else Color("#e3ad4c"))
		Kit.face(kit, top - side * 1.1, top + side * 1.1, top - Vector3(0, 0.07, 0), out, Color("#e3ad4c"))
	return kit


## A round bale lying on the stubble, 1 across.
static func bale() -> MeshKit:
	var kit := MeshKit.new()
	var n := 10
	for i in n:
		var a := TAU * i / n
		var b := TAU * (i + 1) / n
		var p := Vector3(0, 0.5 + sin(a) * 0.5, cos(a) * 0.5)
		var q := Vector3(0, 0.5 + sin(b) * 0.5, cos(b) * 0.5)
		var x := Vector3(0.45, 0, 0)
		Kit.panel(kit, p - x, p + x, q + x, q - x, (p + q) * 0.5 - Vector3(0, 0.5, 0), Color("#dfa94a"))
		for f: float in [-1.0, 1.0]:
			Kit.face(kit, Vector3(0.45 * f, 0.5, 0), p + x * f, q + x * f, Vector3(f, 0, 0), Color("#c0883c"))
			Kit.face(kit, Vector3(0.46 * f, 0.5, 0), Vector3(0.46 * f, 0.5, 0).lerp(p + x * f, 0.55),
				Vector3(0.46 * f, 0.5, 0).lerp(q + x * f, 0.55), Vector3(f, 0, 0), Color("#e8bb5e"))
	return kit


## Sheaves stood against one another, 1 high.
static func stook() -> MeshKit:
	var kit := MeshKit.new()
	for i in 5:
		var a := TAU * i / 5.0
		var foot := Vector3(cos(a), 0, sin(a)) * 0.34
		Kit.cone(kit, foot * 0.7, 0.24, 0.75, 6, Color("#d9a648"))
		Kit.cone(kit, foot * 0.25 + Vector3(0, 0.6, 0), 0.16, 0.42, 5, Color("#f0c768"))
	return kit


func _beside(s: float, side: float, d: float) -> Vector3:
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.2
	return at


func _clear(at: Vector3, margin: float) -> bool:
	return route.nearest(at.x, at.z, margin + 2.0)[0] >= margin


func _put(p: Planting, kind: String, at: Vector3, size: float, cell: int, far: float, yaw := NAN) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU if is_nan(yaw) else yaw), cell, 0.0, far,
		Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0))


func _shrub(p: Planting, at: Vector3, size: float, far := 700.0) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0)
	p.put("shrub0", t, 48, 0.0, 80.0, tone)
	p.put("shrub1", t, 96, 80.0, far, tone)


## The road's two edges: grass, flowers in drifts, a few low bushes.
func verges(p: Planting, half: int) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 1.0
		if int(here / 240.0) % 2 != half:
			continue
		var drift := sin(here * 0.061) + sin(here * 0.023 + 2.0)
		var flower := "flower_cream" if drift > 0.5 else "flower_orange" if sin(here * 0.017) > 0.0 else "flower_coral"
		for side: float in [-1.0, 1.0]:
			for i in roundi(2.0 * p.detail):
				_put(p, "tuft" if rng.randf() < 0.55 else "tuft_dark", _beside(here + rng.randf(), side, rng.randf_range(1.8, 2.8)),
					rng.randf_range(0.24, 0.52), 32, 90.0)
			if rng.randf() < (0.55 if drift > -0.2 else 0.12) * p.detail:
				_put(p, flower, _beside(here + rng.randf(), side, rng.randf_range(1.9, 3.1)), rng.randf_range(0.32, 0.55), 32, 100.0)
			# Bushes heaped dark at the edge, in knots.
			if sin(here * 0.047 + side * 1.3) + sin(here * 0.013) > 1.15 and rng.randf() < 0.3:
				var at := _beside(here + rng.randf(), side, rng.randf_range(3.3, 4.6))
				if _clear(at, 3.0):
					_shrub(p, at, rng.randf_range(0.8, 1.9), 500.0)
			if rng.randf() < 0.55 * p.detail:
				var at := _beside(here + rng.randf(), side, 3.0 + pow(rng.randf(), 1.5) * 12.0)
				if _clear(at, 2.9):
					_put(p, "tuft_dark" if rng.randf() < 0.75 else "tuft", at, rng.randf_range(0.4, 0.9), 48, 90.0)


## What lines the road, stretch by stretch: each with its own planting, so
## that the rider can tell where on the lap he is.
func roadside(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	var step := 0
	while s < route.length:
		var here := s
		s += 2.0
		step += 1
		var kind := route.scenery(here)
		var f := route.forward(here)
		var along := atan2(-f.z, f.x)
		for side: float in [-1.0, 1.0]:
			match kind:
				"avenue":
					# Tall poplars at the bars' own spacing, bushes heaped between.
					if step % 7 == 0:
						_put(p, "poplar0", _beside(here, side, 6.0), rng.randf_range(11.0, 14.0), 128, 2500.0)
					if rng.randf() < 0.06:
						_shrub(p, _beside(here, side, rng.randf_range(4.2, 8.0)), rng.randf_range(1.2, 2.4))
				"alley":
					# Broad crowns in a close file.
					if step % 7 == 0:
						_put(p, "tree", _beside(here, side, 5.6), rng.randf_range(7.5, 9.0), 128, 1500.0)
				"village":
					# Garden walls, hollyhocks and clipped bushes along the street.
					if step % 2 == 0 and int(here / 40.0) % 3 != 1:
						var at := _beside(here, side, 4.3)
						p.put("wall", p.xform(at + Vector3(0, 0.15, 0), Vector3.ONE, along), 64, 0.0, 300.0, Color(0.5, 0, 0, 0))
					if rng.randf() < 0.3:
						_put(p, "flower_coral" if rng.randf() < 0.6 else "flower_cream", _beside(here, side, rng.randf_range(3.4, 3.9)),
							rng.randf_range(0.8, 1.3), 48, 140.0)
					if rng.randf() < 0.14:
						_shrub(p, _beside(here, side, rng.randf_range(5.0, 7.5)), rng.randf_range(1.0, 2.2))
					if rng.randf() < 0.05:
						_put(p, "poplar0", _beside(here, side, rng.randf_range(16.0, 30.0)), rng.randf_range(9.0, 12.0), 128, 2500.0)
				"wheat":
					# Standing corn to the verge, and the sky.
					for i in 14:
						var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(5.0, 24.0))
						if _clear(at, 4.0):
							_put(p, "corn", at, rng.randf_range(0.6, 0.85), 48, 110.0)
					# A hedge running back over the field now and then.
					if step % 55 == (0 if side < 0.0 else 27):
						for k in 16:
							var at := _beside(here + k * 2.5, side, 8.0 + k * 5.0)
							if _clear(at, 6.0):
								_shrub(p, at, rng.randf_range(1.8, 3.2), 1500.0)
					if step % 40 == 0 and rng.randf() < 0.5:
						_put(p, "tree", _beside(here, side, rng.randf_range(18.0, 40.0)), rng.randf_range(6.0, 9.0), 128, 2500.0)
				"orchard":
					# Ranks of little trees, running back from the road.
					if step % 3 == 0 and int(here / 170.0) % 5 != 4:
						for row in 6:
							var at := _beside(here, side, 5.8 + row * 6.0)
							if _clear(at, 5.0):
								_put(p, "fruit", at, rng.randf_range(3.2, 3.9), 96, 700.0)
				"windmills":
					if step % 2 == 0:
						var at := _beside(here, side, 3.7)
						p.put("fence", p.xform(at + Vector3(0, 0.15, 0), Vector3.ONE, along), 64, 0.0, 260.0, Color(0.5, 0, 0, 0))
					if rng.randf() < 0.05:
						_put(p, "stook", _beside(here, side, rng.randf_range(6.0, 30.0)), rng.randf_range(1.6, 2.2), 64, 400.0)
				"sunflowers":
					# A sea of heads on the sunny side, vines in ruled rows on
					# the other.
					if side < 0.0:
						for i in 5:
							var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(4.0, 24.0))
							if _clear(at, 3.4):
								_put(p, "sunflower", at, rng.randf_range(1.1, 1.45), 48, 160.0, 0.3)
					else:
						for row in 7:
							var at := _beside(here, side, 4.5 + row * 3.6)
							if _clear(at, 3.4):
								_put(p, "vine", at, rng.randf_range(0.8, 1.05), 64, 320.0)
				"copses":
					# A wood's edge that closes in and opens again, one side at a time.
					var close := sin(here * 0.019 + side * 2.0) + sin(here * 0.0071)
					if close > 0.3:
						for i in 2:
							if rng.randf() < 0.5:
								var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(6.0, 26.0))
								if _clear(at, 5.0):
									_put(p, "tree", at, rng.randf_range(5.5, 10.0), 96, 1500.0)
						if rng.randf() < 0.25:
							_shrub(p, _beside(here, side, rng.randf_range(3.6, 6.5)), rng.randf_range(0.9, 2.0))
				"farm":
					if rng.randf() < 0.07:
						var at := _beside(here, side, rng.randf_range(6.0, 45.0))
						if _clear(at, 5.0):
							_put(p, "bale", at, rng.randf_range(1.5, 1.9), 64, 700.0)
					if step % 9 == 0 and side > 0.0 and int(here / 260.0) % 2 == 0:
						_put(p, "poplar0", _beside(here, side, 9.0), rng.randf_range(8.0, 10.0), 128, 2500.0)


## The country beyond: hedgerows along the fields, files of poplars, groves,
## bales on the stubble. One job per quarter of the map.
func country(p: Planting, quarter: int) -> void:
	var rng := p.rng
	var area := p.area(500.0)
	var width := area.size.x / 4.0
	var x0 := area.position.x + width * quarter
	for i in 300:
		var at := Vector2(x0 + rng.randf() * width, area.position.y + rng.randf() * area.size.y)
		var turn := rng.randf() * TAU
		var dir := Vector2(cos(turn), sin(turn))
		var kind := rng.randf()
		var count := rng.randi_range(8, 30) if kind < 0.75 else rng.randi_range(4, 12)
		for k in count:
			var q := at + dir * k * (6.0 if kind < 0.55 else 9.0)
			if kind >= 0.75:
				q = at + Vector2(rng.randf_range(-22.0, 22.0), rng.randf_range(-22.0, 22.0))
			var near: float = route.nearest(q.x, q.y, 60.0)[0]
			# The roadside belongs to its stretch.
			if near < 48.0:
				continue
			var spot := Vector3(q.x, land.height(q.x, q.y) - 0.3, q.y)
			if kind < 0.55:
				_shrub(p, spot, rng.randf_range(2.2, 4.2), 2600.0)
			elif kind < 0.75:
				_put(p, "poplar0", spot, rng.randf_range(9.0, 13.0), 256, 3500.0)
			else:
				_put(p, "tree", spot, rng.randf_range(6.0, 11.0), 256, 3000.0)
