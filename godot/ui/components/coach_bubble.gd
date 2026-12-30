class_name CoachBubble
extends Container
## What the rider said, at the right of the thread: as wide as its words and at
## most `SHARE` of the column, whatever the column's width. It asks for no width
## of its own, so that the drawer can be made narrower.

const SHARE := 0.85

var _words: Label
var _panel: Control
## How wide the words are on lines of their own.
var _natural := 0.0


func _init(text: String) -> void:
	_words = UI.paragraph(text, "", 1.45)
	_words.size_flags_horizontal = Control.SIZE_FILL
	var font := Fonts.face()
	_natural = ceilf(font.get_multiline_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1,
		Tokens.size("body")).x + 1.0)
	_words.custom_minimum_size.x = minf(_natural, 20.0)
	_panel = UI.panel("Bubble", _words)
	add_child(_panel)
	_panel.minimum_size_changed.connect(func() -> void:
		update_minimum_size()
		queue_sort())


func _get_minimum_size() -> Vector2:
	return Vector2(0, _panel.get_combined_minimum_size().y)


func _notification(what: int) -> void:
	if what != NOTIFICATION_SORT_CHILDREN:
		return
	_words.custom_minimum_size.x = minf(_natural, floorf(size.x * SHARE))
	var needed := _panel.get_combined_minimum_size()
	fit_child_in_rect(_panel, Rect2(size.x - needed.x, 0, needed.x, needed.y))
