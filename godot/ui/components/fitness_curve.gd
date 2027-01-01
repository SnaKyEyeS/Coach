extends Control
## Fitness and fatigue over a few weeks, without axes: the core gives the days
## and what the bottom and the top of the room stand for. The last day of fitness
## is marked.

var _curve: CoreTypes.FitnessCurve


func _init(curve: CoreTypes.FitnessCurve, high := 44.0) -> void:
	_curve = curve
	name = "FitnessCurve"
	custom_minimum_size = Vector2(40, high)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _draw() -> void:
	var fitness := _points(_curve.fitness)
	var fatigue := _points(_curve.fatigue)
	if fitness.size() < 2:
		return
	draw_polyline(fatigue, Tokens.c("muted"), 1.0, true)
	draw_polyline(fitness, Tokens.c("accent"), 2.0, true)
	draw_circle(fitness[fitness.size() - 1], 3.0, Tokens.c("accent"), true, -1.0, true)


func _points(values: Array) -> PackedVector2Array:
	var span := maxf(_curve.high - _curve.low, 1.0)
	var points := PackedVector2Array()
	for i in values.size():
		var share := (float(values[i]) - _curve.low) / span
		points.append(Vector2(3.0 + (size.x - 6.0) * i / maxf(values.size() - 1, 1.0),
			size.y - 3.0 - share * (size.y - 6.0)))
	return points
