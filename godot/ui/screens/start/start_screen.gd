extends Screen
## Before the ride: what is about to be ridden, the devices, the few options and
## Start. Reads the `preparation` area.


func watched() -> Array[String]:
	return ["preparation"]


func layout_key() -> String:
	var width := "narrow" if size.x < Tokens.ONE_COLUMN else "wide"
	# In a short window Start comes first, so that it is never out of sight.
	return width + (" short" if size.y < 640 else "")


func escape() -> void:
	shell.go("home")


func compose() -> Control:
	var preparation := core.object("preparation")
	if preparation.is_empty():
		return UI.margin(UI.label("Waiting for the core…", "Muted"), 24, 24)
	var narrow := layout_key().begins_with("narrow")
	var left := _ride(preparation)
	var right := UI.vbox(16, [_devices(preparation), _options(preparation), _start(preparation)])
	if layout_key().ends_with("short"):
		right.move_child(right.get_child(2), 0)
	var columns: BoxContainer = BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	columns.add_child(UI.expand(left))
	columns.add_child(right)
	if layout_key() == "narrow short":
		columns.move_child(right, 0)
	if not narrow:
		right.custom_minimum_size.x = 360
		left.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		right.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	var scroll := UI.scroll(UI.margin(columns, 24, 24))
	scroll.set_meta("scroll_key", "page")
	return scroll


func _ride(preparation: Dictionary) -> Control:
	var back := UI.button("‹ Calendar", "Back", func() -> void: shell.go("home"))
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	var ride: Variant = preparation.get("ride")
	if not ride:
		return UI.vbox(8, [back, UI.label("Nothing chosen", "H1"),
			UI.paragraph("Choose a session in the calendar.", "Muted")])
	var workout: Variant = ride.get("workout")
	var facts := PackedStringArray()
	if workout:
		facts.append(Format.span(workout.duration))
		if workout.get("load") != null:
			facts.append("estimated load " + Format.whole(workout.load))
	if ride.get("planned_date_text"):
		facts.append("planned for " + ride.planned_date_text)
	var head := UI.vbox(8, [back, UI.paragraph(ride.title, "H1", 1.2), UI.paragraph(" · ".join(facts), "Muted")])
	var box := UI.vbox(20, [head])
	if workout:
		var profile := ProfileView.new(workout.blocks, 180, 3.0, 3.0, "Workout profile")
		var frame := PanelContainer.new()
		frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
			ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line"), 10), Tokens.PADDING.inset + 1,
			Tokens.PADDING.inset + 1))
		frame.add_child(profile)
		box.add_child(frame)
		var rows := UI.vbox(12)
		for line in workout.get("lines", []):
			var length := UI.label(str(line.length), "Muted")
			length.custom_minimum_size.x = 90
			var what := Format.text(line, "cue")
			if line.get("cadence"):
				what += " · " + str(line.cadence)
			var target := UI.label(str(line.target), "")
			target.custom_minimum_size.x = 130
			target.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
			rows.add_child(UI.hbox(16, [length, UI.paragraph(what, "", 1.4), target]))
		box.add_child(rows)
		if workout.get("problem_text"):
			box.add_child(UI.paragraph(str(workout.problem_text), "Muted"))
	return box


func _devices(preparation: Dictionary) -> Control:
	var rows := UI.vbox(0, [UI.caps("Devices")])
	for entry in preparation.get("devices", []):
		var name_text := str(entry.role_text)
		if entry.get("device"):
			name_text += " · " + entry.device
		var name_label := UI.paragraph(name_text, "", 1.3)
		name_label.add_theme_font_override("font", Fonts.face("medium"))
		var words := UI.vbox(3, [name_label, UI.paragraph(str(entry.text), "SmallMuted", 1.3)])
		UI.expand(words)
		var known := shell.is_ready_for_commands()
		var connection: Variant = entry.get("connection") if known else null
		var state := UI.label(Format.text(entry, "readiness_text") if known else "", "SmallMuted")
		if connection == "connected":
			state.add_theme_color_override("font_color", Tokens.c("good"))
		var row := UI.hbox(14, [DeviceStatus.dot_of(connection, 10), words, state])
		rows.add_child(UI.margin(row, 0, 14))
		rows.add_child(UI.rule())
	var change := UI.button("Change devices", "", func() -> void: shell.go("devices"))
	change.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	rows.add_child(UI.margin(change, 0, 12, 0, 0))
	return UI.panel("CardRoomy", rows)


## Where to ride: a row for the world and one for the route, each opens its
## picker. The words are the core's `chosen_place`.
func _road(preparation: Dictionary) -> Control:
	var place := CoreTypes.ChosenPlace.new(preparation.chosen_place)
	var course: Variant = preparation.get("course")
	var facts := "" if course == null else "%s · %s ↑" % [Format.km(course.length_m),
		Format.whole(course.ascent_m, "m")]
	return UI.vbox(8, [_place_row("world", "World", place.world_name, "", WorldPicker),
		_place_row("route", "Route", place.route_name, facts, RoutePicker)])


func _place_row(key: String, name_of: String, value: String, facts: String, picker: GDScript) -> Button:
	var chosen := UI.label(value, "")
	chosen.add_theme_font_override("font", Fonts.face("medium"))
	chosen.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	chosen.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	UI.expand(chosen)
	var line := UI.hbox(10, [UI.label(name_of), chosen])
	if facts:
		line.add_child(UI.label(facts, "SmallMuted"))
	line.add_child(UI.label("›", "Muted"))
	var inside := UI.margin(line, 12, 0)
	inside.set_anchors_preset(Control.PRESET_FULL_RECT)
	WorldPicker._let_through(inside)
	var row := UI.button("", "Choice", open_picker.bind(picker))
	row.set_meta("focus_key", key)
	row.disabled = not shell.is_ready_for_commands()
	row.add_child(inside)
	return row


## Opens a picker over the page; the core fills it while it is open.
func open_picker(kind: GDScript) -> void:
	var picker: Picker = kind.new(shell)
	var layer := Popover.new(picker, Picker.WIDTH)
	var proxy := core
	picker.done.connect(shell.close_popover)
	layer.closed.connect(func() -> void: proxy.act("close_routes"))
	shell.open_popover(layer)
	core.act("open_routes")


func _options(preparation: Dictionary) -> Control:
	var sources: Array = []
	var chosen := ""
	for one: Dictionary in preparation.get("power_offers", []):
		var source := str(one.command.choose_power_source.source)
		sources.append([source, str(one.label)])
		if one.is_chosen:
			chosen = source
	var power := Segmented.new(sources, chosen)
	power.chosen.connect(func(value: String) -> void: core.act("choose_power_source", {"source": value}))
	var percent := int(preparation.intensity_percent)
	var less := UI.button("−", "", func() -> void: core.act("choose_intensity", {"percent": percent - 1}))
	var more := UI.button("+", "", func() -> void: core.act("choose_intensity", {"percent": percent + 1}))
	for pair in [[less, "Lower the intensity"], [more, "Raise the intensity"]]:
		pair[0].custom_minimum_size.x = Tokens.TARGET
		pair[0].tooltip_text = pair[1]
		pair[0].set_meta("focus_key", pair[1])
		pair[0].add_theme_font_size_override("font_size", 18)
		for state in ["normal", "hover", "pressed"]:
			var style := ThemeBuilder.box(Color(Tokens.c("text"), 0.0 if state == "normal" else 0.08),
				Tokens.c("line_strong"), 8)
			pair[0].add_theme_stylebox_override(state, style)
	var value := UI.label("%d %%" % percent, "Subtitle")
	value.add_theme_font_override("font", Fonts.face("regular"))
	value.custom_minimum_size.x = 64
	value.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var rows: Array = [
		_option("Mode", UI.label(_mode(preparation.get("ride")), "Muted")),
		_option("Power measured by", power),
		_option("Intensity", UI.hbox(6, [less, value, more])),
	]
	rows.append(_road(preparation))
	return UI.card("Options", rows, 14, "CardRoomy")


func _option(name_of: String, control: Control) -> Control:
	var label := UI.label(name_of)
	UI.expand(label)
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(12, [label, control])
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return row


func _mode(ride: Variant) -> String:
	return Format.text(ride, "kind_text", Format.DASH) if ride else Format.DASH


func _start(preparation: Dictionary) -> Control:
	var box := UI.vbox(10)
	for sentence in preparation.get("missing", []):
		var line := UI.paragraph(str(sentence), "", 1.45)
		line.add_theme_color_override("font_color", Tokens.c("warning"))
		box.add_child(line)
	for sentence in preparation.get("remarks", []):
		box.add_child(UI.paragraph(str(sentence), "", 1.45))
	if preparation.get("failure_text"):
		var failure := UI.paragraph(str(preparation.failure_text), "")
		failure.add_theme_color_override("font_color", Tokens.c("bad_text"))
		box.add_child(failure)
	var start := UI.button("Start", "Primary", func() -> void: core.act("start_ride"), 56)
	start.add_theme_font_size_override("font_size", 18)
	for state in ["normal", "hover", "pressed", "disabled"]:
		var fill := Tokens.c("accent" if state in ["normal", "disabled"] else "accent_hover")
		if state == "disabled":
			fill.a = 0.4
		start.add_theme_stylebox_override(state, ThemeBuilder.box(fill, Color.TRANSPARENT, 10))
	var offer: Variant = preparation.get("start_offer")
	start.disabled = offer == null or offer.refused_text != null or not shell.is_ready_for_commands()
	box.add_child(start)
	return box
