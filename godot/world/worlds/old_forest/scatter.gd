extends RefCounted
## The trees and what grows under them. Each method but the two kits is one job
## of World.plant_jobs.

const Kit := preload("../../kits/patterned/kit.gd")

const BARK := Color("#10262d")
const BOUGH := Color("#1b454a")
const CROWN := Color("#0c2129")
const CREST := 36.0  ## road height above which the rise looks out

var land: Landscape
var route: Route


func _init(p_land: Landscape) -> void:
	land = p_land
	route = land.route


## A dark clump of the far crown: a few broad flat leaves, seen from below.
static func _crown(kit: MeshKit, at: Vector3, r: float, rng: RandomNumberGenerator) -> void:
	for k in 8:
		var c := at + Vector3(rng.randf_range(-r, r), rng.randf_range(-r, r) * 0.45, rng.randf_range(-r, r))
		var turn := rng.randf() * TAU
		var u := Vector3(cos(turn), rng.randf_range(-0.2, 0.2), sin(turn)) * r * 0.62
		var v := Vector3(-sin(turn) * 0.45, 0.8, cos(turn) * 0.45) * r * 0.42
		# A rounded clump of nine sides, ragged at the edge.
		var rim: Array[Vector3] = []
		for i in 9:
			var a := TAU * i / 9.0
			rim.append(c + (u * cos(a) + v * sin(a)) * (1.0 if i % 2 == 0 else 0.72))
		for i in 9:
			Kit.face(kit, c, rim[i], rim[(i + 1) % 9], Vector3.UP, CROWN)


## A giant: 34 m and more of trunk, boughs from six metres up, its crown far
## overhead. `detail` 2 near, 1 middle, 0 far.
static func giant(variant: int, detail: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 700 + variant
	Kit.trunk(kit, 1.15, 36.0, [6, 8, 12][detail], BARK, Kit.BARK, rng, 2 + detail)
	var boughs: int = [3, 6, 9][detail]
	for i in boughs:
		var a := i * 2.4 + variant * 1.3
		var y := 7.6 + i * 17.0 / boughs + rng.randf_range(-0.8, 0.8)
		var dir := Vector3(cos(a), 0, sin(a))
		Kit.bough(kit, dir * 0.6 + Vector3(0, y, 0), dir, rng.randf_range(6.5, 9.5), [4, 7, 11][detail], BOUGH, rng)
	var crowns: int = [2, 4, 6][detail]
	for i in crowns:
		var a := i * 2.0
		_crown(kit, Vector3(cos(a) * 4.0, 22.0 + i * 2.2, sin(a) * 4.0), 4.5, rng)
	return kit


## A beech: a smooth pale trunk, thinner, that forks high up.
static func beech(variant: int, detail: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 720 + variant
	var pale := Color("#6c8478") if variant == 0 else Color("#5d756c")
	Kit.trunk(kit, 0.42, 22.0, 8 if detail > 0 else 5, pale, Kit.BEECH, rng, 3)
	for i in 2 + detail:
		var a := i * 2.2 + variant
		var from := Vector3(0, 8.0 + i * 2.6, 0)
		var to := from + Vector3(cos(a) * 3.4, 5.0, sin(a) * 3.4)
		var side := Vector3(-sin(a), 0, cos(a)) * 0.16
		Kit.panel(kit, from - side, from + side, to + side * 0.4, to - side * 0.4, Vector3(cos(a), -0.3, sin(a)), pale)
		_crown(kit, to + Vector3(0, 2.0, 0), 3.0, rng)
	_crown(kit, Vector3(0, 21.0, 0), 4.0, rng)
	return kit


func _beside(s: float, side: float, d: float) -> Vector3:
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.15
	return at


func _clear(at: Vector3, margin: float) -> bool:
	return route.nearest(at.x, at.z, margin + 2.0)[0] >= margin


func _tuft(p: Planting, colour: String, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.25, 0.75), 0, 0, 0)
	p.put("tuft_%s0" % colour, t, 24, 0.0, 34.0, tone)
	if p.rng.randf() < 0.5:
		p.put("tuft_%s1" % colour, t.scaled_local(Vector3.ONE * 1.35), 48, 34.0, 130.0, tone)


func _fir(p: Planting, at: Vector3, height: float) -> void:
	var t := p.xform(at, Vector3(height, height * p.rng.randf_range(0.9, 1.2), height), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0)
	p.put("fir0", t, 48, 0.0, 70.0, tone)
	p.put("fir1", t, 48, 70.0, 240.0, tone)
	if p.rng.randf() < 0.6:
		p.put("fir2", t.scaled_local(Vector3(1.25, 1.12, 1.25)), 192, 240.0, 1500.0, tone)


func _giant(p: Planting, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3(size, size * p.rng.randf_range(0.9, 1.15), size), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.4, 0.6), 0, 0, 0)
	p.put("giant0", t, 48, 0.0, 75.0, tone)
	p.put("giant1", t, 64, 75.0, 220.0, tone)
	p.put("giant2", t, 160, 220.0, 700.0, tone)


func _beech(p: Planting, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.35, 0.65), 0, 0, 0)
	p.put("beech0", t, 48, 0.0, 90.0, tone)
	p.put("beech1", t, 96, 90.0, 450.0, tone)


## The road's two borders: fountains of grass in drifts of colour.
func verges(p: Planting, half: int) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 1.0
		if int(here / 220.0) % 2 != half:
			continue
		var kind := route.scenery(here)
		for side: float in [-1.0, 1.0]:
			var drift := sin(here * 0.093 + side) + sin(here * 0.031 + side * 2.0)
			var colour := "coral" if drift > 1.1 else "gold" if drift > 0.3 else "olive" if drift > -0.6 else "green"
			if kind in ["hollow", "boulders"]:
				colour = "green" if drift < 0.9 else "olive"
			elif kind == "beeches":
				colour = "coral" if drift > 0.0 else "green"
			for i in roundi(2.0 * p.detail):
				var d := rng.randf_range(1.85, 3.2)
				_tuft(p, colour if rng.randf() < 0.65 else "green", _beside(here + rng.randf(), side, d),
					rng.randf_range(0.42, 0.66) * (1.0 if d < 2.5 else 1.3))
			# Now and then a great fountain at the very edge, to frame.
			if int(here) % 43 == (7 if side < 0.0 else 29):
				_tuft(p, "gold" if int(here / 43.0) % 3 == 0 else "green", _beside(here, side, 3.5), rng.randf_range(1.5, 2.0))
			# Ferns in beds, with bare floor between them.
			if sin(here * 0.11 + side * 3.0) + sin(here * 0.037) > 0.5 and rng.randf() < 0.8 * p.detail:
				var at := _beside(here + rng.randf(), side, 3.6 + pow(rng.randf(), 1.4) * 13.0)
				if _clear(at, 3.0):
					_tuft(p, "green" if rng.randf() < 0.9 else colour, at, rng.randf_range(0.8, 1.5))


## The trees that line the road, stretch by stretch.
func trees(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	var step := 0
	while s < route.length:
		var here := s
		s += 2.0
		step += 1
		var kind := route.scenery(here)
		for side: float in [-1.0, 1.0]:
			var turn := step + (3 if side > 0.0 else 0)
			match kind:
				"cathedral", "lanterns":
					# Two files of giants, staggered, a rhythm.
					if turn % 7 == 0:
						var at := _beside(here, side, rng.randf_range(5.6, 7.0))
						if _clear(at, 5.0):
							_giant(p, at, rng.randf_range(0.85, 1.15))
					if turn % 9 == 4:
						var at := _beside(here, side, rng.randf_range(14.0, 26.0))
						if _clear(at, 12.0):
							_giant(p, at, rng.randf_range(0.7, 1.1))
				"glade":
					# Open: young firs stood far back, flowers in the grass.
					if rng.randf() < 0.3:
						var at := _beside(here, side, rng.randf_range(14.0, 60.0))
						if _clear(at, 12.0):
							_fir(p, at, rng.randf_range(3.0, 12.0))
					for i in 2:
						if rng.randf() < 0.6:
							var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(3.5, 20.0))
							if _clear(at, 3.0):
								_tuft(p, "gold" if sin(here * 0.05 + side) > 0.0 else "coral", at, rng.randf_range(0.45, 0.8))
				"hollow":
					for i in 2:
						if rng.randf() < 0.3:
							var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(5.0, 24.0))
							if _clear(at, 4.2):
								_fir(p, at, rng.randf_range(4.0, 13.0))
					if turn % 31 == 0:
						var at := _beside(here, side, 6.5)
						if _clear(at, 5.0):
							_giant(p, at, rng.randf_range(0.8, 1.0))
				"beeches":
					if rng.randf() < 0.2:
						var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(4.2, 24.0))
						if _clear(at, 4.0):
							_beech(p, at, rng.randf_range(0.8, 1.2))
				"fallen", "boulders":
					if turn % 17 == 0:
						var at := _beside(here, side, rng.randf_range(6.0, 9.0))
						if _clear(at, 5.0):
							_giant(p, at, rng.randf_range(0.8, 1.1))
					if rng.randf() < (0.3 if kind == "boulders" else 0.08):
						var at := _beside(here + rng.randf() * 2.0, side, rng.randf_range(3.8, 18.0))
						if _clear(at, 3.4):
							p.put("rock", p.xform(at, Vector3.ONE * rng.randf_range(0.7, 3.4 if kind == "boulders" else 1.6),
								rng.randf() * TAU), 64, 0.0, 300.0, Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
					if rng.randf() < 0.07:
						var at := _beside(here, side, rng.randf_range(8.0, 24.0))
						if _clear(at, 7.0):
							_fir(p, at, rng.randf_range(6.0, 14.0))
				"rise":
					if side == land.open_side(here) and route.point(here).y > CREST:
						continue
					if turn % 21 == 0:
						var at := _beside(here, side, rng.randf_range(7.0, 11.0))
						if _clear(at, 6.0):
							_giant(p, at, rng.randf_range(0.8, 1.0))
					if rng.randf() < 0.08:
						var at := _beside(here, side, rng.randf_range(12.0, 40.0))
						if _clear(at, 10.0):
							_fir(p, at, rng.randf_range(4.0, 9.0))


## What the crest of the rise looks down on: the tops of the wood, crown
## against crown, out to where the mist takes them.
func canopy(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 9.0
		if route.scenery(here) != "rise" or route.point(here).y < CREST - 8.0:
			continue
		var side := land.open_side(here)
		var road := route.point(here).y
		var d := rng.randf_range(10.0, 16.0)
		while d < 260.0:
			var at := _beside(here + rng.randf() * 9.0, side, d + rng.randf_range(-4.0, 4.0))
			d += 11.0 + d * 0.03
			# No tip may stand up into the road's own height.
			var height := minf(rng.randf_range(10.0, 19.0), road - 4.0 - d * 0.02 - at.y)
			if height < 4.0 or not _clear(at, height * 0.45 + 3.0):
				continue
			p.put("crown", p.xform(at, Vector3(height * 1.3, height, height * 1.3), rng.randf() * TAU), 96, 0.0, 900.0,
				Color(rng.randf_range(0.3, 0.7), 0, 0, 0))


## The wood behind: giants and young firs over the whole land, thinner far from
## the road. One job per quarter of the map.
func depths(p: Planting, quarter: int) -> void:
	var rng := p.rng
	var area := p.area(250.0)
	var width := area.size.x / 4.0
	var x := area.position.x + width * quarter
	var end := x + width
	var n := FastNoiseLite.new()
	n.seed = 12
	n.frequency = 1.0 / 130.0
	while x < end:
		var z := area.position.y
		while z < area.end.y:
			var px := x + rng.randf_range(-6.0, 6.0)
			var pz := z + rng.randf_range(-6.0, 6.0)
			z += 16.0
			var near: float = route.nearest(px, pz, 70.0)[0]
			# Far from any road only every other tree: the mist takes the rest.
			if near < 27.0 or near >= 70.0 and rng.randf() > 0.4:
				continue
			var kind := route.scenery(route.nearest(px, pz, 70.0)[1]) if near < 70.0 else ""
			if kind == "glade" and near < 110.0:
				continue
			# Clearings, so that there are depths to look into.
			var thick := n.get_noise_2d(px, pz)
			if thick < -0.12:
				continue
			var at := Vector3(px, land.height(px, pz) - 0.4, pz)
			# Up on the rise only young firs that end below the road, on the
			# side that looks out, so that the eye passes over them.
			if near < 70.0 and kind == "rise":
				var n_at := route.nearest(px, pz, 70.0)
				var road := route.point(n_at[1]).y
				if road > CREST and n_at[2] == land.open_side(n_at[1]):
					var height := minf(rng.randf_range(5.0, 12.0), road - 3.0 - at.y)
					if height > 3.0:
						_fir(p, at, height)
					continue
			if thick > 0.22 and near < 120.0:
				_giant(p, at, rng.randf_range(0.6, 1.0))
			else:
				_fir(p, at, rng.randf_range(7.0, 17.0))
		x += 14.0
