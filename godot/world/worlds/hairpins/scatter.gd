extends RefCounted
## What grows where. Each method is one job of World.plant_jobs.

const Land := preload("land.gd")

## Each leg's own ground, foot to top: the colour of its verges, of the meadow
## beside them, the stone of its cuttings, what stands on it.
const LEGS := [
	{"verge": "gold", "meadow": "gold", "rock": "", "trees": 0.0, "wall": true, "boulders": 0.0},
	{"verge": "olive", "meadow": "olive", "rock": "crag_warm", "trees": 0.9, "larch": true, "wall": false, "boulders": 0.0},
	{"verge": "green", "meadow": "green", "rock": "crag", "trees": 1.0, "wall": true, "boulders": 0.0},
	{"verge": "coral", "meadow": "coral", "rock": "", "trees": 0.0, "wall": false, "boulders": 0.15},
	{"verge": "olive", "meadow": "gold", "rock": "crag_warm", "trees": 0.0, "wall": true, "boulders": 0.7},
	{"verge": "green", "meadow": "green", "rock": "crag_pale", "trees": 0.0, "wall": false, "boulders": 0.25},
	{"verge": "coral", "meadow": "olive", "rock": "crag_pale", "trees": 0.0, "wall": false, "boulders": 0.35},
	{"verge": "gold", "meadow": "green", "rock": "crag", "trees": 0.12, "wall": true, "boulders": 0.5},
]

var land: Land
var route: Route


func _init(p_land: Land) -> void:
	land = p_land
	route = land.route


## A spot `d` metres off the centre line, on the ground.
func _beside(s: float, side: float, d: float) -> Vector3:
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.12
	return at


func _clear(at: Vector3, margin: float) -> bool:
	return route.nearest(at.x, at.z, margin + 2.0)[0] >= margin


func _tuft(p: Planting, colour: String, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.25, 0.75), 0, 0, 0)
	p.put("tuft_%s0" % colour, t, 24, 0.0, 34.0, tone)
	# The far level is every other tuft, drawn larger.
	if p.rng.randf() < 0.5:
		p.put("tuft_%s1" % colour, t.scaled_local(Vector3.ONE * 1.35), 48, 34.0, 150.0, tone)


func _fir(p: Planting, at: Vector3, height: float) -> void:
	var t := p.xform(at, Vector3(height, height * p.rng.randf_range(0.9, 1.15), height), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0)
	p.put("fir0", t, 64, 0.0, 80.0, tone)
	p.put("fir1", t, 64, 80.0, 380.0, tone)
	if p.rng.randf() < 0.55:
		p.put("fir2", t.scaled_local(Vector3(1.25, 1.12, 1.25)), 192, 380.0, 3600.0, tone)


func _larch(p: Planting, at: Vector3, height: float) -> void:
	var t := p.xform(at, Vector3(height * 0.9, height, height * 0.9), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0)
	p.put("larch0", t, 64, 0.0, 80.0, tone)
	p.put("larch1", t, 64, 80.0, 380.0, tone)
	p.put("larch2", t, 192, 380.0, 3600.0, tone)


## The road's two borders: fountains of grass in bands of colour.
func verges(p: Planting, half: int) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 1.0
		if int(here / 220.0) % 2 != half:
			continue
		for side: float in [-1.0, 1.0]:
			# Colours in drifts, a few metres of each.
			var drift := sin(here * 0.093 + side) + sin(here * 0.031 + side * 2.0)
			var colour := "coral" if drift > 1.0 else "gold" if drift > 0.1 else "olive" if drift > -0.8 else "green"
			var leg := land.leg_of(here)
			var meadow := "green"
			# The way down is in flower, in longer drifts of one colour.
			if route.scenery(here) in ["descent", "floor"]:
				meadow = "gold" if sin(here * 0.012 + side) > 0.3 else "coral" if sin(here * 0.0071 + 2.0 * side) > 0.55 else "olive"
				colour = meadow if drift > -0.9 else "green"
			if leg >= 0:
				colour = LEGS[leg].verge if drift > -0.9 else "green"
				meadow = LEGS[leg].meadow
			for i in roundi(2.0 * p.detail):
				var d := rng.randf_range(1.85, 3.3)
				var c := colour if rng.randf() < 0.7 else "green"
				_tuft(p, c, _beside(here + rng.randf(), side, d), rng.randf_range(0.42, 0.68) * (1.0 if d < 2.5 else 1.3))
			# Meadow beyond the borders, thinning outwards.
			for i in 1:
				if rng.randf() < 0.65 * p.detail:
					var d := 3.6 + pow(rng.randf(), 1.6) * 20.0
					var at := _beside(here + rng.randf(), side, d)
					if _clear(at, 3.2):
						_tuft(p, meadow if rng.randf() < 0.75 else "green", at, rng.randf_range(0.45, 1.0))


## Framing firs along the flat, and the posts that keep time on the climb.
func roadside(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 5.0
		var kind := route.scenery(here)
		for side: float in [-1.0, 1.0]:
			if kind in ["approach", "wood", "larch", "floor"]:
				# Clusters that close in and open again.
				var close := sin(here * 0.021 + side * 1.7) + sin(here * 0.0073)
				if close > (0.6 if kind == "approach" or kind == "floor" else -0.2):
					var at := _beside(here + rng.randf() * 4.0, side, rng.randf_range(11.0, 19.0))
					if _clear(at, 10.0):
						_fir(p, at, rng.randf_range(8.0, 17.0))
		if kind in ["hairpins", "col", "descent"]:
			var view := land.open_side(here)
			# The uphill side: bedded rock cut into, and small firs above it.
			var up := -view if view != 0.0 else -1.0
			var cut := sin(here * 0.047) + sin(here * 0.0131 + 2.0)
			var leg := land.leg_of(here)
			var ground: Dictionary = LEGS[leg] if leg >= 0 else {"rock": "crag_pale", "trees": 0.3, "wall": true, "boulders": 0.0}
			var stone: String = ground.rock
			for i in 2 if stone != "" else 0:
				var at := _beside(here + rng.randf() * 5.0, up, rng.randf_range(3.6, 5.0))
				if cut > -0.2 and _clear(at, 3.5):
					var f := route.forward(here)
					p.put(stone, p.xform(at, Vector3(rng.randf_range(2.4, 3.6), rng.randf_range(0.9, 2.2), rng.randf_range(1.6, 2.4)),
						atan2(-f.z, f.x) + rng.randf_range(-0.25, 0.25)), 96, 0.0, 420.0, Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
			# Its trees, thick on the wooded legs; they open again before the
			# turn, so that the leg's mark is seen.
			var wooded: float = ground.trees
			if rng.randf() < wooded and sin(here * 0.029 + 1.0) > (-0.6 if wooded > 0.5 else 0.45):
				for i in 3 if wooded > 0.5 else 1:
					var at := _beside(here + rng.randf() * 5.0, up, rng.randf_range(6.0, 30.0))
					if _clear(at, 5.5):
						if ground.has("larch"):
							_larch(p, at, rng.randf_range(5.0, 11.0))
						else:
							_fir(p, at, rng.randf_range(5.0, 12.0))
			# Below the road, a few crowns that frame the drop.
			if wooded > 0.5 and view != 0.0 and fposmod(here, 110.0) < 20.0:
				var at := _beside(here + rng.randf() * 5.0, view, rng.randf_range(9.0, 14.0))
				if _clear(at, 7.0):
					var top := route.point(here).y + rng.randf_range(4.0, 7.0)
					if ground.has("larch"):
						_larch(p, at, top - at.y)
					else:
						_fir(p, at, top - at.y)
			if rng.randf() < ground.boulders:
				var at := _beside(here + rng.randf() * 5.0, up, rng.randf_range(4.5, 18.0))
				if _clear(at, 4.0):
					p.put("rock", p.xform(at, Vector3.ONE * rng.randf_range(1.2, 4.0), rng.randf() * TAU), 96, 0.0, 420.0,
						Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
			# The downhill side: a low wall of stones with gaps, along the edge.
			if view != 0.0 and ground.wall:
				for i in 3:
					var s2 := here + i * 1.66
					if fposmod(s2, 41.0) > 7.0:
						var f := route.forward(s2)
						p.put("wall", p.xform(_beside(s2, view, 2.3) + Vector3(0, 0.05, 0), Vector3.ONE, atan2(-f.z, f.x)),
							64, 0.0, 380.0, Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
		if kind in ["hairpins", "col", "descent"] and int(here / 5.0) % 6 == 0:
			var side := land.open_side(here)
			if side != 0.0:
				p.put("marker", p.xform(_beside(here, side, 2.0), Vector3.ONE, 0.0), 64, 0.0, 450.0)


## Stands of firs over the land, in rows that follow the levels: one job per
## quarter of the map.
func stands(p: Planting, quarter: int) -> void:
	var rng := p.rng
	var area := p.area(30.0)
	var n := FastNoiseLite.new()
	n.seed = 9
	n.frequency = 1.0 / 210.0
	var x0 := area.position.x + area.size.x * quarter / 4.0
	var x := x0
	while x < x0 + area.size.x / 4.0:
		var z := area.position.y
		while z < area.end.y:
			var px := x + rng.randf_range(-2.0, 2.0)
			var pz := z + rng.randf_range(-3.5, 3.5)
			z += 10.5
			var y := land.height(px, pz)
			var wood := n.get_noise_2d(px, pz)
			if wood < 0.04 and rng.randf() > (0.035 if y < 90.0 else 0.008):
				continue
			if y > 330.0 + 60.0 * n.get_noise_2d(pz, px):
				continue
			var near: float = route.nearest(px, pz, 70.0)[0]
			# On the flank the trees keep back: the road must read from below.
			if near < (13.0 if y < 75.0 else 34.0):
				continue
			var height := rng.randf_range(6.0, 13.0)
			if near < 70.0:
				# Never a tree below the road that stands up into the view.
				var road := route.point(route.nearest(px, pz, 70.0)[1]).y
				if y < road - 3.0:
					height = minf(height, road - 2.0 - y)
					if height < 3.0:
						continue
			_fir(p, Vector3(px, y - 0.5, pz), height)
		x += 10.0


## Bedded boulders: by the road high up, and strewn under the col.
func rocks(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		var here := s
		s += 6.0
		var high := smoothstep(150.0, 380.0, route.point(here).y)
		for side: float in [-1.0, 1.0]:
			if rng.randf() < 0.08 + 0.5 * high:
				var d := rng.randf_range(3.6, 9.0 + 20.0 * high)
				var at := _beside(here + rng.randf() * 6.0, side, d)
				if _clear(at, 3.4):
					p.put("rock", p.xform(at, Vector3.ONE * rng.randf_range(0.5, 1.0 + d * 0.16), rng.randf() * TAU),
						96, 0.0, 420.0, Color(rng.randf_range(0.3, 0.7), 0, 0, 0))
