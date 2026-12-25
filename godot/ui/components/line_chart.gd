class_name LineChart
extends Control
## Lines over one stretch of time: shaded bands behind, series scaled by the
## ranges the core gives. A gap in the data (null) breaks the line.

var bands: Array = []  # [from, to] as shares of the width
var series: Array = []  # {values, low, high, colour, area}
## The lines stay this far under the top: room for words laid over the chart.
var headroom := 10.0


func _init() -> void:
	custom_minimum_size = Vector2(100, 200)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func _draw() -> void:
	var base := size.y - 10.0
	for band in bands:
		draw_rect(Rect2(size.x * band[0], 0, size.x * (band[1] - band[0]), base), Color(Tokens.c("text"), 0.06))
	for line in series:
		for run in _runs(line, base):
			if run.size() < 2:
				continue
			if line.get("area", false):
				var fill := Color(line.colour, 0.28)
				for i in run.size() - 1:
					var a: Vector2 = run[i]
					var b: Vector2 = run[i + 1]
					var quad := PackedVector2Array([Vector2(a.x, base), a, b, Vector2(b.x, base)])
					if a.y < base - 0.5 or b.y < base - 0.5:
						draw_primitive(quad, PackedColorArray([fill, fill, fill, fill]), PackedVector2Array())
			draw_polyline(run, line.colour, 1.5, true)
	draw_line(Vector2(0, base + 0.5), Vector2(size.x, base + 0.5), Tokens.c("line_strong"), 1.0)


func _runs(line: Dictionary, base: float) -> Array:
	var values: Array = line.values
	var span := maxf(float(line.high) - float(line.low), 1.0)
	var runs := []
	var run := PackedVector2Array()
	for i in values.size():
		if values[i] == null:
			runs.append(run)
			run = PackedVector2Array()
			continue
		var share := clampf((float(values[i]) - float(line.low)) / span, 0.0, 1.0)
		run.append(Vector2(size.x * i / maxf(values.size() - 1, 1.0), base - share * (base - headroom)))
	runs.append(run)
	return runs
