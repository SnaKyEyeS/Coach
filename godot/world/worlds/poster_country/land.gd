extends Landscape
## The poster's rolling ground: round knolls stand inside the bends, so that the
## road goes behind them and comes out again.

const KNOLL := 48.0  ## from the road to a knoll's top, m
const REACH := 44.0  ## radius of its foot, m


func _init(r: Route, p_rules: Dictionary) -> void:
	super(r, p_rules)
	if not restored:
		_raise_knolls()


func takes_snapshot() -> bool:
	return true


func _raise_knolls() -> void:
	var last := -200.0
	var s := 80.0
	while s < route.length - 80.0:
		var here := s
		s += 10.0
		var turn := route.forward(here - 40.0).signed_angle_to(route.forward(here + 40.0), Vector3.UP)
		if absf(turn) < 0.2 or here - last < 140.0 or route.scenery(here) in ["village", "avenue"]:
			continue
		last = here
		# Inside a left turn (positive about up) is on the left.
		var side := -1.0 if turn > 0.0 else 1.0
		var top := route.point(here) + route.right(here) * side * KNOLL
		var rise := 5.0 + 4.0 * fposmod(here * 0.0137, 1.0)
		var reach := ceili(REACH / GRID)
		var ci := roundi((top.x - origin.x) / GRID)
		var cj := roundi((top.z - origin.y) / GRID)
		for j in range(maxi(cj - reach, 0), mini(cj + reach + 1, size.y)):
			for i in range(maxi(ci - reach, 0), mini(ci + reach + 1, size.x)):
				var x := origin.x + i * GRID
				var z := origin.y + j * GRID
				var t := 1.0 - smoothstep(0.0, REACH, Vector2(x - top.x, z - top.z).length())
				var near: float = route.nearest(x, z, 30.0)[0]
				var k := j * size.x + i
				_base[k] = maxf(_base[k], lerpf(_base[k], route.point(here).y + rise, t * smoothstep(12.0, 28.0, near)))
