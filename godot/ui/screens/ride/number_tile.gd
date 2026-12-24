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
	return str([Format.whole(d.get(field)), d.get(zone_field)])


func paint() -> void:
	if not floating:
		draw_set_transform(Vector2(0, rise(215)))
	var small := floating and not framed
	var pad := px((22 if small else 25) if floating else 30)
	var caption_base := px((28 if small else 30) if floating else 35)
	var w := write(Vector2(pad, caption_base), caption, 13, Tokens.c("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if zone_field and live.get(zone_field) != null:
		chip(Vector2(pad + w + px(10), caption_base - px(13.5)), live[zone_field], true)
	var base := px(116 if small else 141) if floating else px(178)
	var value := write(Vector2(pad, base), Format.whole(live.get(field)), (80 if small else 104) if floating else 132,
		Tokens.c("text"), "medium", HORIZONTAL_ALIGNMENT_LEFT, -2 if floating else -3)
	write(Vector2(pad + value + px(8 if small else 14), base), unit, (16 if small else 20) if floating else 24, Tokens.c("muted"))
