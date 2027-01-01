extends RideWidget
## A big number with its caption above and its unit on the same baseline; heart
## rate carries its zone beside the caption, cadence the gear under it.

var caption := ""
var unit := ""
var value := ""
## 0 without a zone.
var zone := 0
## The gear, in a ride that has one; else null.
var gears: CoreTypes.LiveGears
var _key := "-"


func _init(title: String, unit_text: String) -> void:
	caption = title
	unit = unit_text


func tell(number: String, its_zone := 0, gear: CoreTypes.LiveGears = null) -> void:
	var key := str([number, its_zone, null if gear == null else gear.raw])
	if key == _key:
		return
	_key = key
	value = number
	zone = its_zone
	gears = gear
	queue_redraw()


func paint() -> void:
	draw_set_transform(Vector2(0, rise(215 if gears == null else 262)))
	var pad := px(30.0)
	var caption_base := px(35.0)
	var w := write(Vector2(pad, caption_base), caption, 13, Tokens.c("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if zone > 0:
		chip(Vector2(pad + w + px(10), caption_base - px(13.5)), zone, true)
	var base := px(178.0)
	var wide := write(Vector2(pad, base), value, 132, Tokens.c("text"), "medium", HORIZONTAL_ALIGNMENT_LEFT, -3)
	write(Vector2(pad + wide + px(14.0), base), unit, 24, Tokens.c("muted"))
	if gears == null:
		return
	var line := px(234.0)
	var w_gear := write(Vector2(pad, line), gears.text, 36, Tokens.c("text"), "medium")
	write(Vector2(pad + w_gear + px(12.0), line), gears.mode_text, 15, Tokens.c("muted"))
	if gears.index != null and gears.count != null:
		position_bar(Rect2(pad, line + px(9.0), px(160.0), px(5.0)), int(gears.index), int(gears.count),
			Color(Tokens.c("text"), 0.16), Tokens.c("text"))
	if gears.limit_text != null:
		write(Vector2(pad, line + px(34.0)), str(gears.limit_text), 14, Tokens.c("text_soft"))
