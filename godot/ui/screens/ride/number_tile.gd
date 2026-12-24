extends RideWidget
## A big number with its caption above and its unit on the same baseline; heart
## rate carries its zone beside the caption.

var caption := ""
var unit := ""
var field := ""
var zone_field := ""


func _init(title: String, unit_text: String, of_field: String, with_zone := "") -> void:
	caption = title
	unit = unit_text
	field = of_field
	zone_field = with_zone


func key_of(d: Dictionary) -> String:
	return str([Format.whole(d.get(field)), d.get(zone_field), _gears(d)])


## The cadence's tile carries the gear, in a ride that has one.
func _gears(d: Dictionary) -> Dictionary:
	var gears: Variant = d.get("gears") if field == "cadence_rpm" else null
	return gears if gears is Dictionary else {}


func paint() -> void:
	var gears := _gears(live)
	draw_set_transform(Vector2(0, rise(215 if gears.is_empty() else 262)))
	var pad := px(30.0)
	var caption_base := px(35.0)
	var w := write(Vector2(pad, caption_base), caption, 13, Tokens.c("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if zone_field and live.get(zone_field) != null:
		chip(Vector2(pad + w + px(10), caption_base - px(13.5)), live[zone_field], true)
	var base := px(178.0)
	var value := write(Vector2(pad, base), Format.whole(live.get(field)), 132,
		Tokens.c("text"), "medium", HORIZONTAL_ALIGNMENT_LEFT, -3)
	write(Vector2(pad + value + px(14.0), base), unit, 24, Tokens.c("muted"))
	if gears.is_empty():
		return
	var line := px(234.0)
	var w_gear := write(Vector2(pad, line), str(gears.text), 36, Tokens.c("text"), "medium")
	write(Vector2(pad + w_gear + px(12.0), line), str(gears.mode_text), 15, Tokens.c("muted"))
	if gears.index != null and gears.count != null:
		position_bar(Rect2(pad, line + px(9.0), px(160.0), px(5.0)), int(gears.index), int(gears.count),
			Color(Tokens.c("text"), 0.16), Tokens.c("text"))
	if gears.limit_text != null:
		write(Vector2(pad, line + px(34.0)), str(gears.limit_text), 14, Tokens.c("text_soft"))
