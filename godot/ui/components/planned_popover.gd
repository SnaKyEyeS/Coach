extends VBoxContainer
## A planned session, from its card: what it is, its profile, and what can be
## done with it. Not in a mock-up: a choice the owner can reverse.

signal close_wanted
## A command of the core about this session, to be sent.
signal command_wanted(name: String, arguments: Dictionary)
signal ride_wanted(session: String)

var _id := ""
var _in_plan := {}


func _init(card: Dictionary, date: String, calendar: Dictionary, in_plan := {}) -> void:
	_id = str(card.session)
	_in_plan = in_plan
	add_theme_constant_override("separation", 20)
	var numbers: Dictionary = card.numbers
	var title := UI.vbox(6, [UI.paragraph(str(card.title), "Title", 1.2),
		UI.paragraph(str(card.facts_text), "Muted")])
	var close := UI.icon_button("×", "Close", func() -> void: close_wanted.emit(), 22)
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	add_child(UI.hbox(16, [UI.expand(title), close]))
	# Why there is no load to show, in the core's words.
	var no_ftp := Format.text(numbers, "no_ftp_text")
	if no_ftp:
		add_child(UI.paragraph(no_ftp, "SmallMuted", 1.4))
	for words in [Format.text(card, "description"), Format.text(card, "notes")]:
		if words and words != Format.text(card, "title"):
			add_child(UI.paragraph(words, "", 1.45))
			if words == Format.text(card, "notes"):
				break
	if not card.get("blocks", []).is_empty():
		add_child(ProfileView.new(card.blocks, 120, 3.0, 3.0, "Workout profile"))
	add_child(_actions(card, date, calendar.get("days_to_come", [])))


## The buttons the core says the card has.
func _actions(card: Dictionary, date: String, to_come: Array) -> Control:
	var actions: Array = card.get("actions", [])
	var buttons: Array = []
	var days := UI.flow(8)
	if "ride" in actions:
		var ride := UI.button("Ride", "Primary", func() -> void: ride_wanted.emit(_id))
		ride.custom_minimum_size.x = 140
		buttons.append(ride)
	var places: Control = days
	if "move" in actions and not _in_plan.is_empty():
		if _in_plan.session.is_draggable:
			var in_plan := PlanMove.new(_in_plan.plan, _in_plan.session)
			in_plan.chosen.connect(func(command: Dictionary) -> void:
				command_wanted.emit(command.keys()[0], command.values()[0]))
			places = in_plan
			buttons.append(UI.button("Move", "", func() -> void: places.visible = not places.visible))
	elif "move" in actions:
		buttons.append(UI.button("Move", "", func() -> void: days.visible = not days.visible))
		for day: Dictionary in to_come:
			if str(day.date) != date:
				days.add_child(UI.button(str(day.label), "Pill",
					func() -> void: command_wanted.emit("move_session", {"id": _id, "to": str(day.date)})))
	for one in [["skip", "Skip", "skip_session"], ["restore", "Restore", "restore_session"]]:
		if one[0] in actions:
			buttons.append(UI.button(one[1], "",
				func() -> void: command_wanted.emit(one[2], {"id": _id})))
	places.visible = false
	days.name = "Days"
	if places != days:
		days.free()
	return UI.vbox(14, [UI.flow(10, buttons), places])
