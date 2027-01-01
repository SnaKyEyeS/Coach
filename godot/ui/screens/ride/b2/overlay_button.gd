extends Button
## A button of the ride. Its word may have the key that does the same beside
## it in a box, or the sign of going back before it; word and addition stand
## centred together.

const Piece := preload("res://ui/screens/ride/b2/piece.gd")
const GAP := 8.0
const SIGN := Vector2(18, 16)

var hint := ""
var back_sign := false
var design_font := 18
var _styles: Array[StyleBoxFlat] = []


func _init(label: String, key := "", kind := "plain", on_page := false) -> void:
	text = label
	hint = key
	clip_text = true
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	set_meta("focus_key", label)
	_styles = dress(self, kind, on_page)


## Gives a button the look of the ride's: over a world the same in both themes,
## on the plain screen the theme's; returns its boxes.
static func dress(button: Button, kind := "plain", on_page := false) -> Array[StyleBoxFlat]:
	var main := kind == "main"
	var ink := Piece.shade_of("on_main" if main else "end" if kind == "end" else "ink", on_page)
	for state in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color",
			"font_hover_pressed_color"]:
		button.add_theme_color_override(state, ink)
	var fill := Piece.shade_of("main" if main else "button", on_page)
	var lit := Piece.shade_of("main_hover" if main else "button_hover", on_page)
	var edge := Piece.shade_of("main" if main else "button_edge", on_page)
	var boxes: Array[StyleBoxFlat] = []
	for state in ["normal", "hover", "pressed", "hover_pressed"]:
		var style := ThemeBuilder.box(fill if state == "normal" else lit, edge, 8)
		boxes.append(style)
		button.add_theme_stylebox_override(state, style)
	button.add_theme_font_override("font", Fonts.face("medium"))
	return boxes


func set_scale_factor(k: float) -> void:
	add_theme_font_size_override("font_size", maxi(11, int(round(design_font * k))))
	for style in _styles:
		style.content_margin_left = SIGN.x + GAP if back_sign else 0.0
		style.content_margin_right = _key_width() + GAP if hint else 0.0
	queue_redraw()


## Sets the text smaller if it does not fit beside what stands with it: the
## core's words may be long ("Skip to Sweet spot 2 of 3 · 183–193 W").
func fit_text() -> void:
	var room := size.x - 16.0 - (_key_width() + GAP if hint else 0.0) - (SIGN.x + GAP if back_sign else 0.0)
	var high := get_theme_font_size("font_size")
	while high > 11 and Draw.width(text, high, "medium") > room:
		high -= 1
	add_theme_font_size_override("font_size", high)


func _key_size() -> int:
	return 11 if size.y < 38.0 else 12


func _key_width() -> float:
	return Draw.width(hint, _key_size()) + 10.0


func _draw() -> void:
	if hint.is_empty() and not back_sign:
		return
	var ink := get_theme_color("font_color")
	var wide := Draw.width(text, get_theme_font_size("font_size"), "medium")
	var added := (_key_width() + GAP if hint else 0.0) + (SIGN.x + GAP if back_sign else 0.0)
	var x := (size.x - wide - added) / 2.0
	if back_sign:
		# Two triangles to the left and a bar, as on a player.
		var y := (size.y - SIGN.y) / 2.0
		draw_rect(Rect2(x, y + 1.0, 2.5, SIGN.y - 2.0), ink)
		for from in [3.0, 10.0]:
			draw_colored_polygon(PackedVector2Array([Vector2(x + from, size.y / 2.0),
				Vector2(x + from + 7.0, y + 1.0), Vector2(x + from + 7.0, y + SIGN.y - 1.0)]), ink)
	if hint:
		var size_px := _key_size()
		var faded := Color(ink, 0.75)
		var rect := Rect2(x + wide + GAP, (size.y - size_px - 6.0) / 2.0, _key_width(), size_px + 6.0)
		Draw.rounded(self, rect, Color.TRANSPARENT, 4, faded)
		Draw.text(self, Vector2(rect.get_center().x, rect.position.y + size_px + 1.0), hint, size_px, faded,
			"regular", HORIZONTAL_ALIGNMENT_CENTER)
