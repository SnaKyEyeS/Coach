extends Screen
## Before the ride: what is about to be ridden, the devices, the few options and
## Start. Reads the `preparation` area.

const ROLES := {"trainer": "Trainer", "power_reference": "Power", "heart_rate": "Heart rate",
	"cadence": "Cadence"}
const STATES := {"connected": "Ready", "searching": "Searching…", "lost": "Lost", "silent": "No signal"}


func watched() -> Array[String]:
	return ["preparation", "worlds"]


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
			ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line"), 10), 17, 17))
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
		var name_text: String = ROLES.get(entry.role, str(entry.role))
		if entry.get("device"):
			name_text += " · " + entry.device
		var name_label := UI.paragraph(name_text, "", 1.3)
		name_label.add_theme_font_override("font", Fonts.face("medium"))
		var words := UI.vbox(3, [name_label, UI.paragraph(str(entry.text), "SmallMuted", 1.3)])
		UI.expand(words)
		var connection: Variant = entry.get("connection")
		var state := UI.label(STATES.get(connection, "Not set"), "SmallMuted")
		if connection == "connected":
			state.add_theme_color_override("font_color", Tokens.c("good"))
		var row := UI.hbox(14, [DeviceStatus.dot_of(connection, 10), words, state])
		rows.add_child(UI.margin(row, 0, 14))
		rows.add_child(UI.rule())
	var change := UI.button("Change devices", "", func() -> void: shell.go("devices"))
	change.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	rows.add_child(UI.margin(change, 0, 12, 0, 0))
	return UI.panel("CardRoomy", rows)


## Where to ride: nowhere in particular, or a world. The picker with pictures
## waits for the owner's review of its mock-up.
func _places(place: Variant) -> Control:
	var worlds: Array = core.object("worlds").get("worlds", [])
	if worlds.is_empty():
		return null
	var chosen := ""
	if place is Dictionary and place.has("world"):
		chosen = str(place.world)
	var row := UI.flow(8)
	var choices: Array = [["", "No place"]]
	for world in worlds:
		choices.append([str(world.id), str(world.name)])
	if place is Dictionary and place.has("course"):
		chosen = "course"
		choices.append(["course", "The course"])
	for choice in choices:
		var id: String = choice[0]
		var button := UI.button(choice[1], "Primary" if id == chosen else "Pill", func() -> void:
			if id != "course":
				core.act("choose_place", {"place": {"world": id} if id else "numbers"}))
		button.set_meta("focus_key", "place " + id)
		row.add_child(button)
	return UI.vbox(8, [UI.label("Where", "Muted"), row])


func _options(preparation: Dictionary) -> Control:
	var power := Segmented.new([["power_meter", "Pedals"], ["trainer", "Trainer"]], preparation.power_source)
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
	var places := _places(preparation.get("place"))
	if places:
		rows.append(places)
	return UI.card("Options", rows, 14, "CardRoomy")


func _option(name_of: String, control: Control) -> Control:
	var label := UI.label(name_of)
	UI.expand(label)
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(12, [label, control])
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return row


func _mode(ride: Variant) -> String:
	if not ride:
		return Format.DASH
	var kind: Variant = ride.get("kind")
	if kind is String:
		return {"workout": "ERG: the trainer holds the target", "free": "Free ride",
			"course": "Course: the trainer follows the road"}.get(kind, kind.capitalize())
	if kind is Dictionary and kind.has("ftp_test"):
		return "FTP test"
	if kind is Dictionary and kind.has("slope"):
		return "Fixed slope"
	return "Fixed brake level"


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
	for entry in preparation.get("devices", []):
		if entry.role == "heart_rate" and entry.get("device") and entry.get("connection") != "connected" \
				and preparation.get("can_start", false):
			box.add_child(UI.paragraph(
				"You can start without the heart-rate strap; it joins the ride when it appears.", "SmallMuted"))
	return box
