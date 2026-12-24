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
	var pad := px(pick(30, 25, 22))
	var caption_base := px(pick(35, 30, 28))
	var w := write(Vector2(pad, caption_base), caption, 13, Tokens.c("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if zone_field and live.get(zone_field) != null:
		chip(Vector2(pad + w + px(10), caption_base - px(13.5)), live[zone_field], true)
	var base := px(pick(178, 141, 116))
	var value := write(Vector2(pad, base), Format.whole(live.get(field)), int(pick(132, 104, 80)),
		Tokens.c("text"), "medium", HORIZONTAL_ALIGNMENT_LEFT, int(pick(-3, -2, -2)))
	write(Vector2(pad + value + px(pick(14, 14, 8)), base), unit, int(pick(24, 20, 16)), Tokens.c("muted"))
