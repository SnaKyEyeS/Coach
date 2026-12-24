extends RideWidget
## What the pieces of the ride over a world share. They are drawn in the units of
## a 1920 by 1080 screen scaled by `k`, take plain values and know nothing of the
## core. After changing values, call `changed`.

## The world's panel colour; the pieces lay it at 0.90.
var panel_colour := Color("15261f")
## The numbers are old: the text is drawn faded, the ground stays.
var faded := false


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func changed() -> void:
	queue_redraw()


func set_scale_factor(factor: float) -> void:
	super(factor)
	arrange()


## For the pieces that have controls of their own.
func arrange() -> void:
	pass


## A rectangle given in design units.
func box(x: float, y: float, w: float, h: float) -> Rect2:
	return Rect2(px(x), px(y), px(w), px(h))


func panel(rect: Rect2) -> void:
	Draw.rounded(self, rect, Color(panel_colour, 0.9), px(12), Tokens.ride("edge"))


## Text with its baseline at a place in design units; returns its width in pixels.
func words(x: float, y: float, text: String, size_name: int, colour: String, weight := "regular",
		align := HORIZONTAL_ALIGNMENT_LEFT, spacing := 0) -> float:
	return write(at(x, y), text, size_name, ink(colour), weight, align, spacing)


func ink(colour: String) -> Color:
	var shade := Tokens.ride(colour)
	return Color(shade, shade.a * 0.4) if faded else shade


## A figure and its unit on one baseline.
func figure(x: float, y: float, value: String, unit: String, size_name: int) -> void:
	var w := words(x, y, value, size_name, "ink", "medium")
	if unit:
		write(Vector2(px(x + 4) + w, px(y)), unit, 18, ink("muted"))


## A zone's tag, filled; its top left corner is given in design units.
func tag(x: float, y: float, zone: int) -> void:
	# A step ridden as the rider likes has none.
	if zone < 1:
		return
	var text := "Z%d" % zone
	var w := advance(text, 14, "semibold") + px(16)
	Draw.rounded(self, Rect2(at(x, y), Vector2(w, px(22))), Tokens.ride_zone(zone), px(4))
	write(Vector2(px(x) + w / 2.0, px(y + 16)), text, 14, Tokens.ride("on_zone"), "semibold",
		HORIZONTAL_ALIGNMENT_CENTER)


## A bar filled to a share of its width.
func bar(rect: Rect2, share: float, ground: Color, fill: Color) -> void:
	Draw.rounded(self, rect, ground, px(4))
	var w := rect.size.x * clampf(share, 0.0, 1.0)
	if w >= 1.0:
		Draw.rounded(self, Rect2(rect.position, Vector2(w, rect.size.y)), fill, minf(px(4), w / 2.0))


## A text cut short, with an ellipsis, to a width in pixels.
func fit(text: String, size_name: int, width: float, weight := "regular", spacing := 0) -> String:
	if advance(text, size_name, weight, spacing) <= width:
		return text
	var cut := text
	while cut.length() > 1 and advance(cut + "…", size_name, weight, spacing) > width:
		cut = cut.left(-1)
	return cut.strip_edges() + "…"
