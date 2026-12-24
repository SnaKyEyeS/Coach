extends Screen
## The rider's figures with their history, the zones and the proposals that wait
## for an answer. Reads `rider`, `proposals` and, for today's date, `calendar`.

func watched() -> Array[String]:
	return ["rider", "proposals"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func escape() -> void:
	shell.go("home")


func compose() -> Control:
	var rider := core.object("rider")
	if rider.is_empty():
		return UI.margin(UI.label("Waiting for the profile…", "Muted"), 24, 24)
	var narrow := layout_key() == "narrow"
	var title := UI.label("Rider", "H2")
	var left := UI.vbox(20, [title, _body(rider), _power(rider), _heart(rider)])
	if not rider.get("past_tests", []).is_empty():
		left.add_child(_tests(rider.past_tests))
	var right := UI.vbox(16)
	for proposal in core.object("proposals").get("pending", []):
		if _about_profile(proposal):
			var card := ProposalPanel.new(proposal, "profile")
			card.answered.connect(func(id: String, accept: bool) -> void:
				core.act("accept" if accept else "decline", {"id": id} if accept else {"id": id, "note": ""}))
			right.add_child(card)
	for proposal in _lately_applied():
		var card := ProposalPanel.new(proposal, "profile")
		card.undo_wanted.connect(func(id: String) -> void: core.act("undo", {"id": id}))
		right.add_child(card)
	if not narrow:
		right.add_child(_history(rider))
	else:
		# What awaits an answer comes before the figures, not after them.
		left.add_child(_history(rider))
		if right.get_child_count() > 0:
			left.add_child(right)
			left.move_child(right, title.get_index() + 1)
		else:
			right.free()
		right = null
	var columns := BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	columns.add_child(UI.expand(left))
	if right:
		columns.add_child(right)
	left.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	if not narrow:
		right.custom_minimum_size.x = 340
		right.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	var scroll := UI.scroll(UI.margin(columns, 24, 24))
	scroll.set_meta("scroll_key", "page")
	return scroll


## The latest changes of the profile that can still be taken back, two at most.
func _lately_applied() -> Array:
	return core.object("proposals").get("recent", []).filter(func(p: Dictionary) -> bool:
		return p.get("can_undo", false) and _about_profile(p)).slice(0, 2)


## Calendar changes go to the calendar; the core says what a proposal is about.
func _about_profile(proposal: Dictionary) -> bool:
	return "rider" in proposal.get("topics", [])


func _figure(rider: Dictionary, field: String) -> Variant:
	for figure in rider.get("figures", []):
		if figure.field == field:
			return figure.get("current")
	return null


func _field(rider: Dictionary, label: String, field: String) -> TextField:
	var current: Variant = _figure(rider, field)
	var value := Format.plain(current.value.get(field)) if current else ""
	var input := TextField.new(label, value, field)
	input.committed.connect(_set_figure.bind(field))
	UI.expand(input)
	return input


func _set_figure(text: String, field: String) -> void:
	var number := text.replace(",", ".")
	if not number.is_valid_float():
		if not text.is_empty():
			core.failed.emit("“%s” is not a number." % text)
		else:
			core.failed.emit("An emptied field changes nothing: the value set before stays.")
		refresh()
		return
	var value: Variant = number.to_float()
	if field != "weight_kg" and field != "height_cm":
		value = number.to_int()
	var today: String = core.object("calendar").get("today", Time.get_date_string_from_system())
	var result: Dictionary = await core.act("set_figure", {"from": today, "value": {field: value}})
	if not result.get("ok", false) and is_inside_tree():
		refresh()


func _grid(fields: Array) -> GridContainer:
	var grid := GridContainer.new()
	grid.columns = 4
	grid.add_theme_constant_override("h_separation", 16)
	grid.add_theme_constant_override("v_separation", 16)
	for field in fields:
		grid.add_child(field)
	while grid.get_child_count() < 4:
		grid.add_child(UI.expand(Control.new()))
	return grid


func _body(rider: Dictionary) -> Control:
	var bike: Variant = rider.get("bike")
	var mass := TextField.new("Bike weight · kg (assumed)" if rider.get("bike_is_assumed", false) else "Bike weight · kg", Format.plain(bike.mass_kg) if bike else "", "bike")
	UI.expand(mass)
	mass.committed.connect(func(text: String) -> void:
		var number := text.replace(",", ".")
		if not number.is_valid_float():
			if not text.is_empty():
				core.failed.emit("“%s” is not a number." % text)
			refresh()
		elif not bike:
			core.failed.emit("The bike’s weight cannot be set yet: the core has no bike to change.")
			refresh()
		else:
			var changed: Dictionary = bike.duplicate()
			changed.mass_kg = number.to_float()
			changed.is_default = false
			changed.wheel_circumference_mm = int(changed.wheel_circumference_mm)
			core.act("set_bike", {"bike": changed}))
	var parts: Array = [_grid([
		_field(rider, "Weight · kg", "weight_kg"),
		_field(rider, "Height · cm", "height_cm"),
		_field(rider, "Birth year", "birth_year"),
		mass,
	])]
	if rider.get("bike_is_assumed", false):
		parts.append(UI.paragraph("A usual road bike is assumed until you give its weight.", "SmallMuted"))
	return UI.card("Body", parts, 14, "CardRoomy")


func _power(rider: Dictionary) -> Control:
	var ftp: Variant = _figure(rider, "ftp_w")
	var lines := PackedStringArray()
	if ftp:
		var line := "Set on %s." % Format.date(ftp.from)
		if rider.get("next_test"):
			line += " Next test planned %s." % rider.next_test.day
		lines.append(line)
	if rider.get("watts_per_kg") != null:
		lines.append("%s W/kg" % Format.one_decimal(rider.watts_per_kg))
	var words := UI.vbox(6)
	words.alignment = BoxContainer.ALIGNMENT_END
	for line in lines:
		words.add_child(UI.paragraph(line, "Muted", 1.45))
	var field := _field(rider, "FTP · W", "ftp_w")
	field.size_flags_stretch_ratio = 1.0
	UI.expand(words, 3.0)
	var row := UI.hbox(16, [field, words])
	var parts: Array = [row]
	if not ftp:
		for test: Dictionary in rider.get("tests", []):
			if test.protocol == "ramp" and test.get("unavailable") == null:
				var ride := UI.button("Ride the ramp test", "", _ride_test.bind("ramp"))
				parts.append(UI.vbox(8, [UI.paragraph("Not known? The ramp test measures it (%s)." % Format.span(test.get("duration")), "Muted"),
					UI.hbox(0, [ride])]))
	var zones: Array = rider.get("power_zones", [])
	if not zones.is_empty():
		var bar := UI.hbox(3)
		for i in zones.size():
			var zone: Dictionary = zones[i]
			var swatch := ColorRect.new()
			swatch.color = Tokens.zone(zone.zone)
			swatch.custom_minimum_size.y = 8
			var name_label := UI.paragraph("Z%d %s" % [int(zone.zone), zone.name], "Small", 1.3)
			name_label.add_theme_font_override("font", Fonts.face("medium"))
			var column := UI.vbox(6, [swatch, name_label, UI.paragraph(str(zone.text), "TinyMuted", 1.3)])
			column.custom_minimum_size.x = 20
			bar.add_child(UI.expand(column))
		parts.append(bar)
	return UI.card("Power", parts, 14, "CardRoomy")


func _ride_test(protocol: String) -> void:
	var result: Dictionary = await core.act("choose", {"ride": {"ftp_test": protocol}})
	if result.get("ok", false):
		shell.go("start")


func _heart(rider: Dictionary) -> Control:
	return UI.card("Heart rate", [_grid([
		_field(rider, "Maximum · bpm", "max_heart_rate"),
		_field(rider, "Threshold · bpm", "threshold_heart_rate"),
		_field(rider, "Resting · bpm", "resting_heart_rate"),
	])], 14, "CardRoomy")


## The tests ridden, the latest first, as the core words them.
func _tests(tests: Array) -> Control:
	var list := UI.vbox(10)
	for test in tests:
		var found := Format.text(test, "proposed")
		if found.is_empty() and test.get("result"):
			found = "FTP " + Format.whole(test.result.ftp_w, "W")
		var words := PackedStringArray()
		for piece in [str(test.name), found, Format.text(test, "outcome")]:
			if piece:
				words.append(piece)
		var day := UI.label(str(test.day), "Muted")
		day.custom_minimum_size.x = 140
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		list.add_child(UI.hbox(12, [day, UI.expand(UI.paragraph(" · ".join(words), "", 1.4))]))
	return UI.card("Past tests", [list], 14, "CardRoomy")


func _history(rider: Dictionary) -> Control:
	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 10)
	for item in rider.get("history", []):
		var day := UI.label(Format.date(item.entry.from), "Muted")
		day.custom_minimum_size.x = 96
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		grid.add_child(day)
		grid.add_child(UI.paragraph(str(item.text), "", 1.4))
	if grid.get_child_count() == 0:
		grid.columns = 1
		grid.add_child(UI.paragraph("Nothing set yet.", "Muted"))
	return UI.card("History", [grid,
		UI.paragraph("Each ride is analysed with the values that applied on its day.", "SmallMuted")], 14, "CardRoomy")
