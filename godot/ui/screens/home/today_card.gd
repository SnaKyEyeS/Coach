extends PanelContainer
## What today holds: its session or sessions, or that nothing is planned, with
## tomorrow's.

## An offer of the card was pressed.
signal wanted(offer: CoreTypes.Offer)

const Parts := preload("res://ui/screens/home/home_parts.gd")


## `shape` is the least height of a workout's picture; `stacked` puts the parts
## of one of two sessions under each other.
func _init(today: CoreTypes.HomeToday, tomorrow: Array[CoreTypes.HomeTomorrow], shape: float,
		stacked: bool) -> void:
	theme_type_variation = "HomeToday"
	var sessions := today.sessions
	var from := ""
	if sessions.size() == 1 and sessions[0].plan_name != null:
		from = sessions[0].plan_name
	elif today.sessions_text != null:
		from = today.sessions_text
	var head := UI.hbox(8, [UI.expand(Parts.accent_caps("Today")), UI.label(from, "SmallMuted")])
	var box := UI.vbox(8, [head])
	if sessions.is_empty():
		_nothing(box, today, tomorrow)
	elif sessions.size() == 1:
		_one(box, sessions[0], shape)
	else:
		for i in sessions.size():
			if i > 0:
				box.add_child(UI.rule())
			box.add_child(_row(sessions[i], shape, stacked))
	add_child(box)


func _one(box: VBoxContainer, session: CoreTypes.HomeSession, shape: float) -> void:
	var facts := PackedStringArray([session.facts_text])
	if session.about_text != null:
		facts.append(session.about_text)
	box.add_child(UI.vbox(0, [Parts.line(session.title, "Title"), Parts.line(" · ".join(facts), "Muted")]))
	var picture := ProfileView.new(Parts.raw_blocks(session.blocks), shape, 3.0, 3.0, "Workout profile")
	box.add_child(UI.expand_down(picture))
	var row := UI.hbox(14)
	var button := _button(session)
	if button:
		button.custom_minimum_size.x = 260
		row.add_child(button)
	if session.status == CoreTypes.CardStatus.DONE:
		row.add_child(_done(session))
	if row.get_child_count() > 0:
		box.add_child(row)


## One session of several: its words, its shape, its button.
func _row(session: CoreTypes.HomeSession, shape: float, stacked: bool) -> Control:
	var words := UI.vbox(1, [Parts.line(session.title, "Subtitle"), Parts.line(session.facts_text, "Muted")])
	if session.plan_name != null:
		words.add_child(Parts.line(session.plan_name, "TinyMuted"))
	if session.status == CoreTypes.CardStatus.DONE:
		words.add_child(_done(session))
	words.custom_minimum_size.x = 170 if stacked else 240
	var picture := ProfileView.new(Parts.raw_blocks(session.blocks), maxf(shape, 44), 2.0, 2.0,
		"Workout profile")
	UI.expand(picture)
	var line := UI.hbox(14, [Parts.middle(words), Parts.middle(picture)])
	var button := _button(session)
	if button:
		button.custom_minimum_size.x = 100 if stacked else 120
		line.add_child(Parts.middle(button))
	UI.expand_down(line)
	return line


func _button(session: CoreTypes.HomeSession) -> Button:
	if session.offer == null:
		return null
	var button := Parts.offer_button(session.offer, func(offer: CoreTypes.Offer) -> void:
		wanted.emit(offer), "today " + session.id, Tokens.TARGET_MAIN)
	button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	return button


## That it has been ridden, with a green dot.
func _done(session: CoreTypes.HomeSession) -> Control:
	var words := UI.label(session.status_text)
	words.add_theme_color_override("font_color", Tokens.c("good"))
	return Parts.middle(UI.hbox(8, [DeviceStatus.Dot.new(Tokens.c("good"), false), words]))


func _nothing(box: VBoxContainer, today: CoreTypes.HomeToday,
		tomorrow: Array[CoreTypes.HomeTomorrow]) -> void:
	if today.head_text != null:
		box.add_child(UI.label(today.head_text, "Title"))
	if today.empty_text != null:
		box.add_child(UI.paragraph(today.empty_text, "Muted"))
	box.add_child(UI.expand_down(UI.spacer()))
	if tomorrow.is_empty():
		return
	box.add_child(UI.rule())
	var rows := UI.vbox(8)
	for i in tomorrow.size():
		var next := tomorrow[i]
		var words := UI.vbox(1, [UI.caps("Tomorrow") if i == 0 else null,
			Parts.line(next.title, "Subtitle"), Parts.line(next.facts_text, "SmallMuted")])
		var picture := ProfileView.new(Parts.raw_blocks(next.blocks), 34, 1.0, 1.0)
		picture.custom_minimum_size.x = 200
		rows.add_child(UI.hbox(14, [UI.expand(words), Parts.middle(picture)]))
	box.add_child(rows)
