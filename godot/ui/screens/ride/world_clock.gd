extends RideWidget
## Over a world the top holds the clock alone: what is left of the step, or
## without one the time ridden.


func key_of(d: Dictionary) -> String:
	return str(_time(d))


func _time(d: Dictionary) -> String:
	var left := Format.span(d.get("step_left"))
	return left if left else Format.span(d.get("elapsed"))


func paint() -> void:
	if not live.is_empty():
		write(Vector2(size.x / 2.0, px(75)), _time(live), 76, Tokens.c("text"), "medium",
			HORIZONTAL_ALIGNMENT_CENTER)
