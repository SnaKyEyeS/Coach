extends VBoxContainer
## A planned session, from its card: what it is, its profile, and what can be
## done with it. Not in a mock-up: a choice the owner can reverse.

signal close_wanted
## A command of the core about this session, to be sent.
signal command_wanted(name: String, arguments: Dictionary)
signal ride_wanted(session: String)

## How many days ahead a session can be moved to here.
const DAYS := 14

var _id := ""


func _init(card: Dictionary, date: String, today: String) -> void:
	_id = str(card.session)
	add_theme_constant_override("separation", 20)
	var numbers: Dictionary = card.numbers
	var facts := PackedStringArray([Format.weekday_date(date), Format.span(numbers.get("duration"))])
	if numbers.get("load") != null:
		facts.append("estimated load " + Format.whole(numbers.load))
	if card.status != "planned":
		facts.append(str(card.status_text))
	var title := UI.vbox(6, [UI.paragraph(str(card.title), "Title", 1.2),
		UI.paragraph(" · ".join(facts), "Muted")])
	var close := UI.icon_button("×", "Close", func() -> void: close_wanted.emit(), 22)
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	add_child(UI.hbox(16, [UI.expand(title), close]))
	for words in [Format.text(card, "description"), Format.text(card, "notes")]:
		if words and words != Format.text(card, "title"):
			add_child(UI.paragraph(words, "", 1.45))
			if words == Format.text(card, "notes"):
				break
	if not card.get("blocks", []).is_empty():
		add_child(ProfileView.new(card.blocks, 120, 3.0, 3.0, "Workout profile"))
	add_child(_actions(card, date, today))


func _actions(card: Dictionary, date: String, today: String) -> Control:
	var skipped: bool = card.status == "skipped"
	var ride := UI.button("Ride", "Primary", func() -> void: ride_wanted.emit(_id))
	ride.custom_minimum_size.x = 140
	var days := UI.flow(8)
	var move := UI.button("Move", "", func() -> void: days.visible = not days.visible)
	var skip := UI.button("Restore" if skipped else "Skip", "",
		func() -> void: command_wanted.emit("restore_session" if skipped else "skip_session", {"id": _id}))
	for i in DAYS:
		var day := Dates.add_days(today, i)
		if day != date:
			days.add_child(UI.button(Format.weekday_date(day).get_slice(" 20", 0), "Pill",
				func() -> void: command_wanted.emit("move_session", {"id": _id, "to": day})))
	days.visible = false
	days.name = "Days"
	return UI.vbox(14, [UI.flow(10, [ride, move, skip]), days])
