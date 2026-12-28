class_name Pressable
extends BaseButton
## A button that holds controls: it is as large as they are, the pointer goes
## through them, and the whole is pressed. The box around it, if any, is its
## holder's. (Not a `Button`: that one's size is its own text's, whatever it
## holds.)

var _margin := MarginContainer.new()


func _init(content: Control, pad_x := 0, pad_y := 0) -> void:
	focus_mode = Control.FOCUS_ALL
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	_margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	for side: String in ["left", "right"]:
		_margin.add_theme_constant_override("margin_" + side, pad_x)
	for side: String in ["top", "bottom"]:
		_margin.add_theme_constant_override("margin_" + side, pad_y)
	_margin.add_child(content)
	_margin.minimum_size_changed.connect(update_minimum_size)
	add_child(_margin)
	_let_through(_margin)
	mouse_entered.connect(queue_redraw)
	mouse_exited.connect(queue_redraw)
	focus_entered.connect(queue_redraw)
	focus_exited.connect(queue_redraw)


func _get_minimum_size() -> Vector2:
	return _margin.get_combined_minimum_size()


func _draw() -> void:
	var rect := Rect2(Vector2.ZERO, size)
	if is_hovered():
		Draw.rounded(self, rect, Color(Tokens.c("text"), 0.05), 8)
	if has_focus(true):
		draw_style_box(ThemeBuilder.focus_ring(8), rect)


func _let_through(under: Node) -> void:
	for child in [under] + under.find_children("*", "Control", true, false):
		(child as Control).mouse_filter = Control.MOUSE_FILTER_IGNORE
