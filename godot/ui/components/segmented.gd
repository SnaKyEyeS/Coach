class_name Segmented
extends PanelContainer
## One of a few choices, side by side.

signal chosen(value: String)


## `options` are [value, label] pairs; `height` that of the buttons.
func _init(options: Array, current: String, height := 42) -> void:
	add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line_strong"), 8), 1, 1))
	var row := UI.hbox(0)
	for i in options.size():
		var value: String = options[i][0]
		var button := UI.button(options[i][1], "SegmentOn" if value == current else "Segment",
			func() -> void: chosen.emit(value), height)
		button.set_meta("value", value)
		# The corners of the ends follow the frame.
		for state in ["normal", "hover", "pressed"]:
			var style: StyleBoxFlat = ThemeBuilder.box(Color.TRANSPARENT, Color.TRANSPARENT, 0)
			# A box made clear draws no middle until told to.
			style.draw_center = value == current or state != "normal"
			if value == current:
				style.bg_color = Tokens.c("card_head")
			elif state != "normal":
				style.bg_color = Color(Tokens.c("text"), 0.06)
			if i == 0:
				style.corner_radius_top_left = 7
				style.corner_radius_bottom_left = 7
			if i == options.size() - 1:
				style.corner_radius_top_right = 7
				style.corner_radius_bottom_right = 7
			button.add_theme_stylebox_override(state, ThemeBuilder.pad(style, 16, 4))
		row.add_child(button)
	add_child(row)
