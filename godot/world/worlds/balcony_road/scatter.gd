extends RefCounted
## What grows where. Each method is one job of World.plant_jobs: it reads the
## land and the cliffs and writes only its own Planting.

const Land := preload("land.gd")
const Cliffs := preload("cliffs.gd")

var land: Land
var cliffs: Cliffs
var route: Route


func _init(p_land: Land, p_cliffs: Cliffs) -> void:
	land = p_land
	cliffs = p_cliffs
	route = land.route


func _plant(p: Planting, kind: String, at: Vector3, size: float, range_end: float, cell := 32) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU), cell, 0.0, range_end,
		Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0))


func _shrub(p: Planting, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0)
	p.put("shrub0", t, 32, 0.0, 70.0, tone)
	p.put("shrub1", t, 48, 70.0, 480.0, tone)


func _fir(p: Planting, at: Vector3, height: float) -> void:
	var t := p.xform(at, Vector3(height, height * p.rng.randf_range(0.9, 1.15), height), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.25, 0.75), 0, 0, 0)
	p.put("fir0", t, 64, 0.0, 130.0, tone)
	p.put("fir1", t, 64, 130.0, 470.0, tone)
	p.put("fir2", t, 256, 470.0, 6000.0, tone)


## The road's two edges: a thick ribbon of grass, flowers and low bushes.
func verges(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		if land.in_mark("tunnel", s, 1.0) or land.over_water(route.point(s)):
			s += 1.0
			continue
		var view := land.open_side(s)
		# Flowers come in drifts of one colour.
		var drift := sin(s * 0.061) + sin(s * 0.023 + 2.0)
		var flower := "flower_cream" if drift > 0.4 else "flower_orange" if sin(s * 0.017) > 0.0 else "flower_coral"
		for side: float in [-1.0, 1.0]:
			var wall_side := side != view
			if land.in_mark("waterfall", s, -3.0) and wall_side:
				continue
			var here := route.point(s + rng.randf())
			var right := route.right(s) * side
			var ter := land.terrace(s, side)
			for i in roundi((3.0 if wall_side else 2.0) * p.detail):
				var d := rng.randf_range(1.85, 2.75 if wall_side else 2.5)
				_plant(p, "tuft" if rng.randf() < 0.6 else "tuft_dark", here + right * d + Vector3(0, -0.14, 0),
					rng.randf_range(0.22, 0.48) * (1.2 if wall_side else 0.9), 85.0)
			if rng.randf() < (0.75 if drift > -0.3 else 0.3) * p.detail:
				_plant(p, flower, here + right * rng.randf_range(1.9, 2.7) + Vector3(0, -0.1, 0), rng.randf_range(0.32, 0.55), 100.0)
			if wall_side and rng.randf() < lerpf(0.42, 0.06, land.graded(s)):
				_shrub(p, here + right * rng.randf_range(2.5, 3.1) + Vector3(0, -0.15, 0), rng.randf_range(0.6, 1.25))
			elif not wall_side and rng.randf() < 0.07:
				_shrub(p, here + right * rng.randf_range(2.7, 3.0) + Vector3(0, -0.4, 0), rng.randf_range(0.5, 0.9))
			if wall_side and rng.randf() < 0.025:
				_plant(p, "boulder", here + right * rng.randf_range(2.5, 2.9) + Vector3(0, -0.1, 0), rng.randf_range(0.5, 1.3), 200.0, 64)
			# Level ground beside the chapel and the seat is meadow.
			if ter > 1.0:
				for i in int(ter * 0.6):
					_plant(p, "tuft" if rng.randf() < 0.8 else flower, here + right * rng.randf_range(2.5, 2.5 + ter) + Vector3(0, -0.14, 0),
						rng.randf_range(0.3, 0.5), 80.0)
		s += 1.0


## Ledges, crests and the drop: bushes on the rock, firs on top and clinging below.
func faces(p: Planting) -> void:
	var rng := p.rng
	for i in cliffs.columns() - 1:
		var s := cliffs.column_s(i)
		if land.in_mark("tunnel", s, 8.0) or land.graded(s) > 0.6:
			continue
		var view := land.open_side(s)
		for k in 2:
			var side := -1.0 if k == 0 else 1.0
			var a: PackedVector2Array = cliffs.walls[k][i]
			var b: PackedVector2Array = cliffs.walls[k][i + 1]
			var on := func(row: float, t: float) -> Vector3:
				var n := int(row)
				var f := row - n
				return cliffs.point(s, side, a[n].lerp(a[n + 1], f)).lerp(cliffs.point(cliffs.column_s(i + 1), side, b[n].lerp(b[n + 1], f)), t)
			var tall := a[5].y
			var wet := land.in_mark("waterfall", s, 6.0) and side != view
			if tall > 2.5 and not wet:
				# Bushes rooted low in the face, where the rider sees them go by.
				if rng.randf() < 0.3:
					_shrub(p, on.call(rng.randf_range(0.5, 0.9), rng.randf()), rng.randf_range(0.8, 1.7))
				# On the ledge.
				for n in 3:
					if rng.randf() < 0.45:
						_shrub(p, on.call(1.5 + rng.randf_range(-0.3, 0.4), rng.randf()), rng.randf_range(0.9, 2.3))
				for n in 4:
					if rng.randf() < 0.5:
						_plant(p, "tuft" if rng.randf() < 0.75 else "flower_cream", on.call(1.0 + rng.randf(), rng.randf()), rng.randf_range(0.4, 0.8), 110.0)
				# Here and there in a crack of the upper face.
				for n in 2:
					if rng.randf() < 0.3:
						_shrub(p, on.call(3.0 + rng.randf(), rng.randf()), rng.randf_range(1.0, 2.2))
				if rng.randf() < 0.14 and tall > 7.0:
					_fir(p, on.call(3.0, rng.randf()), rng.randf_range(2.5, 5.0))
			# A low side that looks out has no face to grow on.
			if side == view and tall < 1.5:
				tall = 0.0
			elif tall > 6.0 and not wet:
				# Greenery spilling from the cracks.
				for n in 2:
					if rng.randf() < 0.35:
						var at: Vector3 = on.call(rng.randf_range(2.6, 4.4), rng.randf())
						var clump := rng.randf_range(0.6, 1.3)
						_shrub(p, at, clump)
						_plant(p, "tuft_dark", at + Vector3(0, -0.2, 0), clump * 0.9, 120.0)
						if rng.randf() < 0.4:
							_plant(p, "flower_cream" if rng.randf() < 0.6 else "flower_orange", at, clump * 0.8, 120.0)
			# The crest: a fringe against the sky.
			if side != view or tall > 1.5:
				for n in 2:
					if rng.randf() < 0.55:
						_shrub(p, on.call(5.0 + rng.randf() * 0.6, rng.randf()), rng.randf_range(1.2, 2.6))
				if tall > 6.0 and rng.randf() < (0.7 if sin(s * 0.043) + sin(s * 0.011 + k) > 0.0 else 0.18):
					for n in rng.randi_range(1, 3):
						_fir(p, on.call(5.2 + rng.randf() * 1.3, rng.randf()) + Vector3(0, -0.6, 0), rng.randf_range(4.0, 9.0))
			# Down the drop.
			var c: PackedVector2Array = cliffs.skirts[k][i]
			var down := func(row: float) -> Vector3:
				var n := mini(int(row), 3)
				return cliffs.point(s + rng.randf() * Cliffs.STEP, side, c[n].lerp(c[n + 1], row - n))
			for n in 3:
				if rng.randf() < 0.35:
					_shrub(p, down.call(rng.randf_range(1.5, 3.9)), rng.randf_range(0.6, 1.3))
			if rng.randf() < 0.3 and c[4].y < -9.0:
				_fir(p, down.call(rng.randf_range(2.8, 3.8)) + Vector3(0, -0.5, 0), rng.randf_range(3.0, 6.0))


## A spot `d` metres from the centre line, on the ground.
func _beside(s: float, side: float, d: float) -> Vector3:
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.25
	return at


## Clear of the road's other stretches and of the river.
func _clear(at: Vector3, margin: float) -> bool:
	return not land.over_water(at) and route.nearest(at.x, at.z, margin + 2.0)[0] >= margin


## What lines the road where it runs on the ground: each stretch has its own
## planting, so that the rider can tell where on the lap he is. `half` splits
## the work in two jobs.
func roadsides(p: Planting, half: int) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 3.0
		if land.graded(here) < 0.5 or int(here / 3.0) % 2 != half:
			continue
		var zone := land.zone(here)
		for side: float in [-1.0, 1.0]:
			var uphill := side < 0.0
			match zone:
				"head":
					if rng.randf() < 0.45:
						var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(5.0, 45.0))
						if _clear(at, 4.0):
							_plant(p, "boulder", at, rng.randf_range(0.8, 5.0), 420.0, 64)
					if rng.randf() < 0.3:
						var at := _beside(here, side, rng.randf_range(10.0, 60.0))
						if _clear(at, 8.0):
							_fir(p, at, rng.randf_range(4.0, 11.0))
				"meadow_north", "meadow_south", "village", "return":
					# Firs on the rising ground on the way home.
					if zone == "return" and uphill:
						for i in 2:
							var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(10.0, 42.0))
							if _clear(at, 8.0) and sin(here * 0.04) + rng.randf() > 0.1:
								_fir(p, at, rng.randf_range(6.0, 13.0))
					# Drifts of flowers over the grass.
					var drift := sin(here * 0.043 + side) + sin(here * 0.017)
					var kind := "flower_cream" if drift > 0.5 else "flower_coral" if drift < -0.6 else "flower_orange"
					for i in 7:
						var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(3.4, 24.0))
						if _clear(at, 3.2):
							_plant(p, kind if rng.randf() < 0.45 and absf(drift) > 0.25 else "tuft", at, rng.randf_range(0.4, 0.75), 90.0)
				"forest":
					# A wall of firs, broken on the valley side into windows.
					var window := not uphill and sin(here * 0.031) > 0.45
					for i in 3:
						if window or rng.randf() > 0.75:
							continue
						var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(5.5 + i * 8.0, 13.0 + i * 9.0))
						if _clear(at, 5.0):
							_fir(p, at, rng.randf_range(8.0, 17.0) * (0.7 if i == 0 else 1.0))
					for i in 3:
						var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(3.0, 7.0))
						if _clear(at, 2.8):
							if rng.randf() < 0.4:
								_shrub(p, at, rng.randf_range(0.7, 1.8))
							else:
								_plant(p, "tuft_dark", at, rng.randf_range(0.6, 1.3), 100.0)
				"shelf":
					if uphill:
						if rng.randf() < 0.35:
							var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(5.0, 16.0))
							if _clear(at, 4.5):
								_plant(p, "boulder", at, rng.randf_range(1.5, 6.0), 600.0, 64)
						for i in 2:
							if rng.randf() < 0.5:
								var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(9.0, 34.0))
								if _clear(at, 7.0):
									_fir(p, at, rng.randf_range(5.0, 12.0))
					else:
						for i in 3:
							var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(3.0, 10.0))
							if _clear(at, 2.8):
								_plant(p, "tuft" if rng.randf() < 0.8 else "flower_cream", at, rng.randf_range(0.35, 0.7), 90.0)
				"pasture":
					# Stands of firs with open grazing between them.
					if sin(here * 0.026 + side * 2.2) > 0.35:
						for i in 2:
							var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(11.0, 38.0))
							if _clear(at, 9.0):
								_fir(p, at, rng.randf_range(7.0, 14.0))
					elif rng.randf() < 0.1:
						var at := _beside(here, side, rng.randf_range(6.0, 18.0))
						if _clear(at, 5.0):
							_plant(p, "boulder", at, rng.randf_range(0.8, 2.2), 300.0, 64)
		# The open stretches: copses on the rising ground, walls between the
		# pastures, hay, so that no slope is a bare sheet.
		if zone in ["head", "meadow_north", "meadow_south", "pasture", "village"]:
			for side: float in [-1.0, 1.0]:
				var clump := sin(here * 0.037 + side * 1.7) + sin(here * 0.0131 + side)
				if clump > 0.45 and rng.randf() < 0.8:
					var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(16.0, 62.0))
					if _clear(at, 9.0):
						if clump > 1.2:
							_fir(p, at, rng.randf_range(6.0, 12.0))
						else:
							p.put("tree", p.xform(at, Vector3.ONE * rng.randf_range(4.5, 8.0), rng.randf() * TAU), 128, 0.0, 1500.0,
								Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
				for i in 4:
					var at := _beside(here + rng.randf() * 6.0, side, rng.randf_range(8.0, 40.0))
					if rng.randf() < 0.6 and _clear(at, 4.0):
						_shrub(p, at, rng.randf_range(0.6, 1.9))
				# A dry wall running up from the road now and then.
				if int(here / 3.0) % 37 == (0 if side < 0.0 else 18):
					for k in 14:
						var at := _beside(here + k * 0.7, side, 5.0 + k * 3.0)
						var across := route.right(here) * side
						if _clear(at, 3.0):
							p.put("wall", p.xform(at + Vector3(0, 0.3, 0), Vector3.ONE, atan2(-across.z, across.x)), 96, 0.0, 420.0,
								Color(0.5, 0, 0, 0))
		# Fences, rows of poplars and orchards.
		for side: float in [-1.0, 1.0]:
			var f := route.forward(here)
			if zone in ["meadow_north", "pasture"] or zone == "meadow_south" and side < 0.0:
				var at := _beside(here, side, 3.7)
				if _clear(at, 3.3):
					p.put("fence", p.xform(at + Vector3(0, 0.2, 0), Vector3.ONE, atan2(-f.z, f.x)), 64, 0.0, 260.0,
						Color(0.5, 0, 0, 0))
			# Far enough apart and back from the road to read as a row of trees, with
			# the valley between their trunks, not as a curtain.
			if zone == "return" and int(here / 3.0) % 5 == 0 and int(here / 90.0) % 3 != 2:
				var at := _beside(here, side, 10.5)
				if _clear(at, 9.0):
					p.put("poplar0", p.xform(at, Vector3.ONE * rng.randf_range(8.5, 10.5), rng.randf() * TAU), 128, 0.0, 2500.0,
						Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
			if zone == "meadow_south" and side > 0.0 and int(here / 3.0) % 4 < 2:
				for row in 3:
					var at := _beside(here, side, 9.0 + row * 8.5)
					if _clear(at, 7.0):
						p.put("tree", p.xform(at, Vector3.ONE * rng.randf_range(4.2, 5.2), rng.randf() * TAU), 128, 0.0, 1500.0,
							Color(rng.randf_range(0.3, 0.7), 0, 0, 0))


## Forest and scattered firs on the slopes, in three bands of the valley.
func woods(p: Planting, band: int) -> void:
	var rng := p.rng
	var spans: Array = [[-900.0, -450.0, 9.0], [-450.0, 250.0, 9.5], [250.0, 1150.0, 13.0]]
	var x0: float = spans[band][0]
	var x1: float = spans[band][1]
	var step: float = spans[band][2]
	var z := 700.0
	while z > -5400.0:
		var x := x0
		while x < x1:
			var px := x + rng.randf_range(-0.45, 0.45) * step
			var pz := z + rng.randf_range(-0.45, 0.45) * step
			x += step
			var wood := land.woodness(px, pz)
			if wood < 0.5 and rng.randf() > 0.035:
				continue
			if absf(px - land.river_x(pz)) < Land.FLOOR_HALF + 10.0:
				continue
			var near: float = route.nearest(px, pz, 60.0)[0]
			if near < 24.0:
				continue
			var y := land.height(px, pz)
			if y < land.floor_level(pz) + 8.0 or y > 330.0 + 80.0 * sin(px * 0.013 + pz * 0.008):
				continue
			var height := rng.randf_range(7.0, 13.0)
			# Never a tree below the road that reaches up into the view.
			if near < 90.0:
				var road := route.point(route.nearest(px, pz, 90.0)[1]).y
				if y < road - 2.0:
					height = minf(height, road - 3.0 - y)
					if height < 3.0:
						continue
			_fir(p, Vector3(px, y - 0.6, pz), height)
		z -= step


## The floor: groves of tiny firs, poplars by the river, orchard trees.
func floor_of_valley(p: Planting) -> void:
	var rng := p.rng
	var z := 600.0
	while z > -5400.0:
		var rx := land.river_x(z)
		var base := land.floor_level(z)
		# Poplars in rows along stretches of the bank.
		for side: float in [-1.0, 1.0]:
			if sin(z * 0.0123 + side * 2.0) > 0.35:
				var at := Vector3(rx + side * rng.randf_range(23.0, 26.0), 0, z)
				at.y = land.height(at.x, at.z) - 0.3
				if route.nearest(at.x, at.z, 16.0)[0] < 12.0:
					continue
				p.put("poplar0", p.xform(at, Vector3.ONE * rng.randf_range(10.0, 16.0), rng.randf() * TAU), 256, 0.0, 4000.0,
					Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
		# Groves and lone trees over the fields.
		if rng.randf() < 0.55:
			var cx := rx + rng.randf_range(28.0, 210.0) * (1.0 if rng.randf() < 0.5 else -1.0)
			var kind := rng.randf()
			for i in rng.randi_range(1, 9):
				var at := Vector3(cx + rng.randf_range(-14.0, 14.0), 0, z + rng.randf_range(-14.0, 14.0))
				if absf(at.x - rx) < 24.0 or route.nearest(at.x, at.z, 40.0)[0] < 30.0:
					continue
				at.y = land.height(at.x, at.z) - 0.4
				if kind < 0.7:
					_fir(p, at, rng.randf_range(6.0, 11.0))
				else:
					p.put("tree", p.xform(at, Vector3.ONE * rng.randf_range(6.0, 9.0), rng.randf() * TAU), 256, 0.0, 4000.0,
						Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
		z -= 11.0


## The pale guard stones between the rider and the drop.
func stones(p: Planting) -> void:
	var s := 2.0
	while s < route.length:
		if not (land.in_mark("tunnel", s, 2.0) or land.in_mark("gallery", s) or land.in_mark("waterfall", s, 2.0)
				or land.over_water(route.point(s))):
			var side := land.open_side(s)
			# Where the road itself leaves no drop, no stones.
			if land.drop_at(s, side) > 2.0:
				var at := route.point(s) + route.right(s) * side * 2.02 + Vector3(0, -0.08, 0)
				_plant(p, "stone", at, p.rng.randf_range(0.92, 1.08), 420.0, 64)
		s += 4.6
