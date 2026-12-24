extends Screen
## Before the ride: what is about to be ridden, the devices, the few options and
## Start. Reads the `preparation` area.

## The road of a ride in no world and on no route of the library.
const FLAT := "flat"


func watched() -> Array[String]:
	return ["preparation", "worlds", "library"]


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
	if ride.get("planned_day"):
		facts.append("planned for " + ride.planned_day)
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
		if workout.get("problem"):
			box.add_child(UI.paragraph(str(workout.problem), "Muted"))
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
		var state := UI.label(Format.text(entry, "connection_text") if known else "", "SmallMuted")
		if connection == "connected":
			state.add_theme_color_override("font_color", Tokens.c("good"))
		var row := UI.hbox(14, [DeviceStatus.dot_of(connection, 10), words, state])
		rows.add_child(UI.margin(row, 0, 14))
		rows.add_child(UI.rule())
	var change := UI.button("Change devices", "", func() -> void: shell.go("devices"))
	change.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	rows.add_child(UI.margin(change, 0, 12, 0, 0))
	return UI.panel("CardRoomy", rows)


## Where to ride. The next two functions turn what the core says today into what
## the picker takes; they go when `preparation` gives worlds with their routes.
func _road(preparation: Dictionary) -> Control:
	var place: Variant = preparation.get("place")
	var course: Variant = preparation.get("course")
	var world_id := ""
	var route_id := FLAT
	if place is Dictionary and place.has("world"):
		world_id = str(place.world)
		route_id = ""
	elif place is Dictionary and place.has("course"):
		route_id = str(place.course.get("library", ""))
	var roads: Array = [{"id": FLAT, "name": "Flat road", "length_m": null, "climb_m": null}]
	for entry in core.object("library").get("courses", []):
		roads.append({"id": str(entry.id), "name": entry.data.name, "length_m": entry.data.length_m,
			"climb_m": entry.data.ascent_m})
	var worlds: Array = [{"id": "", "name": "No world", "routes": roads}]
	for world in core.object("worlds").get("worlds", []):
		# The route's own name is only told of the chosen one.
		var named: Variant = course.name if course and str(world.id) == world_id else world.name
		worlds.append({"id": str(world.id), "name": str(world.name), "routes": [
			{"id": "", "name": named, "length_m": world.length_m, "climb_m": world.climb_m}]})
	var picker := RoadPicker.new(worlds, world_id, route_id)
	picker.chosen.connect(_choose_road)
	return picker


func _choose_road(world_id: String, route_id: String) -> void:
	var place: Variant = {"world": world_id}
	if world_id.is_empty():
		place = "numbers" if route_id == FLAT else {"course": {"library": route_id}}
	core.act("choose_place", {"place": place})


func _options(preparation: Dictionary) -> Control:
	var sources: Array = []
	for source in preparation.get("power_sources", []):
		sources.append([str(source.value), str(source.label)])
	var power := Segmented.new(sources, str(preparation.power_source))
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
	if preparation.get("failure"):
		var failure := UI.paragraph(str(preparation.failure), "")
		failure.add_theme_color_override("font_color", Tokens.c("bad_text"))
		box.add_child(failure)
	var start := UI.button("Start", "Primary", func() -> void: core.act("start_ride"), 56)
	start.add_theme_font_size_override("font_size", 18)
	for state in ["normal", "hover", "pressed", "disabled"]:
		var fill := Tokens.c("accent" if state in ["normal", "disabled"] else "accent_hover")
		if state == "disabled":
			fill.a = 0.4
		start.add_theme_stylebox_override(state, ThemeBuilder.box(fill, Color.TRANSPARENT, 10))
	start.disabled = not preparation.get("can_start", false) or not shell.is_ready_for_commands()
	box.add_child(start)
	return box
