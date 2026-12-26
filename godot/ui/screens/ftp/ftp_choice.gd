extends VBoxContainer
## The FTP tests side by side, the chosen one marked, and the past ones under
## them. It stands on the left of the page before the ride, in the place of the
## workout. `page` is `preparation.test_page`.

## An offer's command, to be sent as it is.
signal command_wanted(command: Variant)
## A past test is to be looked at.
signal ride_wanted(id: String)
signal back_wanted


## `narrow` puts the cards one under the other; `low` draws them flatter.
func _init(page: Dictionary, narrow: bool, low: bool) -> void:
	name = "FtpChoice"
	add_theme_constant_override("separation", 10 if low else 12)
	var back := UI.button("‹ Calendar", "Back", func() -> void: back_wanted.emit())
	back.set_meta("focus_key", "back")
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	add_child(back)
	add_child(UI.vbox(2, [UI.paragraph("FTP test", "H1", 1.2),
		UI.paragraph(Format.text(page, "head_text"), "Muted")]))
	var cards := BoxContainer.new()
	cards.vertical = narrow
	cards.add_theme_constant_override("separation", 12)
	for test: Dictionary in page.tests:
		cards.add_child(UI.expand(_card(test, low)))
	add_child(cards)
	var past: Array = page.get("past_tests", [])
	if not past.is_empty():
		add_child(_past(past))


## A workout's drawing in its frame; the result's page draws one too.
static func framed(blocks: Array, height: float, description: String) -> Control:
	var frame := PanelContainer.new()
	frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line"), 10), 13, 13))
	frame.add_child(ProfileView.new(blocks, height, 2.0, 2.0, description))
	return frame


## The whole card takes the test: a button lies over it.
func _card(test: Dictionary, low: bool) -> Control:
	var offer: Dictionary = test.offer
	var inside := UI.vbox(8, [UI.hbox(12, [UI.expand(UI.label(str(test.name), "Lead")),
		UI.label(str(test.duration_text), "SmallMuted")]),
		framed(test.workout.blocks, 60 if low else 100, "%s profile" % test.name)])
	var about := Format.text(offer, "about_text")
	if about:
		inside.add_child(UI.paragraph(about, "SmallMuted", 1.4))
	var refused := Format.text(offer, "refused_text")
	if refused:
		var why := UI.paragraph(refused, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		inside.add_child(why)
	var chosen: bool = offer.is_chosen
	var over := Button.new()
	over.name = "Take " + str(test.protocol)
	over.set_meta("focus_key", "test " + str(test.protocol))
	over.disabled = not refused.is_empty()
	for state in ["normal", "pressed", "disabled"]:
		over.add_theme_stylebox_override(state, StyleBoxEmpty.new())
	over.add_theme_stylebox_override("hover", ThemeBuilder.box(
		Color(Tokens.c("text"), 0.0 if chosen or over.disabled else 0.04), Color.TRANSPARENT, 10))
	over.add_theme_stylebox_override("focus", ThemeBuilder.focus_ring(10))
	if not chosen and not over.disabled:
		over.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	over.pressed.connect(func() -> void:
		if not chosen:
			command_wanted.emit(offer.command))
	var card := PanelContainer.new()
	card.add_theme_stylebox_override("panel", StyleBoxEmpty.new())
	card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	card.add_child(UI.panel("CardAccent" if chosen else "CardRoomy", inside))
	card.add_child(over)
	return card


func _past(past: Array) -> Control:
	var rows: Array = []
	for test: Dictionary in past:
		var said := Format.text(test, "ftp_text")
		var row := UI.hbox(12, [UI.label(str(test.date_text), "SmallMuted"),
			UI.expand(UI.label(str(test.name), "Small")),
			UI.label(said if said else Format.text(test, "outcome"), "Small")])
		for offer: Dictionary in test.get("offers", []):
			if offer.action != CoreTypes.Action.OPEN:
				continue
			var id := str(test.ride)
			var open := UI.button(str(offer.label), "Link", func() -> void: ride_wanted.emit(id), 24)
			open.set_meta("focus_key", "past " + id)
			row.add_child(open)
		rows.append(row)
	return UI.card("Past tests", rows, 6)
