class_name Fitted
extends Container
## A button as wide as its words where there is room, and no wider than its place
## where there is not: its words wrap then. It asks for no width, so it never
## pushes the columns beside it.

var _button: Button
## The width to have where there is room; 0: that of the words on one line.
var _wide: float


func _init(button: Button, wide := 0.0) -> void:
	_button = button
	_wide = wide
	add_child(button)


func _ready() -> void:
	# While the words are still on one line.
	if _wide <= 0.0:
		_wide = _button.get_combined_minimum_size().x
	_button.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART


func _get_minimum_size() -> Vector2:
	return Vector2(0, _button.get_combined_minimum_size().y)


func _notification(what: int) -> void:
	if what == NOTIFICATION_SORT_CHILDREN:
		fit_child_in_rect(_button, Rect2(0, 0, minf(_wide, size.x), size.y))
