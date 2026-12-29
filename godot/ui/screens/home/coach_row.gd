extends PanelContainer
## The coach in one row: his last word cut to a line, how to take back what he
## changed, what waits for an answer, and the field that opens the talk.

## The coach's pane is to be opened, with what was typed here if anything.
signal opened
## An offer beside his word was pressed.
signal wanted(offer: CoreTypes.Offer)

const Parts := preload("res://ui/screens/home/home_parts.gd")


## `stacked` puts the field under the words.
func _init(coach: CoreTypes.CoachSlot, chat: CoachChat, stacked: bool) -> void:
	theme_type_variation = "HomeRow"
	var row := UI.hbox(10, [Parts.middle(UI.caps("Coach"))])
	var line := coach.line
	if line != null:
		row.add_child(Parts.middle(UI.label("· " + line.written_text, "TinyMuted")))
	var said := ""
	if line != null:
		said = line.text
	elif coach.about_text != null:
		said = coach.about_text
	elif chat:
		# Before there is a line of the core, the last thing said here.
		said = chat.last_word()
	said = Markdown.tie(said)
	var words := Parts.line(said.get_slice("\n", 0).replace("**", ""))
	words.tooltip_text = said.replace("**", "")
	words.mouse_filter = Control.MOUSE_FILTER_PASS
	if chat and chat.broken():
		words.text = chat.broken()
		words.tooltip_text = chat.broken()
		words.add_theme_color_override("font_color", Tokens.c("warning"))
		var again := UI.button("Start it again", "Pill", func() -> void: chat.restart(), Tokens.BAR_BUTTON)
		again.set_meta("focus_key", "start the coach again")
		row.add_child(Parts.middle(words))
		row.add_child(Parts.middle(again))
	else:
		row.add_child(Parts.middle(words))
	# A change he made without asking is taken back from here too.
	var offers: Array[CoreTypes.Offer] = []
	if line != null:
		offers = line.offers
	for offer in offers:
		var button := UI.button(offer.label, "Pill", func() -> void: wanted.emit(offer), Tokens.BAR_BUTTON)
		button.set_meta("focus_key", "coach " + offer.action)
		row.add_child(Parts.middle(button))
	if coach.proposals_text != null:
		var waiting := UI.button(coach.proposals_text + " ›", "", func() -> void: opened.emit(),
			Tokens.BAR_BUTTON)
		waiting.add_theme_color_override("font_color", Tokens.c("accent"))
		waiting.set_meta("focus_key", "proposed changes")
		row.add_child(Parts.middle(waiting))
	var ask := UI.button("Ask your coach…", "Field", func() -> void: opened.emit())
	# It looks like a field, and what is typed at it goes on in the pane.
	ask.set_meta("takes_text", true)
	ask.set_meta("focus_key", "ask your coach")
	ask.gui_input.connect(func(event: InputEvent) -> void:
		var key := event as InputEventKey
		if key and key.pressed and key.unicode > 32 and not key.is_command_or_control_pressed():
			ask.accept_event()
			if chat:
				chat.draft += char(key.unicode)
			opened.emit())
	ask.alignment = HORIZONTAL_ALIGNMENT_LEFT
	ask.mouse_default_cursor_shape = Control.CURSOR_IBEAM
	ask.custom_minimum_size.x = 240
	var arrow := UI.label("→")
	arrow.add_theme_color_override("font_color", Tokens.c("accent"))
	arrow.set_anchors_preset(Control.PRESET_RIGHT_WIDE)
	arrow.offset_left = -30
	arrow.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	ask.add_child(arrow)
	if stacked:
		add_child(UI.vbox(8, [row, ask]))
	else:
		row.add_child(Parts.middle(ask))
		add_child(row)
