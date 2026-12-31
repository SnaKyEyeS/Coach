extends HBoxContainer
## What a line of a chart is: a short stroke of it, dotted or not, and its name.


func _init(text: String, colour: Color, dotted := false) -> void:
	add_theme_constant_override("separation", 6)
	var stroke := Stroke.new(colour, dotted)
	add_child(stroke)
	add_child(UI.label(text, "TinyMuted"))


class Stroke extends Control:
	var _colour: Color
	var _dotted: bool

	func _init(colour: Color, dotted: bool) -> void:
		_colour = colour
		_dotted = dotted
		custom_minimum_size = Vector2(16, 6)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER
		mouse_filter = Control.MOUSE_FILTER_IGNORE

	func _draw() -> void:
		var middle := size.y / 2.0
		if not _dotted:
			draw_line(Vector2(0, middle), Vector2(size.x, middle), _colour, 2.0)
			return
		for i in 4:
			draw_circle(Vector2(2.0 + i * 4.0, middle), 1.2, _colour, true, -1.0, true)
