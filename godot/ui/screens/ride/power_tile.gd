extends RideWidget
## Power of the last 3 s, big; beside it the target with its zone and whether
## the rider is on it. All on shared baselines.


func key_of(d: Dictionary) -> String:
	return str([d.get("power_3s_w"), d.get("target_w"), d.get("target_zone"), d.get("adherence"),
		d.get("power_source")])


## Over a world the compact arrangement has a lower tile.
func paint() -> void:
	if not floating:
		draw_set_transform(Vector2(0, rise(215)))
	var small := floating and size.y < px(160)
	var pad := px((22 if small else 25) if floating else 30)
	var source := "trainer" if str(live.get("power_source", "")).to_lower().contains("trainer") else "pedals"
	write(Vector2(pad, px((28 if small else 30) if floating else 35)), "POWER 3 S · " + source.to_upper(), 13,
		Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	var hero := (92 if small else 104) if floating else 150
	var base := px(116 if small else 141) if floating else px(178)
	var power := Format.whole(live.get("power_3s_w"))
	var w := write(Vector2(pad, base), power, hero, Tokens.c("text"), "medium",
		HORIZONTAL_ALIGNMENT_LEFT, -2 if floating else -3)
	var unit_at := pad + w + px((8 if small else 10) if floating else 14)
	var unit_width := write(Vector2(unit_at, base), "W", (16 if small else 20) if floating else 24, Tokens.c("muted"))
	if live.get("target_w") == null:
		return
	var zone: Variant = live.get("target_zone")
	var word := _adherence(live.get("adherence"))
	if floating:
		# Right aligned in the panel: the chip, the target and how it goes.
		var rows := [15, 28, 82, 116, 110] if small else [61, 75, 119, 146, 140]
		var right := size.x - pad
		var chip_width := advance("Z%d" % int(zone if zone else 1), 12, "semibold") + px(16)
		if zone:
			chip(Vector2(right - chip_width, px(rows[0])), zone, false)
		write(Vector2(right - chip_width - px(8), px(rows[1])), "TARGET", 13, Tokens.c("muted"),
			"regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
		var uw := write(Vector2(right, px(rows[2])), "W", 16 if small else 18, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT)
		write(Vector2(right - uw - px(8), px(rows[2])), Format.whole(live.target_w), 40,
			Tokens.c("text_soft"), "medium", HORIZONTAL_ALIGNMENT_RIGHT)
		if word:
			var tw := write(Vector2(right, px(rows[3])), word[0], 17 if small else 18, word[1], "regular",
				HORIZONTAL_ALIGNMENT_RIGHT)
			Draw.dot(self, Vector2(right - tw - px(14), px(rows[4])), px(6), word[1])
		return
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


func _adherence(value: Variant) -> Array:
	if value is String and value == "on_target":
		return ["on target", Tokens.c("good")]
	if value is Dictionary and value.has("under_w"):
		return ["%s under" % Format.whole(value.under_w, "W"), Tokens.c("warning")]
	if value is Dictionary and value.has("over_w"):
		return ["%s over" % Format.whole(value.over_w, "W"), Tokens.c("warning")]
	return []
