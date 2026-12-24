extends RideWidget
## The step being ridden, the time left in it and what comes next.

const HEIGHT := 102.0


func key_of(d: Dictionary) -> String:
	return str([d.get("step"), d.get("step_name"), d.get("step_target"),
		Format.span(d.get("step_left")), d.get("next_name"), d.get("next_length"), d.get("next_aim")])


func paint() -> void:
	if live.is_empty():
		return
	var left := px(30)
	var right := size.x - left
	var zone: Variant = live.get("target_zone")
	var name_text := Format.text(live, "step_name", Format.text(setup, "title"))
	var target := Format.text(live, "step_target", Format.text(live, "resistance"))
	var countdown := Format.span(live.get("step_left"))
	var next_name := Format.text(live, "next_name")
	# The length stands beside the name, what it asks for below.
	var next_length := Format.text(live, "next_length")
	var next_line := "%s · %s" % [next_name, next_length] if next_length else next_name
	var next_below := Format.text(live, "next_aim")
	var steps: Array = setup.get("steps", [])
	if live.get("step") != null and not steps.is_empty():
		write(Vector2(left, px(24)), "STEP %d OF %d" % [int(live.step) + 1, steps.size()], 12,
			Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	if next_name:
		write(Vector2(right, px(24)), "NEXT", 12, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT, 1)
	var top := px(10)
	var first := top + px(45)
	var second := top + px(82)
	draw_rect(Rect2(left, first - px(18), px(8), px(22)), Tokens.zone(zone))
	write(Vector2(left + px(18), first), name_text, 22, Tokens.c("text"), "medium")
	write(Vector2(left, second), target, 22, Tokens.c("muted"))
	if countdown:
		write(Vector2(size.x / 2.0, top + px(80)), countdown, 76, Tokens.c("text"),
			"medium", HORIZONTAL_ALIGNMENT_CENTER)
	if next_name:
		write(Vector2(right, first), next_line, 22, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		write(Vector2(right, second), next_below, 22,
			Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
