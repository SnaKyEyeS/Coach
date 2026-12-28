extends PanelContainer
## A day with nothing planned, in one line: that it is so, and what tomorrow
## holds with its small profile.

const Parts := preload("res://ui/screens/home/home_parts.gd")


func _init(today: CoreTypes.HomeToday, tomorrow: CoreTypes.HomeTomorrow) -> void:
	theme_type_variation = "HomeToday"
	name = "TodayStrip"
	var row := UI.hbox(14, [Parts.middle(Parts.accent_caps("Today"))])
	if today.head_text != null:
		row.add_child(Parts.middle(UI.label(today.head_text, "Subtitle")))
	if today.empty_text != null:
		row.add_child(Parts.middle(UI.label(today.empty_text, "Muted")))
	row.add_child(UI.spacer())
	if tomorrow != null:
		var words := UI.label(tomorrow.line_text)
		words.name = "Tomorrow"
		words.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		words.clip_text = true
		words.tooltip_text = tomorrow.line_text
		words.mouse_filter = Control.MOUSE_FILTER_PASS
		words.custom_minimum_size.x = minf(Draw.width(tomorrow.line_text, Tokens.size("body")) + 2.0, 420.0)
		row.add_child(Parts.middle(words))
		if not tomorrow.blocks.is_empty():
			var picture := ProfileView.new(Parts.raw_blocks(tomorrow.blocks), 26, 1.0, 1.0)
			picture.custom_minimum_size.x = 200
			row.add_child(Parts.middle(picture))
	add_child(row)
