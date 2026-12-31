extends Control
## The full fitness chart: fitness and fatigue above, and under them form over
## the bands of its zones, coloured by the zone it is in. Ahead of today, dotted,
## where the followed plans lead. The days, figures, marks and words are the
## core's; this places them.

## The room for the figures of the axes, and for the zones' names.
const LEFT := 36.0
const RIGHT := 84.0
## Above the upper panel, between the two, and under the lower.
const HEAD := 18.0
const GAP := 26.0
const FOOT := 22.0
## The upper panel's share of the two.
const UPPER := 0.55
## The least between two zones' names.
const NAME_STEP := 13.0
## Between the dots of what is to come.
const DOT_STEP := 5.0

var _chart: CoreTypes.FitnessChart
var _period: CoreTypes.ChartPeriod


func _init(chart: CoreTypes.FitnessChart, period: int, high: float) -> void:
	_chart = chart
	_period = chart.periods[period]
	name = "FitnessPlot"
	custom_minimum_size = Vector2(320, high)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func _x(at: float) -> float:
	var places := maxf(_period.last - _period.first, 1.0)
	return LEFT + (at - _period.first) / places * (size.x - LEFT - RIGHT)


func _y(rect: Rect2, value: float, low: float, high: float) -> float:
	return rect.end.y - (value - low) / maxf(high - low, 1.0) * rect.size.y


func _draw() -> void:
	var tall := size.y - HEAD - GAP - FOOT
	var upper := Rect2(LEFT, HEAD, size.x - LEFT - RIGHT, roundf(tall * UPPER))
	var lower := Rect2(LEFT, upper.end.y + GAP, upper.size.x, size.y - FOOT - upper.end.y - GAP)
	_bands(lower)
	if _chart.forecast != null:
		for panel: Rect2 in [upper, lower]:
			var from := _x(_chart.today)
			draw_rect(Rect2(from, panel.position.y, panel.end.x - from, panel.size.y),
				Color(Tokens.c("text"), 0.035))
	_load_panel(upper)
	_form_panel(lower)
	_today(upper, lower)
	_months(lower)


func _axis(rect: Rect2, value: float, low: float, high: float, text: String) -> void:
	var y := roundf(_y(rect, value, low, high)) + 0.5
	draw_line(Vector2(rect.position.x, y), Vector2(rect.end.x, y), Tokens.c("line"), 1.0)
	Draw.text(self, Vector2(rect.position.x - 8, y + 4), text, Tokens.size("tiny"), Tokens.c("muted"),
		"regular", HORIZONTAL_ALIGNMENT_RIGHT)


## The line of a value a day, from the place `from` on, as far as it is shown.
func _days(rect: Rect2, from: int, values: Array) -> PackedVector2Array:
	var points := PackedVector2Array()
	for i in values.size():
		if from + i >= _period.first and from + i <= _period.last:
			points.append(Vector2(_x(from + i), _y(rect, float(values[i]), 0.0, _period.load_high)))
	return points


func _load_panel(rect: Rect2) -> void:
	for mark in _period.load_marks:
		_axis(rect, mark.value, 0.0, _period.load_high, mark.label)
	_line(_days(rect, 0, _chart.fatigue), Tokens.c("muted"), 1.0)
	_line(_days(rect, 0, _chart.fitness), Tokens.c("accent"), 2.0)
	var ahead := _chart.forecast
	if ahead != null:
		_dotted(_days(rect, ahead.start, ahead.fatigue), Tokens.c("muted"), 1.0)
		_dotted(_days(rect, ahead.start, ahead.fitness), Tokens.c("accent"), 1.5)
		for goal in _period.goals:
			var x := roundf(_x(goal.at)) + 0.5
			draw_line(Vector2(x, rect.position.y), Vector2(x, rect.end.y), Tokens.c("good"), 1.0)
			var wide := Draw.width(goal.text, Tokens.size("tiny"))
			Draw.text(self, Vector2(maxf(rect.position.x + 4, x - 6 - wide), rect.end.y - 8), goal.text,
				Tokens.size("tiny"), Tokens.c("good"))
	var last := _days(rect, 0, _chart.fitness)
	if not last.is_empty():
		draw_circle(last[last.size() - 1], 3.5, Tokens.c("accent"), true, -1.0, true)


func _bands(rect: Rect2) -> void:
	# Highest first: a name whose band is thin makes room under the one above.
	var above := -INF
	for zone in _chart.zones:
		var low: float = _period.form_low if zone.from == null else float(zone.from)
		var high: float = _period.form_high if zone.to == null else float(zone.to)
		var top := _y(rect, high, _period.form_low, _period.form_high)
		var bottom := _y(rect, low, _period.form_low, _period.form_high)
		draw_rect(Rect2(rect.position.x, top, rect.size.x, bottom - top),
			Color(Tokens.c(zone.colour), Tokens.FORM_BAND_ALPHA))
		above = maxf((top + bottom) / 2.0 + 4, above + NAME_STEP)
		Draw.text(self, Vector2(rect.end.x + 8, above), zone.name,
			Tokens.size("tiny"), Tokens.c(zone.colour))


func _form_panel(rect: Rect2) -> void:
	Draw.text(self, Vector2(rect.position.x, rect.position.y - 8), _chart.form_label,
		Tokens.size("small"), Tokens.c("text_soft"), "medium")
	for mark in _chart.form_marks:
		_axis(rect, mark.value, _period.form_low, _period.form_high, mark.label)
	for run in _chart.form_runs:
		_line(_stretch(rect, run), Tokens.c(run.colour), 2.0)
	if _chart.forecast != null:
		for run in _chart.forecast.form_runs:
			_dotted(_stretch(rect, run), Tokens.c(run.colour), 1.5)


## The points of a stretch of form that are shown; one that reaches beyond the
## period is cut at its edges.
func _stretch(rect: Rect2, run: CoreTypes.ZoneRun) -> PackedVector2Array:
	var points := PackedVector2Array()
	var before := Vector2.ZERO
	for i in run.at.size():
		var point := Vector2(_x(float(run.at[i])),
			_y(rect, float(run.form[i]), _period.form_low, _period.form_high))
		if float(run.at[i]) > _period.last:
			if not points.is_empty() and point.x > before.x:
				points.append(before.lerp(point, (rect.end.x - before.x) / (point.x - before.x)))
			break
		if float(run.at[i]) >= _period.first:
			if points.is_empty() and i > 0 and point.x > rect.position.x:
				points.append(before.lerp(point, (rect.position.x - before.x) / (point.x - before.x)))
			points.append(point)
		before = point
	return points


func _line(points: PackedVector2Array, colour: Color, wide: float) -> void:
	if points.size() > 1:
		draw_polyline(points, colour, wide, true)


func _dotted(points: PackedVector2Array, colour: Color, radius: float) -> void:
	var at := 0.0
	for i in points.size() - 1:
		var long := points[i].distance_to(points[i + 1])
		while at < long:
			draw_circle(points[i].lerp(points[i + 1], at / long), radius, colour, true, -1.0, true)
			at += DOT_STEP
		at -= long


func _today(upper: Rect2, lower: Rect2) -> void:
	var x := roundf(_x(_chart.today)) + 0.5
	draw_line(Vector2(x, upper.position.y), Vector2(x, lower.end.y), Tokens.c("line_strong"), 1.0)
	var wide := Draw.width(_chart.today_text, Tokens.size("tiny"), "medium")
	Draw.text(self, Vector2(clampf(x - wide / 2.0, upper.position.x, upper.end.x - wide),
		upper.position.y - 5), _chart.today_text, Tokens.size("tiny"), Tokens.c("text"), "medium")


func _months(rect: Rect2) -> void:
	for month in _period.months:
		var x := roundf(_x(month.at)) + 0.5
		draw_line(Vector2(x, rect.end.y), Vector2(x, rect.end.y + 4), Tokens.c("line_strong"), 1.0)
		var half := Draw.width(month.text, Tokens.size("tiny")) / 2.0
		if x + half <= size.x:
			Draw.text(self, Vector2(x, rect.end.y + 17), month.text, Tokens.size("tiny"), Tokens.c("muted"),
				"regular", HORIZONTAL_ALIGNMENT_CENTER)
