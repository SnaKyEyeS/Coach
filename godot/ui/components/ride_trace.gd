extends Control
## A small chart of a ride: its power as a filled area in the colours of the
## zones, its heart rate as a line over it. No axes and no numbers: the core has
## already made both into shares of the height. Without a trace it is the room the
## chart will take.

var _points: Array[CoreTypes.TracePoint] = []


func _init(trace: CoreTypes.RideTrace, high: float) -> void:
	if trace:
		_points = trace.points
	name = "RideTrace"
	custom_minimum_size = Vector2(40, high)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _draw() -> void:
	if _points.is_empty():
		return
	var step := size.x / _points.size()
	var beats := PackedVector2Array()
	for i in _points.size():
		var point := _points[i]
		if point.power != null:
			var high := size.y * clampf(float(point.power), 0.0, 1.0)
			var colour: Color = Tokens.c("muted") if point.zone == null else Tokens.zone(int(point.zone))
			draw_rect(Rect2(i * step, size.y - high, step, high), Color(colour, 0.7))
		if point.heart_rate != null:
			beats.append(Vector2((i + 0.5) * step,
				size.y * (1.0 - clampf(float(point.heart_rate), 0.0, 1.0))))
		else:
			_line(beats)
			beats = PackedVector2Array()
	_line(beats)


## A stretch of heart rate without a gap.
func _line(points: PackedVector2Array) -> void:
	if points.size() > 1:
		draw_polyline(points, Tokens.c("heart"), 1.5, true)
