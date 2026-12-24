extends RideWidget
## The first line of the panel at the foot, over a world: the step being ridden,
## where in the world the rider is, and what comes next.

## What the world is called.
var place := ""


func key_of(d: Dictionary) -> String:
	return str([d.get("step_name"), d.get("step_target"), d.get("next_name"), d.get("next_target"),
		place_words(place, d), d.get("intensity_percent")])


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
	write(Vector2(middle if step or next else px(24), base), place_words(place, live), 14, Tokens.c("text_soft"), "regular",
		HORIZONTAL_ALIGNMENT_CENTER if step or next else HORIZONTAL_ALIGNMENT_LEFT)
