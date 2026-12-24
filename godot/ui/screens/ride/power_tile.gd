extends RideWidget
## Power of the last 3 s, big; beside it the target with its zone and whether
## the rider is on it. All on shared baselines.


func key_of(d: Dictionary) -> String:
	return str([d.get("power_3s_w"), d.get("target_w"), d.get("target_zone"), d.get("adherence"),
		d.get("adherence_text"), d.get("power_source_text")])


func paint() -> void:
	draw_set_transform(Vector2(0, rise(215)))
	var pad := px(30.0)
	var source := Format.text(live, "power_source_text")
	write(Vector2(pad, px(35.0)), "POWER 3 S" + (" · " + source.to_upper() if source else ""), 13,
		Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	var base := px(178.0)
	var power := Format.whole(live.get("power_3s_w"))
	var w := write(Vector2(pad, base), power, 150, Tokens.c("text"), "medium",
		HORIZONTAL_ALIGNMENT_LEFT, -3)
	var unit_at := pad + w + px(14.0)
	var unit_width := write(Vector2(unit_at, base), "W", 24, Tokens.c("muted"))
	if live.get("target_w") == null:
		return
	var zone: Variant = live.get("target_zone")
	var word := _adherence(live)
	var x := unit_at + unit_width + px(44)
	var label_width := write(Vector2(x, px(92)), "TARGET", 13, Tokens.c("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if zone:
		chip(Vector2(x + label_width + px(10), px(78.5)), zone, false)
	var vw := write(Vector2(x, px(145)), Format.whole(live.target_w), 54, Tokens.c("text_soft"), "medium")
	write(Vector2(x + vw + px(8), px(145)), "W", 20, Tokens.c("muted"))
	if word:
		Draw.dot(self, Vector2(x + px(7), px(170)), px(7), word[1])
		write(Vector2(x + px(22), px(178)), word[0], 22, word[1])


## The core's words for how the power compares, with the colour for them; [] if
## it says nothing.
func _adherence(d: Dictionary) -> Array:
	var words := Format.text(d, "adherence_text")
	if words.is_empty():
		return []
	var on: bool = d.get("adherence") is String and d.adherence == "on_target"
	return [words, Tokens.c("good" if on else "warning")]
