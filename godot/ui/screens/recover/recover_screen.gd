extends Screen
## A ride a crash or a power cut interrupted, found at launch: carry on, keep it
## as it is, or discard it. It takes the calendar's place until that is decided.
## Reads the `launch` area.

var _sure := false


func watched() -> Array[String]:
	return ["launch"]


func compose() -> Control:
	var unfinished: Array = core.object("launch").get("unfinished", [])
	if unfinished.is_empty():
		return Control.new()
	var ride: Dictionary = unfinished[0]
	var title := UI.paragraph("Your last ride did not finish", "H2", 1.2)
	var why := UI.paragraph("The app stopped while you were riding, perhaps a crash or a power cut. What had been recorded up to then is safe.", "", 1.5)
	why.add_theme_font_size_override("font_size", 16)
	var name_label := UI.paragraph(str(ride.title), "Title", 1.3)
	var box := UI.vbox(22, [UI.vbox(8, [title, why]),
		UI.vbox(4, [name_label, UI.paragraph(str(ride.when), "Muted")]), _figures(ride)])
	if not ride.get("strip", []).is_empty():
		box.add_child(UI.vbox(6, [Recorded.new(ride.strip, float(ride.reached)),
			UI.label("Coloured: recorded · dark: not ridden or not recorded", "SmallMuted")]))
	box.add_child(_choices(ride))
	var words := "A saved ride goes to the calendar like any other."
	if ride.get("cannot_carry_on") == null:
		words = "Carry on picks the ride up where the recording stops, %s in; the time in between is kept as a pause in the same ride. %s" % [
			Format.span(ride.ridden), words]
	else:
		words = "%s %s" % [ride.cannot_carry_on, words]
	box.add_child(UI.paragraph(words, "SmallMuted", 1.45))
	if unfinished.size() > 1:
		box.add_child(UI.label("%d more interrupted after this one." % (unfinished.size() - 1), "SmallMuted"))
	var panel := UI.panel("Modal", UI.margin(box, 16, 16))
	panel.custom_minimum_size.x = 720.0
	var centre := CenterContainer.new()
	centre.add_child(panel)
	centre.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	centre.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var scroll := UI.scroll(UI.margin(centre, 24, 24))
	scroll.set_meta("scroll_key", "page")
	return scroll


func _figures(ride: Dictionary) -> Control:
	var cells := [["Recorded", Format.span(ride.get("ridden")),
		"of " + Format.span(ride.planned) if ride.get("planned") else ""]]
	if ride.get("distance_m") != null:
		cells.append(["Distance", Format.km(ride.distance_m), ""])
	if ride.get("average_power_w") != null:
		cells.append(["Average power", Format.whole(ride.average_power_w, "W"), ""])
	if int(ride.get("efforts_planned", 0)) > 0:
		cells.append(["Efforts", "%d of %d" % [int(ride.efforts_done), int(ride.efforts_planned)], ""])
	var row := UI.hbox(12)
	for cell in cells:
		var value := UI.label(cell[1], "Title")
		value.add_theme_font_override("font", Fonts.face("light"))
		value.add_theme_font_size_override("font_size", 26)
		var column := UI.vbox(2, [UI.label(cell[0], "TinyMuted"), value])
		if cell[2]:
			column.add_child(UI.label(cell[2], "TinyMuted"))
		row.add_child(UI.expand(column))
	return row


func _choices(ride: Dictionary) -> Control:
	var directory := str(ride.directory)
	var carry := UI.button("Carry on", "Primary",
		func() -> void: core.act("carry_on", {"directory": directory, "from": "same_second"}), 50)
	carry.disabled = ride.get("cannot_carry_on") != null or not shell.is_ready_for_commands()
	var keep := UI.button("Save it as it is", "",
		func() -> void: core.act("save_unfinished", {"directory": directory}), 50)
	var drop := UI.button("Discard it", "", func() -> void:
		_sure = true
		refresh(), 50)
	var buttons := UI.flow(12, [UI.expand(carry), UI.expand(keep), UI.expand(drop)])
	for button: Control in buttons.get_children():
		button.custom_minimum_size.x = 180
		button.set_meta("focus_key", button.text)
	if not _sure:
		return buttons
	var question := UI.paragraph("Discard %s of riding? This cannot be undone." % Format.span(ride.ridden), "", 1.4)
	var yes := UI.button("Yes, discard", "", func() -> void:
		_sure = false
		core.act("discard_unfinished", {"directory": directory}))
	yes.add_theme_color_override("font_color", Tokens.c("bad_text"))
	var no := UI.button("Keep it", "", func() -> void:
		_sure = false
		refresh())
	var confirm := UI.panel("Well", UI.flow(12, [UI.expand(question), yes, no]))
	question.custom_minimum_size.x = 260
	return UI.vbox(12, [buttons, confirm])


## The workout's profile, coloured as far as the recording reaches.
class Recorded extends Control:
	var _blocks: Array
	var _reached: float

	func _init(blocks: Array, reached: float) -> void:
		_blocks = blocks
		_reached = clampf(reached, 0.0, 1.0)
		custom_minimum_size = Vector2(40, 56)
		resized.connect(queue_redraw)

	func _draw() -> void:
		var dark: Array = []
		var done: Array = []
		for block in _blocks:
			var left := float(block.left)
			var right := float(block.right)
			if right <= _reached:
				done.append(block)
			elif left >= _reached:
				dark.append(block)
			else:
				var at := inverse_lerp(left, right, _reached)
				var height := lerpf(float(block.left_height), float(block.right_height), at)
				var first: Dictionary = block.duplicate()
				first.merge({"right": _reached, "right_height": height}, true)
				done.append(first)
				var rest: Dictionary = block.duplicate()
				rest.merge({"left": _reached, "left_height": height}, true)
				dark.append(rest)
		var rect := Rect2(Vector2.ZERO, size)
		Draw.blocks(self, rect, done, 2.0, 2.0)
		# The same shapes in one dull colour: a position past the end dims all.
		for block in dark:
			Draw.blocks(self, rect, [block.merged({"zone": 0}, true)], 2.0, 2.0)
