class_name PlanMove
extends VBoxContainer
## "Move to" of a session in its plan, for whoever does not drag: a week, then a
## day of it.

signal chosen(command: Dictionary)


## `plan` is the opened plan, `session` one of its sessions.
func _init(plan: Dictionary, session: Dictionary) -> void:
	add_theme_constant_override("separation", 10)
	name = "PlanMove"
	var weeks := OptionButton.new()
	weeks.name = "Weeks"
	weeks.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	for week: Dictionary in plan.move_weeks:
		weeks.add_item(str(week.label), int(week.week))
	weeks.select(weeks.get_item_index(int(session.week)))
	var days := UI.flow(8)
	var buttons: Array[Button] = []
	for day: Dictionary in plan.move_days:
		var button := UI.button(str(day.label), "Pill", func() -> void:
			chosen.emit({"move_plan_session": {"id": str(session.id), "week": weeks.get_selected_id(),
				"weekday": str(day.weekday)}}))
		button.set_meta("weekday", str(day.weekday))
		buttons.append(button)
		days.add_child(button)
	# Where it is already is no move.
	var mark := func(_index := 0) -> void:
		for button in buttons:
			button.disabled = weeks.get_selected_id() == int(session.week) \
				and button.get_meta("weekday") == str(session.weekday)
	weeks.item_selected.connect(mark)
	mark.call()
	add_child(weeks)
	add_child(days)
