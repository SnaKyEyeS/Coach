extends Landscape
## The shared land with the bank and the canopy looked up in tables made once,
## by the metre. They are asked for at every plant and every ground vertex, and
## each asking read the route's scenery nine times over: on an 11 km route that
## was most of the time the plants took to place.

var _walls: Array[PackedFloat32Array] = []  ## by side (left, right), before smoothing
var _roof := PackedFloat32Array()


func _init(r: Route, p_rules: Dictionary) -> void:
	super(r, p_rules)
	var n := ceili(route.length) + 1
	var walls: Array[PackedFloat32Array] = [PackedFloat32Array(), PackedFloat32Array()]
	var roof := PackedFloat32Array()
	roof.resize(n)
	walls[0].resize(n)
	walls[1].resize(n)
	for i in n:
		var open := open_side(i)
		var high: float = rules.banks.get(route.scenery(i), rules.bank)
		walls[0][i] = high if open != -1.0 else 0.0
		walls[1][i] = high if open != 1.0 else 0.0
		roof[i] = rules.canopy.get(route.scenery(i), 0.0)
	_walls = walls
	_roof = roof


func takes_snapshot() -> bool:
	return true  # the tables are made from the route, not kept


func bank(s: float, side: float) -> float:
	if _walls.is_empty():
		return super(s, side)
	var table := _walls[0 if side < 0.0 else 1]
	var h := 0.0
	# Over 72 m, so that a bank rises and sinks instead of starting.
	for k in range(-4, 5):
		h += table[int(clampf(s + k * 9.0, 0.0, route.length - 1.0))]
	h /= 9.0
	return h * (1.0 + 0.35 * _noise.get_noise_2d(s * 6.0, side * 300.0))


func canopy(s: float) -> float:
	if _roof.is_empty():
		return super(s)
	# Route.weighted over the table: the same nine places, looked up.
	var v := 0.0
	for k in 9:
		var at := s + (k - 4) * 70.0 / 8.0
		at = fposmod(at, route.length) if route.loop else clampf(at, 0.0, route.length - 1.0)
		v += _roof[int(at)] / 9.0
	return v
