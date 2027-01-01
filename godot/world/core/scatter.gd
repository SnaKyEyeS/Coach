extends RefCounted
## What the scatter rules of several worlds do alike: a spot beside the road,
## whether it is clear of the road, and the plants put at several levels of
## detail. A world's scatter.gd extends this.

var route: Route
var _ground: Landscape
var _sink := 0.0  ## m a plant beside the road is set into the ground
var _tuft_far := 0.0  ## m the far level of _tuft() is drawn to
## How _fir() puts a fir: the most it is stretched upwards (from 0.9), its tones
## [from, to], the cell of the two near levels, where they end (near, mid) and
## the far one (far), its cell, and the share and scale of the firs that have
## one.
var _fir_spec := {}


func _init(land: Landscape) -> void:
	_ground = land
	route = land.route


## A spot `d` metres off the centre line, on the ground.
func _beside(s: float, side: float, d: float) -> Vector3:
	var at := route.point(s) + route.right(s) * side * d
	at.y = _ground.height(at.x, at.z) - _sink
	return at


## Clear of the road's other stretches by `margin` metres.
func _clear(at: Vector3, margin: float) -> bool:
	return route.nearest(at.x, at.z, margin + 2.0)[0] >= margin


## One plant of one level of detail, drawn up to `far`, toned at random.
func _put(p: Planting, kind: String, at: Vector3, size: float, cell: int, far: float, yaw := NAN) -> void:
	p.put(kind, p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU if is_nan(yaw) else yaw), cell, 0.0, far,
		Color(p.rng.randf_range(0.3, 0.7), 0, 0, 0))


## A tuft of grass in one of the patterned kit's colours, in two levels.
func _tuft(p: Planting, colour: String, at: Vector3, size: float) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(0.25, 0.75), 0, 0, 0)
	p.put("tuft_%s0" % colour, t, 24, 0.0, 34.0, tone)
	# The far level is every other tuft, drawn larger.
	if p.rng.randf() < 0.5:
		p.put("tuft_%s1" % colour, t.scaled_local(Vector3.ONE * 1.35), 48, 34.0, _tuft_far, tone)


## A fir in three levels of detail.
func _fir(p: Planting, at: Vector3, height: float) -> void:
	var k := _fir_spec
	var t := p.xform(at, Vector3(height, height * p.rng.randf_range(0.9, k.stretch), height), p.rng.randf() * TAU)
	var tone := Color(p.rng.randf_range(k.tones[0], k.tones[1]), 0, 0, 0)
	p.put("fir0", t, k.cell, 0.0, k.near, tone)
	p.put("fir1", t, k.cell, k.near, k.mid, tone)
	if k.share >= 1.0 or p.rng.randf() < k.share:
		p.put("fir2", t.scaled_local(k.far_scale), k.far_cell, k.mid, k.far, tone)
