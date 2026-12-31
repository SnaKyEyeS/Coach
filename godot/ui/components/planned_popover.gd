extends VBoxContainer
## A planned session, from its card: what it is, its profile, and what can be
## done with it. `compact` is it as one of several of a day: without its notes and
## without a way to close. Not in a mock-up: a choice the owner can reverse.

signal close_wanted
## A command of the core about this session, to be sent.
signal command_wanted(name: String, arguments: Dictionary)
signal ride_wanted(session: String)
## It differs from intervals.icu, and the list is wanted at its row.
signal difference_wanted(id: String)

var _id := ""
## "Ride" is filled where it is the pop-up's one session.
var _ride_look := "Primary"


func _init(card: Dictionary, compact := false, difference := {}) -> void:
	_id = str(card.session)
	if compact:
		_ride_look = ""
	add_theme_constant_override("separation", 8 if compact else 20)
	var numbers: Dictionary = card.numbers
	var title := UI.vbox(2 if compact else 6, [
		UI.paragraph(str(card.title), "Subtitle" if compact else "Title", 1.2),
		UI.paragraph(str(card.facts_text), "Muted")])
	# Said of one of a day of several, where the plans are more than one.
	var plan := Format.text(card, "plan_name")
	if plan:
		title.add_child(UI.label(plan, "TinyMuted"))
	var head := UI.hbox(16, [UI.expand(title)])
	if not compact:
		var close := UI.icon_button("×", "Close", func() -> void: close_wanted.emit(), 22)
		close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		head.add_child(close)
	add_child(head)
	# Why there is no load to show, in the core's words.
	var no_ftp := Format.text(numbers, "no_ftp_text")
	if no_ftp:
		add_child(UI.paragraph(no_ftp, "SmallMuted", 1.4))
	if not compact:
		for words in [Format.text(card, "description"), Format.text(card, "notes")]:
			if words and words != Format.text(card, "title"):
				add_child(UI.paragraph(words, "", 1.45))
				if words == Format.text(card, "notes"):
					break
	if not card.get("blocks", []).is_empty():
		add_child(ProfileView.new(card.blocks, 40 if compact else 120, 3.0, 3.0, "Workout profile"))
	if not difference.is_empty():
		add_child(_differs(difference))
	add_child(_actions(card))


## One line that it differs, and the way to answer it.
func _differs(difference: Dictionary) -> Control:
	var words := UI.paragraph(str(difference.session_text), "SmallMuted", 1.4)
	words.add_theme_color_override("font_color", Tokens.c("warning"))
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var open := UI.button("Settle…", "Link",
		func() -> void: difference_wanted.emit(str(difference.id)))
	open.set_meta("focus_key", "differs " + _id)
	var row := UI.hbox(8, [UI.expand(words), open])
	row.name = "Differs"
	return row


## The buttons the core says the card has.
func _actions(card: Dictionary) -> Control:
	var actions: Array = card.get("actions", [])
	var buttons: Array = []
	if "ride" in actions:
		var ride := UI.button("Ride", _ride_look, func() -> void: ride_wanted.emit(_id))
		ride.custom_minimum_size.x = 140
		ride.set_meta("focus_key", "ride " + _id)
		buttons.append(ride)
	for one in [["skip", "Skip", "skip_session"], ["restore", "Restore", "restore_session"]]:
		if one[0] in actions:
			var button := UI.button(one[1], "",
				func() -> void: command_wanted.emit(one[2], {"id": _id}))
			button.set_meta("focus_key", "%s %s" % [one[0], _id])
			buttons.append(button)
	return UI.flow(10, buttons)
