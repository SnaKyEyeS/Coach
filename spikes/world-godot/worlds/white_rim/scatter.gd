extends RefCounted
## What lies and grows: rock at the foot of every cut face and along the outer
## edge of the shelves, slabs on the White Rim's lip, and on the open ground
## blackbrush, grass, yucca and juniper, sparse and evenly spaced.

const Land := preload("land.gd")
const Shelf := preload("shelf.gd")

var land: Land
var route: Route


func _init(l: Land) -> void:
	land = l
	route = l.route


## Whether (x, z) is ground a plant could stand on; its height, or NAN.
func _ground(x: float, z: float, road_y: float) -> float:
	var y := land.height(x, z)
	if absf(y - road_y) > 12.0 or absf(land.height(x, z + 1.0) - land.height(x, z - 1.0)) > 0.9:
		return NAN
	if road_y < 100.0 and z > land.edge_z(x) - 3.5:
		return NAN
	return y


func _put(p: Planting, kind: String, at: Vector3, size: Vector3, cell: int, end: float) -> void:
	var rng := p.rng
	p.put(kind, p.xform(at, size, rng.randf() * TAU), cell, 0.0, end, Color(rng.randf(), 0, 0))


func plant(p: Planting) -> void:
	_shelves(p)
	_open(p)
	_lip(p)
	_brink(p)
	_talus(p)


## What has fallen from the cliffs: blocks and stones up their talus, the small
## ones seen only at hand, and here and there a bush.
func _talus(p: Planting) -> void:
	var spots: Array = []
	Shelf.cliffs(land, spots)
	var rng := p.rng
	for spot: Array in spots:
		var at: Vector3 = spot[0]
		var size: float = spot[1]
		if not p.clear_of_road(at, 2.1):
			continue
		if size < 0.0:
			_put(p, p.pick(["blackbrush", "blackbrush", "silver", "grass"]), at, Vector3.ONE * -size, 48, 150.0)
			continue
		var kind := "talus" if size >= 0.9 else ("rubble" if size >= 0.3 else "grit")
		var lean := Vector3(rng.randf_range(-0.5, 0.5), 0.0, rng.randf_range(-0.5, 0.5))
		var shape := Vector3(size, size * rng.randf_range(0.3, 0.75), size * rng.randf_range(0.55, 0.9))
		var reach: float = {"talus": 520.0, "rubble": 180.0, "grit": 70.0}[kind]
		p.put(kind, p.xform(at, shape, rng.randf() * TAU, lean), 64, 0.0, reach, Color(rng.randf(), 0, 0))


func _shelves(p: Planting) -> void:
	var rng := p.rng
	var s := 0.0
	while s < route.length:
		s += rng.randf_range(1.4, 3.6)
		var here := route.point(s)
		var right := route.right(s)
		for side: float in [-1.0, 1.0]:
			# Grass and brush crowd the edges of the track on the open ground.
			if (here.y < 55.0 or here.y > Land.TOP - 6.0) and rng.randf() < 0.55:
				var e := here + right * side * rng.randf_range(2.1, 4.0)
				var h := _ground(e.x, e.z, here.y)
				if not is_nan(h) and p.clear_of_road(e, 1.9):
					var kind: String = p.pick(["grass", "grass", "blackbrush", "silver", "pebble"])
					_put(p, kind, Vector3(e.x, h - 0.03, e.z), Vector3.ONE * rng.randf_range(0.22, 0.5) * (1.7 if kind == "silver" or kind == "blackbrush" else 1.0), 48, 130.0)
			var d := rng.randf_range(2.3, 4.6)
			var q := here + right * side * d
			var y := land.height(q.x, q.z)
			if absf(y - here.y) > 0.9 or not p.clear_of_road(q, 2.1):
				continue
			# Rubble heaps where the road is against a face.
			var out := here + right * side * (d + 4.0)
			var against := land.height(out.x, out.z) > here.y + 3.0
			var roll := rng.randf()
			if against and roll < 0.75:
				var size := rng.randf_range(0.25, 1.0) * (2.2 if roll < 0.06 else 1.0)
				_put(p, "block", Vector3(q.x, y - 0.05, q.z), Vector3.ONE * size, 64, 260.0)
				for i in 3:
					var near := q + Vector3(rng.randf_range(-1.2, 1.2), 0, rng.randf_range(-1.2, 1.2))
					if p.clear_of_road(near, 2.0):
						_put(p, "pebble", Vector3(near.x, y - 0.03, near.z), Vector3.ONE * rng.randf_range(0.12, 0.4), 48, 90.0)
			elif roll < 0.3:
				_put(p, "pebble", Vector3(q.x, y - 0.04, q.z), Vector3.ONE * rng.randf_range(0.15, 0.7), 48, 140.0)
			elif roll > 0.94:
				_put(p, "blackbrush", Vector3(q.x, y, q.z), Vector3.ONE * rng.randf_range(0.5, 1.0), 48, 200.0)


## The bench and the mesa, out from the road in three belts.
func _open(p: Planting) -> void:
	var rng := p.rng
	# [from, to, m of road per plant, cell, drawn to]
	for belt: Array in [[2.4, 24.0, 0.3, 48, 220.0], [24.0, 80.0, 0.55, 64, 420.0], [80.0, 420.0, 0.7, 192, 1100.0]]:
		var s := 0.0
		while s < route.length:
			s += belt[2] * rng.randf_range(0.6, 1.4)
			var here := route.point(s)
			if absf(here.y - Land.TOP) > 6.0 and here.y > 52.0:
				continue
			var side := 1.0 if rng.randf() < 0.5 else -1.0
			var d := rng.randf_range(belt[0], belt[1])
			var q := here + route.right(s) * side * d
			if not p.clear_of_road(q, 2.2):
				continue
			var y := _ground(q.x, q.z, here.y)
			if is_nan(y):
				continue
			var at := Vector3(q.x, y - 0.04, q.z)
			var roll := rng.randf()
			var far: bool = belt[1] > 100.0
			if roll < 0.34:
				_put(p, "brush_far" if far else "blackbrush", at, Vector3.ONE * rng.randf_range(0.7, 1.8), belt[3], belt[4])
			elif roll < 0.5:
				_put(p, "brush_far" if far else "silver", at, Vector3.ONE * rng.randf_range(0.7, 1.6), belt[3], belt[4])
			elif roll < 0.72 and not far:
				_put(p, "grass", at, Vector3.ONE * rng.randf_range(0.25, 0.5), belt[3], minf(belt[4], 160.0))
			elif roll < 0.76 and not far:
				_put(p, "yucca", at, Vector3.ONE * rng.randf_range(0.6, 1.15), belt[3], belt[4])
			elif roll < 0.79 and d > 6.0:
				var tall := rng.randf_range(2.0, 4.2) * (1.0 if here.y > 300.0 else 0.75)
				_put(p, "juniper", at, Vector3.ONE * tall, belt[3], belt[4] * 1.6)
			elif roll < 0.93:
				_put(p, "block_far" if far else "block", at, Vector3.ONE * rng.randf_range(0.2, 1.1) * (2.5 if far else 1.0),
					belt[3], belt[4])


## The mesa's own edge: broken caprock and a few junipers looking over it.
func _brink(p: Planting) -> void:
	var rng := p.rng
	var x := -2400.0
	while x < -250.0:
		x += rng.randf_range(3.0, 11.0)
		var z := land.rim_z(x) - rng.randf_range(0.5, 7.0)
		var q := Vector3(x, Land.TOP - 0.3, z)
		if not p.clear_of_road(q, 3.0):
			continue
		if rng.randf() < 0.12:
			_put(p, "juniper", q, Vector3.ONE * rng.randf_range(2.0, 3.6), 64, 500.0)
		else:
			_put(p, "block", q, Vector3.ONE * rng.randf_range(0.6, 3.2), 64, 500.0)


## Slabs broken off the lip, some hanging over.
func _lip(p: Planting) -> void:
	var rng := p.rng
	var x := -1500.0
	while x < 2350.0:
		x += rng.randf_range(1.2, 4.5)
		var by: float = land.bench_road(x)[0]
		var z := land.edge_z(x) - rng.randf_range(-0.2, 1.8)
		var y := minf(by, 3.0) - 0.22
		var q := Vector3(x, y, z)
		if not p.clear_of_road(q, 2.6):
			continue
		var size := rng.randf_range(0.8, 4.2)
		p.put("pale", p.xform(q, Vector3(size, rng.randf_range(0.5, 1.5), size * rng.randf_range(0.6, 1.0)),
			rng.randf() * TAU), 64, 0.0, 500.0, Color(rng.randf(), 0, 0))
