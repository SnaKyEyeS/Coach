extends Control
## The planned load of each week as a bar, what was ridden of it filled.

const HIGH := 26.0

var _weeks: Array
var _highest := 0.0


func _init(weeks: Array, highest: float) -> void:
	_weeks = weeks
	_highest = highest
	custom_minimum_size.y = 54
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func _draw() -> void:
	var step := size.x / maxi(_weeks.size(), 1)
	# Few weeks do not make broad bars.
	step = minf(step, 130.0)
	var left := (size.x - step * _weeks.size()) / 2.0
	var gap := minf(8.0, step * 0.12)
	var small := Tokens.size("tiny")
	var base := 14.0 + HIGH
	for i in _weeks.size():
		var week: Dictionary = _weeks[i]
		var share := 0.0 if _highest <= 0.0 else float(week.load) / _highest
		var high := maxf(share * HIGH, 2.0)
		var rect := Rect2(left + i * step + gap / 2.0, base - high, step - gap, high)
		draw_rect(rect, Color(Tokens.c("accent"), 0.2))
		if _highest > 0.0 and float(week.done_load) > 0.0:
			var done := minf(float(week.done_load) / _highest, 1.0) * HIGH
			draw_rect(Rect2(rect.position.x, base - done, rect.size.x, done), Tokens.c("accent"))
		draw_rect(rect, Color(Tokens.c("accent"), 0.5), false, 1.0)
		var middle := rect.get_center().x
		if float(week.load) > 0.0:
			Draw.text(self, Vector2(middle, rect.position.y - 3), str(week.load_text), small,
				Tokens.c("muted"), "medium", HORIZONTAL_ALIGNMENT_CENTER)
		var said := str(week.label) if step >= 60.0 else str(int(week.week))
		Draw.text(self, Vector2(middle, base + 13), said, small,
			Tokens.c("accent" if week.is_current else "muted"), "medium", HORIZONTAL_ALIGNMENT_CENTER)
