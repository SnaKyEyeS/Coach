extends RideWidget
## The step being ridden, the time left in it and what comes next.

## Over a world, what that is called; with the lap it stands above the clock.
var place := ""


func key_of(d: Dictionary) -> String:
	return str([_where(d), Format.span(d.get("elapsed")) if floating else "", d.get("step"), d.get("step_name"), d.get("step_target"),
		Format.span(d.get("step_left")), d.get("next_name"), d.get("next_target")])


## "The Larch Climb · lap 2 · 0.5 km · 24.3 km/h · 130 m climbed"
func _where(d: Dictionary) -> String:
	if place.is_empty():
		return ""
	var parts := PackedStringArray([place])
	if d.get("lap") != null:
		parts.append("lap %d" % (int(d.lap) + 1))
		if d.get("lap_distance_m") != null:
			parts.append(Format.km(d.lap_distance_m))
	elif d.get("distance_m") != null:
		parts.append(Format.km(d.distance_m))
	if d.get("speed_kmh") != null:
		parts.append(Format.one_decimal(d.speed_kmh) + " km/h")
	if d.get("climbed_m") != null:
		parts.append(Format.whole(d.climbed_m, "m") + " climbed")
	return " · ".join(parts)


func paint() -> void:
	if live.is_empty():
		return
	if floating and place:
		write(Vector2(size.x / 2.0, px(17)), _where(live), 12, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_CENTER)
	var left := px(29 if floating else 30)
	var right := size.x - left
	var zone: Variant = live.get("target_zone")
	var name_text := Format.text(live, "step_name", Format.text(setup, "title"))
	var target := Format.text(live, "step_target", Format.text(live, "resistance"))
	var countdown := Format.span(live.get("step_left"))
	# Over a world there is no other clock: without a step it is the time ridden.
	if countdown.is_empty() and floating:
		countdown = Format.span(live.get("elapsed"))
	var next_name := str(live.get("next_name") if live.get("next_name") else "")
	var next_target := str(live.get("next_target") if live.get("next_target") else "")
	# "5 min · 95 W" reads as the length beside the name and the target below.
	var parts := next_target.split(" · ")
	var next_line := next_name
	var next_below := next_target
	if parts.size() == 2:
		next_line = "%s · %s" % [next_name, parts[0]]
		next_below = parts[1]
	var top := 0.0 if floating else px(20)
	if not floating:
		var steps: Array = setup.get("steps", [])
		if live.get("step") != null and not steps.is_empty():
			write(Vector2(left, px(24)), "STEP %d OF %d" % [int(live.step) + 1, steps.size()], 12,
				Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
		if next_name:
			write(Vector2(right, px(24)), "NEXT", 12, Tokens.c("muted"), "regular",
				HORIZONTAL_ALIGNMENT_RIGHT, 1)
		top = px(10)
	var first := top + px(45)
	var second := top + px(75 if floating else 82)
	draw_rect(Rect2(left, first - px(18), px(8), px(22)), Tokens.zone(zone))
	write(Vector2(left + px(18), first), name_text, 22, Tokens.c("text"), "medium")
	write(Vector2(left, second), target, 18 if floating else 22, Tokens.c("muted"))
	if countdown:
		write(Vector2(size.x / 2.0, top + px(78 if floating else 80)), countdown, 76, Tokens.c("text"),
			"medium", HORIZONTAL_ALIGNMENT_CENTER)
	if next_name:
		write(Vector2(right, first), next_line, 22, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		write(Vector2(right, second), ("next · " if floating else "") + next_below, 18 if floating else 22,
			Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
