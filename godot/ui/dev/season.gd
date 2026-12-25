class_name Season
extends RefCounted
## Example data for the plan page, beside the mock-up's: the weeks and phases are
## what a core said of the example plan (`fixtures/season_plan.json`), the loads
## done in the first weeks are made up, and a week's days are the calendar's.

const DONE := [182.0, 289.0]


## Gives the stage's areas `plan` and `plan_week`, the week of `monday` open.
static func set_up(stage: Stage, monday := "") -> void:
	var plan := plan_state()
	stage.fixture.set_area("plan", plan)
	stage.fixture.set_area("plan_week", week_state(stage.fixture.object_of("calendar"), plan, monday))


static func plan_state() -> Dictionary:
	var plan: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/season_plan.json"))
	var weeks: Array = plan.active.weeks
	for i in weeks.size():
		var week: Dictionary = weeks[i]
		week.open = _offer("open", "Open", {"open_plan_week": {"date": week.monday_date}})
		week.totals.detail_texts = ["Load %s" % week.totals.planned_load_text]
		if i < DONE.size():
			week.totals.done_load = DONE[i]
		week.facts_text = "%s · load %s planned" % [week.monday_text, week.totals.planned_load_text]
		if i < DONE.size():
			week.facts_text += " · %d done" % DONE[i]
	var active: Dictionary = plan.active
	active.facts_text = "%s · %s" % [active.goal_text, active.week_text]
	active.notes_start_text = str(active.notes).get_slice("\n", 0)
	for one: Dictionary in plan.plans:
		one.file_name = "%s.json" % active.goal.name
	return plan


static func week_state(calendar: Dictionary, plan: Dictionary, monday := "") -> Dictionary:
	var active: Dictionary = plan.active
	var index := int(active.current_week)
	for i in active.weeks.size():
		if active.weeks[i].monday_date == monday:
			index = i
	var week: Dictionary = active.weeks[index]
	var phase := {}
	for one: Dictionary in active.phases:
		if index >= one.first_week and index <= one.last_week:
			phase = one
	var weeks: Array = calendar.get("weeks", [])
	var days: Array = []
	for one: Dictionary in weeks:
		if str(one.monday) == str(week.monday_date):
			days = one.days.duplicate(true)
	if days.is_empty():
		# A week beyond the calendar's month: that of next week, under its own dates.
		var first := Time.get_unix_time_from_datetime_string(str(week.monday_date))
		for one: Dictionary in weeks:
			if str(one.monday) == "2026-12-28":
				days = one.days.duplicate(true)
		for i in days.size():
			var date := Time.get_date_dict_from_unix_time(int(first) + i * 86400)
			days[i].date = Time.get_date_string_from_unix_time(int(first) + i * 86400)
			days[i].date_text = str(date.day)
	for day: Dictionary in days:
		day.empty_text = "Rest" if day.cards.is_empty() else null
	var title := "This week" if index == int(active.current_week) else "%s · Week %d of %d" % [week.monday_text,
		index + 1, active.weeks.size()]
	return {"week": {"monday_date": week.monday_date,
		"head_text": title if phase.is_empty() else "%s · %s: %s" % [title, phase.name, phase.notes],
		"title_text": "This week" if index == int(active.current_week) else str(week.monday_text),
		"place_text": "Week %d of %d" % [index + 1, active.weeks.size()],
		"phase_name": phase.get("name"), "phase_notes": phase.get("notes"), "days": days,
		"totals": week.totals}}


static func _offer(action: String, label: String, command: Variant) -> Dictionary:
	return {"action": action, "label": label, "command": command, "about_text": null, "confirm_text": null,
		"refused_text": null, "is_advised": false, "is_chosen": false}
