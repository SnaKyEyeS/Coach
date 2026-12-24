extends RideWidget
## The first line of the panel at the foot, over a world: the step being ridden,
## where in the world the rider is, and what comes next.

## What the world is called.
var place := ""


func key_of(d: Dictionary) -> String:
	return str([d.get("step_name"), d.get("step_target"), d.get("next_name"), d.get("next_target"),
		_where(d), d.get("intensity_percent")])


## "Larch Climb · lap 2 · 0.5 km · 24.3 km/h · 130 m climbed"
func _where(d: Dictionary) -> String:
	var parts := PackedStringArray([place])
	if d.get("lap") != null:
		parts.append("lap %d" % (int(d.lap) + 1))
	if d.get("distance_m") != null:
		parts.append(Format.km(d.distance_m))
	if d.get("speed_kmh") != null:
		parts.append(Format.one_decimal(d.speed_kmh) + " km/h")
	if d.get("climbed_m") != null:
		parts.append(Format.whole(d.climbed_m, "m") + " climbed")
	return " · ".join(parts)


func paint() -> void:
	if live.is_empty():
		return
	var base := px(27)
	var middle := size.x / 2.0
	var step := Format.text(live, "step_name")
	if step:
		var x := px(24)
		draw_rect(Rect2(x, base - px(14), px(6), px(17)), Tokens.zone(live.get("target_zone")))
		x += px(14)
		x += write(Vector2(x, base), step, 17, Tokens.c("text"), "medium") + px(10)
		write(Vector2(x, base), Format.text(live, "step_target", Format.text(live, "resistance")), 15,
			Tokens.c("muted"))
	var next := Format.text(live, "next_name")
	if next:
		var words := "next · %s · %s" % [next, Format.text(live, "next_target")]
		write(Vector2(size.x - px(24), base), words.trim_suffix(" · "), 15, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT)
	write(Vector2(middle if step or next else px(24), base), _where(live), 14, Tokens.c("text_soft"), "regular",
		HORIZONTAL_ALIGNMENT_CENTER if step or next else HORIZONTAL_ALIGNMENT_LEFT)
