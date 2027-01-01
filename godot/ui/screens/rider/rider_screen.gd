extends SettingsPage
## The rider's figures with their history, the zones and the proposals that wait
## for an answer. Reads `rider`, `proposals` and, for today's date, `calendar`.

## By field: what was typed and refused, and why, said at the field and nowhere else.
var _refused := {}


func watched() -> Array[String]:
	return ["rider", "proposals"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func compose() -> Control:
	var rider := core.object("rider")
	if rider.is_empty():
		return page(UI.label("Waiting for the profile…", "Muted"))
	var narrow := layout_key() == "narrow"
	var left := UI.vbox(20, [_body(rider), _power(rider), _zones(rider), _heart(rider)])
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
			left.move_child(right, 0)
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
	return page(columns, TakeProfileButton.new(core))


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
	_say_refusal(input, field)
	UI.expand(input)
	return input


func _say_refusal(input: TextField, field: String) -> void:
	if not _refused.has(field):
		return
	input.refuse(_refused[field].why, _refused[field].typed)
	input.refused_read.connect(func() -> void: _refused.erase(field))


func _set_figure(text: String, field: String) -> void:
	_refused.erase(field)
	var number := text.replace(",", ".")
	if not number.is_valid_float():
		if not text.is_empty():
			_refuse(field, "“%s” is not a number." % text, text)
		else:
			core.failed.emit("Left empty: the old value stays.")
			refresh()
		return
	var value: Variant = number.to_float()
	if field != "weight_kg" and field != "height_cm":
		value = number.to_int()
	var today: String = core.object("calendar").get("today", Time.get_date_string_from_system())
	_send_figure({"set_figure": {"from": today, "value": {field: value}}}, field, text)


func _send_figure(command: Dictionary, field: String, typed: String) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false):
		_refuse(field, str(result.get("failure", {}).get("message", CoreProxy.REFUSED)), typed)


## A refused figure is said at its field, so it is not also among the app's messages,
## which outlive the page. Where the page was left before the answer came there is no
## field to say it at, and it is said there.
func _refuse(field: String, why: String, typed: String) -> void:
	if not is_inside_tree():
		core.failed.emit(why)
		return
	_refused[field] = {"why": why, "typed": typed}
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
		_refused.erase("bike")
		var number := text.replace(",", ".")
		if not number.is_valid_float():
			if not text.is_empty():
				_refuse("bike", "“%s” is not a number." % text, text)
			else:
				refresh()
		elif not bike:
			_refuse("bike", "There is no bike to set the weight on.", text)
		else:
			var changed: Dictionary = bike.duplicate()
			changed.mass_kg = number.to_float()
			changed.is_default = false
			changed.wheel_circumference_mm = int(changed.wheel_circumference_mm)
			_send_figure({"set_bike": {"bike": changed}}, "bike", text))
	_say_refusal(mass, "bike")
	var parts: Array = [_grid([
		_field(rider, "Weight · kg", "weight_kg"),
		_field(rider, "Height · cm", "height_cm"),
		_field(rider, "Birth year", "birth_year"),
		mass,
	])]
	if rider.get("bike_is_assumed", false):
		parts.append(UI.paragraph("A road bike's weight is assumed until you give one.", "SmallMuted"))
	return UI.card("Body", parts, 14, "CardRoomy")


func _power(rider: Dictionary) -> Control:
	var words := UI.vbox(6)
	words.alignment = BoxContainer.ALIGNMENT_END
	for line in ["ftp_text", "watts_per_kg_text"]:
		if rider.get(line) != null:
			words.add_child(UI.paragraph(str(rider[line]), "Muted", 1.45))
	var field := _field(rider, "FTP · W", "ftp_w")
	field.size_flags_stretch_ratio = 1.0
	UI.expand(words, 3.0)
	var row := UI.hbox(16, [field, words])
	var test: Variant = rider.get("test_offer")
	if test is Dictionary:
		var way := UI.button(str(test.label), "", _take_test.bind(test.command), 32)
		way.disabled = test.refused_text != null
		way.tooltip_text = Format.text(test, "refused_text")
		way.size_flags_vertical = Control.SIZE_SHRINK_END
		row.add_child(way)
	var parts: Array = [row]
	if test is Dictionary and Format.text(test, "about_text"):
		parts.append(UI.paragraph(Format.text(test, "about_text"), "Muted"))
	return UI.card("Power", parts, 14, "CardRoomy")


## Both kinds of zones, as the core tells them: nothing is edited here.
func _zones(rider: Dictionary) -> Control:
	var parts: Array = []
	var power: Array = rider.get("power_zones", [])
	if not power.is_empty():
		parts.append(_zone_row("Power zones", power))
	var heart: Array = rider.get("heart_rate_zones", [])
	if not heart.is_empty():
		parts.append(_zone_row("Heart-rate zones", heart))
	elif Format.text(rider, "heart_rate_zones_missing_text"):
		var missing := str(rider.heart_rate_zones_missing_text)
		parts.append(_zone_group("Heart-rate zones", UI.paragraph(missing, "Muted")))
	return UI.card("Zones", parts, 18, "CardRoomy")


func _zone_group(heading: String, under: Control) -> Control:
	return UI.vbox(8, [UI.label(heading, "Small"), under])


## A swatch, a name where the core gives one, and the range, side by side.
func _zone_row(heading: String, zones: Array) -> Control:
	var bar := UI.hbox(3)
	for zone: Dictionary in zones:
		var swatch := ColorRect.new()
		swatch.color = Tokens.zone(zone.zone)
		swatch.custom_minimum_size.y = 8
		var title := "Z%d %s" % [int(zone.zone), zone.name]
		var name_label := UI.paragraph(title.strip_edges(), "Small", 1.3)
		name_label.add_theme_font_override("font", Fonts.face("medium"))
		var column := UI.vbox(6, [swatch, name_label, UI.paragraph(str(zone.text), "TinyMuted", 1.3)])
		column.custom_minimum_size.x = 20
		bar.add_child(UI.expand(column))
	return _zone_group(heading, bar)


## To the page of the tests, which is the page before riding one.
func _take_test(command: Variant) -> void:
	var result: Dictionary = await core.send(command)
	if result.get("ok", false):
		shell.go("start")


func _heart(rider: Dictionary) -> Control:
	return UI.card("Heart rate", [_grid([
		_field(rider, "Maximum · bpm", "max_heart_rate"),
		_field(rider, "Threshold · bpm", "threshold_heart_rate"),
		_field(rider, "Resting · bpm", "resting_heart_rate"),
	])], 14, "CardRoomy")


func _history(rider: Dictionary) -> Control:
	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 10)
	for item in rider.get("history", []):
		var day := UI.label(str(item.from_text), "Muted")
		day.custom_minimum_size.x = 96
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		grid.add_child(day)
		grid.add_child(UI.paragraph(str(item.text), "", 1.4))
	if grid.get_child_count() == 0:
		grid.columns = 1
		grid.add_child(UI.paragraph("Nothing set yet.", "Muted"))
	return UI.card("History", [grid,
		UI.paragraph("Each ride uses the values of its day.", "SmallMuted")], 14, "CardRoomy")
